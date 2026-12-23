use crate::{
    invent::Change,
    local::Files,
    recipe::{Recipe, filenames},
    table::Table,
};
use sha2::{Digest, Sha256};
use std::ops::Range;

pub fn fingerprint(files: &Files) -> String {
    let mut digest = Sha256::new();
    for (name, bytes) in files {
        digest.update(name.as_bytes());
        digest.update([0]);
        digest.update((bytes.len() as u64).to_be_bytes());
        digest.update(bytes);
    }
    use std::fmt::Write;
    let mut id = String::with_capacity(64);
    for byte in digest.finalize() {
        write!(id, "{byte:02x}").unwrap();
    }
    id
}

pub struct Bundle {
    pub files: Files,
    pub fixed: Vec<Range<usize>>,
}

pub fn assemble(recipe: &Recipe, fake: &[Table], control: &[Table], change: &Change) -> Bundle {
    let mut files = Files::new();
    let mut commands = Vec::new();
    for (prefix, data) in [("failing", fake), ("control", control)] {
        let names = filenames(prefix, data.len());
        commands.push(recipe.replay_command(&names, "\0"));
        files.extend(names.into_iter().zip(data.iter().map(Table::encode)));
    }
    files.insert(
        recipe.script_name.clone(),
        recipe.script.as_bytes().to_vec(),
    );
    let position = if change.row < 0 {
        "header".to_owned()
    } else {
        format!("row \0{}\0", change.row + 1)
    };
    let requires = if !recipe.requires.is_empty() {
        format!("\0{}\0", recipe.requires)
    } else if recipe.python() {
        "Python 3.11+".to_owned()
    } else {
        format!("\0{}\0", recipe.runtime)
    };
    let file = change.file + 1;
    let column = change.column + 1;
    let old = serde_json::json!(change.old);
    let new = serde_json::json!(change.new);
    // Mark substitutions before rendering. Labels and arguments reject control
    // characters, and JSON escapes them in generated cells, so NUL is reserved.
    let marked = format!(
        r#"# Reproduction · {m}{failure}{m}

**Expected**

    {m}{expected}{m}

**Observed**

    {m}{actual}{m}

## Replay

Review the script before running it. Use this folder and the following environment.

    {requires}

```sh
{commands}
```

Both commands should exit 0. The first prints `FAIL {m}{failure}{m}` and the second prints `PASS`.

The control changes file {m}{file}{m}, {position}, column {m}{column}{m} (JSON strings).

    {m}{old}{m} -> {m}{new}{m}

Matching results establish the symptom. Privacy and root cause require separate review.
"#,
        failure = recipe.failure,
        expected = recipe.expected,
        actual = recipe.actual,
        commands = commands.join("\n"),
        m = '\0',
    );
    let mut instructions = String::new();
    let mut fixed = Vec::new();
    let mut offset = 0;
    for (index, part) in marked.split('\0').enumerate() {
        instructions.push_str(part);
        let end = offset + crate::privacy::fold(part).len();
        if index % 2 == 0 {
            fixed.push(offset..end);
        }
        offset = end;
    }
    files.insert("README.md".to_owned(), instructions.into_bytes());
    Bundle { files, fixed }
}
