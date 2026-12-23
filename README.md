# Fake Repro

**Share the bug. Keep the data local.**

Fake Repro turns a failing CSV into a small, runnable example with invented values. It checks for the failure you specify, finds a passing control that differs by one field, and shows every file before export.

> **Use a trusted check.** The CLI makes no network requests itself. Your script sees the originals and can read files or access the network with your permissions. Inspect every output before sharing. A passing review is no guarantee of anonymity.

![Two invented IDs differ by a trailing space. The importer merges them. A one-field change keeps both customers.](assets/preview.svg)

## Try the example

Already have a binary? Verify the download against its matching `.sha256` file before extracting it. Run `./fake-repro demo` from the extracted folder, or `.\fake-repro.exe demo` in PowerShell. The built-in demo needs Python. To install from source, clone the repository and follow the steps below.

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
- Set `--total-timeout 120` to budget two minutes for verification or `--max-review-bytes 1048576` to limit proposed files to 1 MiB combined. Both are optional. Time is checked at process boundaries and limits each check. Parsing, cleanup and ongoing in-process work can extend elapsed time. The size limit applies after assembly, before replay and display. Use OS controls for hard resource limits.
- Use `--plain` for plain text or `--json` for a complete local review. To export noninteractively, review every file, then repeat the command with `--out report --approve FULL_REVIEW_ID`. Changed filenames or bytes invalidate approval.
- Exit codes are 0 for success, 2 for usage or input errors, 3 for blocked reproduction, 4 for export errors or cancellation, and 130 for interruption.

### When a public word matches the check

The guard screens the check, recipe text and generated data against the original CSVs, including removed rows and columns. It ignores matches confined to the built-in instructions and fixed filenames. A disclosure error for a match identifies the part and gives the CSV number in command-line order, column and row. All start at 1 and the header is row 1. Output files are numbered in review order.

First remove private text from the check or recipe. If an ordinary word such as `IN` collides with Python syntax, add it to the recipe **only if it is safe to share everywhere it occurs**.

```toml
public_words = ["IN", "open"]
```

The optional list applies to whole values and headings after Unicode normalization, case folding and trimming. Listing `open` leaves `open-account-smith` protected. Cells still get invented values and only `keep_headers` preserves headings. Both plain and JSON reviews show the declarations, including unused entries. Checks for likely credentials and private paths still apply.

## What gets shared

Fake Repro tries likely ID collisions, applies [delta debugging](https://www.st.cs.uni-saarland.de/publications/details/zeller-tse-2002/) to rows and columns, invents replacements, and searches for a one-field passing control. It replays the exact files in fresh folders. A blocked run may still have a solution outside the search.

The proposed folder contains failing and control CSVs, the check and replay instructions. Review all of them. Blanks, whitespace, equality, dates and the script itself can reveal information. Reproduction proves neither [privacy](https://csrc.nist.gov/pubs/sp/800/188/final) nor identical root cause. Keep inputs, temporary storage, previews and outputs off synced drives.

## If a run stops

| Code | What to check |
| --- | --- |
| `invalid` or `other_failure` | Run the check manually on synthetic data. Verify preconditions and the exact failure ID. |
| `roundtrip` | CSV rewriting changes the symptom. Investigate encoding, quoting or line endings locally. |
| `disclosure` | Review the script, labels, arguments and headings for private text. Use an independent synthetic fixture if necessary. |
| `replacement` or `control` | The search found no verified pair. Check whether the bug requires a specific value or whether valid inputs can pass. |
| `unstable` or `replay` | Remove randomness, external state and assumptions about filenames. |
| `changed` | Start a fresh preview and review all files again. |

For JSON automation, see the [review format](docs/automation.md). For a realistic check, try the [pandas leading-zero example](examples/pandas/README.md).

[Validation](research/README.md) · [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md) · [MIT](LICENSE)
