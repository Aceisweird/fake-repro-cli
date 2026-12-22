# Fake Repro

Turn a private CSV failure into a small, runnable example with invented values. Python 3.11+, no runtime dependencies. Runs locally without an AI service or uploads.

![Two invented IDs differ by one trailing space. Import merges them. A one-field control passes.](assets/preview.svg)

## Try it

From this checkout, run `python -m fakerepro demo` without installing anything. Or install in a virtual environment.

```sh
python -m pip install .
fake-repro demo --rows 20000
fake-repro init trial
cd trial
fake-repro run customers.csv --out report
```

The demo uses synthetic data. The starter includes a deliberately broken importer. Inspect all four proposed files, then type `export` to save them in a **new** folder. Omit `--out` for a preview.

## Bring a bug

Edit `check.py` and [repro.toml](fakerepro/starter/repro.toml). Run `fake-repro run your.csv` from the recipe folder. **Only run checks you trust.** They see the original data and have your OS permissions. Fresh directories are not a sandbox.

| A successful check prints one line | Meaning |
| --- | --- |
| `FAIL customer-merge` | Exactly the configured failure occurred |
| `PASS` | Valid input, expected behavior |
| `INVALID` | Missing prerequisites or an unsuitable candidate |

Change the failure ID and describe expected and actual behavior in the recipe. Crashes, nonzero exits, noise and other failures never qualify. Inspect [the example](fakerepro/starter/check.py) for a complete check.

- Use rectangular UTF-8 CSV with a header. Supported delimiters are comma, semicolon, pipe and tab. Positional parsing preserves duplicate headings.
- The command is an argument array. Put one self-contained Python, Node, Ruby or Perl script beside the recipe. Python uses the running interpreter with `-I -B`. List installed dependencies in `requires`.
- For linked inputs use `command = ["python", "check.py", "{csv}", "{csv2}"]` and `fake-repro run accounts.csv orders.csv`. One value mapping spans the files.
- Tune `--timeout`, `--max-tests` and `--repeat` with `run --help`. Use `--plain` or `--json` for scripts. Review JSON locally, then repeat the command with `--out report --approve FULL_REVIEW_ID`. Changed bytes invalidate approval.
- Exit codes are 0 for success, 2 for usage or input errors, 3 for blocked reproduction, 4 for export errors or cancellation, and 130 for interruption.

## What leaves the folder

Nothing is sent by Fake Repro. It uses [delta debugging](https://www.st.cs.uni-saarland.de/publications/details/zeller-tse-2002/) on rows and columns, checks likely ID collisions first on larger inputs, tries synthetic mappings, and looks for a one-field passing control. It repeats accepted results and replays the exact proposed files in fresh folders. If any gate fails, export is blocked. A smaller or shareable case may still exist.

The bundle contains failing and control CSVs, the check script and replay instructions. Review the script, allowed headers, descriptions and data patterns. Blanks, whitespace, equality and ISO date order can reveal information. Matching the symptom proves neither [privacy](https://csrc.nist.gov/pubs/sp/800/188/final) nor identical root cause. Keep inputs, temporary storage, reviews and outputs off synced drives. Never paste private data into an issue.

[Validation and comparisons](research/README.md) · [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md) · [MIT](LICENSE)
