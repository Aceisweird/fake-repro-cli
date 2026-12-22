use crate::{
    invent::Change,
    local::Files,
    recipe::{Recipe, filenames},
    table::Table,
};
use sha2::{Digest, Sha256};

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

pub fn assemble(recipe: &Recipe, fake: &[Table], control: &[Table], change: &Change) -> Files {
    let mut files = Files::new();
    let mut commands = Vec::new();
    for (prefix, data) in [("failing", fake), ("control", control)] {
        let names = filenames(prefix, data.len());
        commands.push(recipe.replay_command(&names));
        files.extend(names.into_iter().zip(data.iter().map(Table::encode)));
    }
    files.insert(
        recipe.script_name.clone(),
        recipe.script.as_bytes().to_vec(),
    );
    let position = if change.row < 0 {
        "header".to_owned()
    } else {
        format!("row {}", change.row + 1)
    };
    let requires = if !recipe.requires.is_empty() {
        &recipe.requires
    } else if recipe.python() {
        "Python 3.11+"
    } else {
        &recipe.runtime
    };
    let instructions = format!(
        r#"# Reproduction · {failure}

**Expected**

    {expected}

**Observed**

    {actual}

## Replay

Review the script before running it. Use this folder and the following environment.

    {requires}

```sh
{commands}
```

Both commands should exit 0. The first prints `{marker}` and the second prints `PASS`.

The control changes file {file}, {position}, column {column} (JSON strings).

    {old} -> {new}

Matching results establish the symptom. Privacy and root cause require separate review.
"#,
        failure = recipe.failure,
        expected = recipe.expected,
        actual = recipe.actual,
        commands = commands.join("\n"),
        marker = recipe.marker(),
        file = change.file + 1,
        column = change.column + 1,
        old = serde_json::json!(change.old),
        new = serde_json::json!(change.new)
    );
    files.insert("README.md".to_owned(), instructions.into_bytes());
    files
}
