# Fake Repro

Turn a private CSV bug into a small, runnable example with invented values. This local Rust CLI checks the exact failure, finds a passing control and shows every proposed file before export. No AI service or uploads.

![Two invented IDs differ by a trailing space. The importer merges them. A one-field change keeps both customers.](assets/preview.svg)

## Try the example

Use stable Rust 1.88+ and Python 3.11+ for the example. On Windows, the CLI can use the `py -3` launcher when Python is absent from PATH. From this checkout, run `cargo run --locked --release -- demo` or install the CLI.

```sh
cargo install --path . --locked
fake-repro demo --rows 20000
fake-repro init trial
cd trial
fake-repro run customers.csv --out report
```

The demo shrinks 20,000 synthetic rows to two. The importer trims a significant space and merges two IDs. Removing the space alone would create identical IDs, so the control gives the second customer a different ID. Look for `FAIL customer-merge` and `PASS`.

Inspect all four files, then type `export` to save into a **new** folder. Omit `--out` for a preview. The review shows trailing spaces as `\u0020`.

## Bring a bug

Edit [check.py](starter/check.py) and [repro.toml](starter/repro.toml) in your starter folder. Run `fake-repro run your.csv`. **Only use a trusted check.** It sees the originals and runs with your OS permissions. Fresh directories provide isolation between runs, with no security sandbox.

Your check must exit 0 and print exactly one line to stdout.

| Verdict | Meaning |
| --- | --- |
| `FAIL customer-merge` | The configured symptom occurred |
| `PASS` | Valid input, expected behavior |
| `INVALID` | Preconditions missing or unsuitable input |

Change the failure ID and describe the expected and observed behavior. Another failure, a crash or extra output cannot qualify. For a manual check from the repository root, run these commands.

```sh
python -I -B starter/check.py examples/manual/failing.csv
python -I -B starter/check.py examples/manual/control.csv
```

### Inputs and automation

- Use rectangular UTF-8 CSVs with a header. Comma, semicolon, pipe and tab are supported. Duplicate headings are positional. Quote fields containing quotes or line breaks. Limits are 64 files, 128 MiB and 5 million cells combined, with 128 KiB per field.
- Put one self-contained Python, Node, Ruby or Perl script beside the TOML file. Both must be UTF-8, up to 64 KiB each. The command is an array of the interpreter, script filename, numbered slots and optional simple public words. Python runs with `-I -B`. Document installed dependencies in `requires`.
- For related files use `command = ["python", "check.py", "{csv}", "{csv2}"]` and `fake-repro run accounts.csv orders.csv`. One mapping spans both. List only public column names in `keep_headers`.
- `--timeout` defaults to 10 seconds per check. `--max-tests` defaults to 1,000 processes and `--repeat` to 2 confirmations of accepted results. Try `run --help` for options.
- Use `--plain` for plain text or `--json` for a complete local review. To export noninteractively, review every file, then repeat the command with `--out report --approve FULL_REVIEW_ID`. Changed filenames or bytes invalidate approval.
- Exit codes are 0 for success, 2 for usage or input errors, 3 for blocked reproduction, 4 for export errors or cancellation, and 130 for interruption.

## What gets shared

Fake Repro sends nothing. It tries likely ID collisions, applies [delta debugging](https://www.st.cs.uni-saarland.de/publications/details/zeller-tse-2002/) to rows and columns, invents replacements, and searches for a one-field passing control. It replays the exact files in fresh folders. A blocked run may still have a solution outside the search.

The proposed folder contains failing and control CSVs, the check and replay instructions. Review all of them. Blanks, whitespace, equality, dates and the script itself can reveal information. Reproduction proves neither [privacy](https://csrc.nist.gov/pubs/sp/800/188/final) nor identical root cause. Keep inputs, temporary storage, previews and outputs off synced drives.

[Validation](research/README.md) · [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md) · [MIT](LICENSE)
