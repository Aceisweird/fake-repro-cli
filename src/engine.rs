use crate::{
    bundle,
    error::{Blocked, Result},
    invent::{Change, controls, invent},
    local::Files,
    privacy::Guard,
    recipe::Recipe,
    reduce::minimize,
    runner::{Limits, Runner, Verdict, interpreter},
    table::{MAX_CELLS, Table, shape},
};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

pub struct Review {
    pub files: Files,
    pub id: String,
    pub before: (usize, usize),
    pub after: (usize, usize),
    pub change: Change,
    pub calls: u32,
    pub headers: BTreeSet<String>,
    pub public_words: BTreeSet<String>,
    pub marker: String,
}

fn find_pair(
    data: &[Table],
    guard: &Guard,
    runner: &mut Runner,
) -> Result<(Vec<Table>, Vec<Table>, Change)> {
    runner.stage = "Invent values and find a control";
    let mut found_failure = false;
    for attempt in 0..9 {
        let Some(fake) = invent(data, guard, attempt) else {
            continue;
        };
        let mut inputs: Vec<_> = fake.iter().map(Table::encode).collect();
        if runner.test(&inputs, Verdict::Fail)? != Verdict::Fail {
            continue;
        }
        found_failure = true;
        let mut passing = None;
        let mut other = fake.clone();
        for edit in controls(&fake, guard) {
            edit.apply(&mut other);
            let prior = std::mem::replace(&mut inputs[edit.file], other[edit.file].encode());
            let verdict = runner.test(&inputs, Verdict::Pass)?;
            inputs[edit.file] = prior;
            if verdict == Verdict::Pass {
                passing = Some(edit);
                break;
            }
            edit.cell(&mut other).clone_from(&edit.old);
        }
        if let Some(edit) = passing {
            return Ok((fake, other, edit));
        }
    }
    if found_failure {
        Err(Blocked::stop(
            "control",
            "No one-field change produced a valid PASS.",
            "The check must distinguish a valid working case from INVALID.",
        ))
    } else {
        Err(Blocked::stop(
            "replacement",
            "Invented values did not reproduce the failure.",
            "Check for a dependency on private values or a required field format. Keep this case local.",
        ))
    }
}

pub fn reproduce(
    inputs: Vec<Vec<u8>>,
    mut recipe: Recipe,
    limits: Limits,
    progress: &mut dyn FnMut(&str, u32),
) -> Result<Review> {
    if inputs.len() != recipe.count {
        return Err(Blocked::input(
            "inputs",
            format!("This recipe requires {} CSV file(s).", recipe.count),
            "Match the order of the numbered slots in the recipe.",
        ));
    }
    let mut remaining = MAX_CELLS;
    let mut tables = inputs
        .iter()
        .map(|b| Table::parse(b, recipe.delimiter, &mut remaining))
        .collect::<Result<Vec<_>>>()?;
    let before = shape(&tables);
    let guard = Guard::new(&tables, &recipe)?;
    let binary = interpreter(&mut recipe)?;
    let max_review_bytes = limits.max_review_bytes;
    let mut runner = Runner::new(&recipe, binary, limits, progress);
    let verdict = runner.test(&inputs, Verdict::Fail)?;
    if verdict != Verdict::Fail {
        let (code, hint) = match verdict {
            Verdict::Pass => (
                "pass",
                "Use a failing example or check the dependency versions.",
            ),
            Verdict::Invalid => (
                "invalid",
                "Check the input shape and the test's preconditions.",
            ),
            Verdict::Other => (
                "other_failure",
                "Match the failure ID exactly and remove extra output.",
            ),
            Verdict::Error if recipe.python() => (
                "test_error",
                "Run locally with -I -B. Python ignores pip install --user packages. Activate a virtual environment and install dependencies there. Exit 0 and print exactly one verdict.",
            ),
            _ => (
                "test_error",
                "Run the script locally. It must exit 0 and print exactly one verdict.",
            ),
        };
        return Err(Blocked::stop(
            code,
            "The input did not confirm the requested failure.",
            hint,
        ));
    }
    let mut canonical: Vec<_> = tables.iter().map(Table::encode).collect();
    if canonical != inputs && runner.test(&canonical, Verdict::Fail)? != Verdict::Fail {
        return Err(Blocked::stop(
            "roundtrip",
            "Rewriting the CSV changed the symptom.",
            "This may be a byte-level bug. Use the original locally.",
        ));
    }
    let mut originals: Vec<_> = inputs.iter().map(Sha256::digest).collect();
    if canonical != inputs {
        originals.extend(canonical.iter().map(Sha256::digest));
    }
    minimize(&mut tables, &mut canonical, &mut runner)?;
    let (fake, control, change) = find_pair(&tables, &guard, &mut runner)?;
    let bundle::Bundle { files, fixed } = bundle::assemble(&recipe, &fake, &control, &change);
    let bytes: usize = files.values().map(Vec::len).sum();
    if max_review_bytes.is_some_and(|max| bytes > max as usize) {
        return Err(Blocked::stop(
            "review_size",
            "The proposed files exceed the review size limit.",
            "Reduce the input or increase --max-review-bytes.",
        ));
    }
    if files
        .iter()
        .any(|(name, b)| name.ends_with(".csv") && originals.contains(&Sha256::digest(b)))
    {
        return Err(Blocked::stop(
            "unchanged",
            "A proposed CSV matches an input file.",
            "Check whether only shared headings and empty cells remain. Keep this case local.",
        ));
    }
    guard.check_output(&files, &fixed, &inputs, recipe.delimiter)?;
    runner.replay(&files)?;
    let headers = fake
        .iter()
        .flat_map(|t| &t.header)
        .filter(|h| guard.approved.contains(*h))
        .cloned()
        .collect();
    Ok(Review {
        id: bundle::fingerprint(&files),
        files,
        before,
        after: shape(&fake),
        change,
        calls: runner.calls,
        headers,
        marker: recipe.marker(),
        public_words: recipe.public_words,
    })
}
