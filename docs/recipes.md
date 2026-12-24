# Write a check

[Quick start](../README.md#quick-start) · [Public words](#when-a-public-word-matches-the-check) · [Troubleshooting](#if-a-run-stops)

A recipe tells Fake Repro how to run a check and which failure matters. Start with `fake-repro init trial` and open the generated files. Only run a script you trust. It sees the original input and runs with your permissions.

## A minimal recipe

The [starter recipe](../starter/repro.toml) runs a Python importer that trims a meaningful trailing space. Keep `repro.toml` and the script in the same directory.

```toml
command = ["python", "check.py", "{csv}"]
failure = "customer-merge"
expected = "Two distinct customer IDs survive import."
actual = "Two distinct customer IDs merge when the importer removes trailing spaces."
keep_headers = ["customer_id"]
delimiter = ","
```

![The failing pair differs by a space. The passing pair has two distinct IDs after trimming.](../assets/preview.svg)

From the directory containing the recipe, run `fake-repro run customers.csv`. To use another recipe, pass `-r path/to/repro.toml`. Add `--out report` for an interactive export after review.

Your check must exit 0 and print exactly one line to stdout.

| Verdict | Meaning |
| --- | --- |
| `FAIL customer-merge` | The configured symptom occurred |
| `PASS` | Valid input, expected behavior |
| `INVALID` | Preconditions missing or unsuitable input |

Change the failure ID and describe the expected and observed behavior. Another failure, a crash or extra output cannot qualify. To see the [starter check](../starter/check.py) in action, run these commands from the repository root. Expect `FAIL customer-merge` first, then `PASS`.

```sh
python -I -B starter/check.py examples/manual/failing.csv
python -I -B starter/check.py examples/manual/control.csv
```

## Python dependencies

Fake Repro runs Python with `-I -B`. Isolated mode (`-I`) ignores packages installed with `pip install --user` and ignores `PYTHONPATH`. If your check needs packages, create a virtual environment with `python -m venv .venv`. Activate it with `source .venv/bin/activate` on Linux or macOS, or `.\.venv\Scripts\Activate.ps1` in Windows PowerShell. Install dependencies there with `python -m pip install` followed by the package names. Run Fake Repro from that same shell.

## Inputs and automation

- Use rectangular UTF-8 CSVs with a header. Comma, semicolon, pipe and tab are supported. Duplicate headings are positional. Quote fields containing quotes or line breaks. Limits are 64 files, 128 MiB and 5 million cells combined, with 128 KiB per field.
- Put one self-contained Python, Node, Ruby or Perl script beside the TOML file. Both must be UTF-8, up to 64 KiB each. The command is an array of the interpreter, script filename, numbered slots and optional literal arguments. Python runs with `-I -B`. Document installed dependencies in `requires`.
- For related files use `command = ["python", "check.py", "{csv}", "{csv2}"]` and `fake-repro run accounts.csv orders.csv`. One mapping spans both. List only public column names in `keep_headers`.
- `--timeout` defaults to 10 seconds per check. `--max-tests` defaults to 1,000 processes and `--repeat` to 2 confirmations of accepted results. Try `run --help` for options.
- Set `--total-timeout 120` to budget two minutes for verification or `--max-review-bytes 1048576` to limit proposed files to 1 MiB combined. Both are optional. Time is checked at process boundaries and limits each check. Parsing, cleanup and ongoing in-process work can extend elapsed time. The size limit applies after assembly, before replay and display. Use OS controls for hard resource limits.
- Use `--plain` for plain text or `--json` for a complete local review. To export noninteractively, review every file, then repeat the command with `--out report --approve FULL_REVIEW_ID`. Changed filenames or bytes invalidate approval.
- Exit codes are 0 for success, 2 for usage or input errors, 3 for blocked reproduction, 4 for export errors or cancellation, and 130 for interruption.

## When a public word matches the check

The guard screens the check, recipe text and generated data against the original CSVs, including removed rows and columns. It ignores matches confined to the built-in instructions and fixed filenames. A disclosure error for a match identifies the part and gives the CSV number in command-line order, column and row. All start at 1 and the header is row 1. Output files are numbered in review order.

First remove private text from the check or recipe. If an ordinary word such as `IN` collides with Python syntax, add it to the recipe **only if it is safe to share everywhere it occurs**.

```toml
public_words = ["IN", "open"]
```

The optional list applies to whole values and headings after Unicode normalization, case folding and trimming. Listing `open` leaves `open-account-smith` protected. Cells still get invented values and only `keep_headers` preserves headings. Both plain and JSON reviews show the declarations, including unused entries. Checks for likely credentials and private paths still apply.

## What gets shared

Fake Repro tries likely ID collisions, applies [delta debugging](https://www.st.cs.uni-saarland.de/publications/details/zeller-tse-2002/) to rows and columns, invents replacements, and searches for a one-field passing control. It replays the exact files in fresh folders. A blocked run may still have a solution outside the search.

The proposed folder contains failing and control CSVs, the check and replay instructions. Review all of them. Blanks, whitespace, equality, dates and the script itself can reveal information. Reproduction alone cannot establish [privacy](https://csrc.nist.gov/pubs/sp/800/188/final) or prove an identical root cause. Keep inputs, temporary storage, previews and outputs off synced drives.

## If a run stops

| Code | What to check |
| --- | --- |
| `test_error` | The check must exit 0 and print exactly one verdict. Fake Repro hides stderr. To see Python import errors, run `python -I -B check.py failing.csv` on synthetic data in your [virtual environment](#python-dependencies), adapting the arguments to your recipe. |
| `invalid` or `other_failure` | Run the check manually on synthetic data. Verify preconditions and the exact failure ID. |
| `roundtrip` | CSV rewriting changes the symptom. Investigate encoding, quoting or line endings locally. |
| `disclosure` | Review the script, labels, arguments and headings for private text. Use an independent synthetic fixture if necessary. |
| `replacement` or `control` | The search found no verified pair. Check whether the bug requires a specific value or whether valid inputs can pass. |
| `unstable` or `replay` | Remove randomness, external state and assumptions about filenames. |
| `changed` | Start a fresh preview and review all files again. |

For JSON automation, see the [review format](automation.md). For a realistic check, try the [pandas leading-zero example](../examples/pandas/README.md).

[Security and cleanup](../SECURITY.md) · [Back to Fake Repro](../README.md)
