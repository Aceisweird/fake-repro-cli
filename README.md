![Fake Repro. A 20,000-row CSV becomes two rows. The ID with a trailing space fails and a one-field edit passes.](assets/banner.svg)

**Fake Repro turns a failing CSV into a small, runnable bug report.** Give it a local check and the failure you want to reproduce. It finds an example with invented values, verifies a passing control, and shows you every file before export.

[Quick start](#quick-start) · [Recipes](docs/recipes.md) · [JSON](docs/automation.md) · [Validation](research/README.md) · [Security](SECURITY.md)

## Quick start

With **Rust 1.88+** and **Python 3.11+**, run these commands from the [repository root](CONTRIBUTING.md#get-the-source). They install the CLI and preview a synthetic example without saving a report.

```sh
cargo install --path . --locked
fake-repro demo --rows 20000
```

Using a [prebuilt binary](https://github.com/Aceisweird/fake-repro-cli/releases)? [Verify the download](docs/binary.md) and run `./fake-repro demo --rows 20000` from the extracted folder. In PowerShell, use `.\fake-repro.exe demo --rows 20000`.

### The bug is one space

An importer trims customer IDs and merges two different customers. Fake Repro reduces 20,000 rows and four columns to **two rows and one column**. The first ID stays `demo-17` in both files.

| Check | Second ID | Imported |
| --- | --- | --- |
| `FAIL` | `demo-17\u0020` | 1 customer |
| `PASS` | `demo-18` | 2 customers |

The review shows the trailing space as `\u0020`. Trimming it makes the IDs collide and produces `FAIL customer-merge`. Changing the second ID to `demo-18` keeps both customers.

## Reproduce your own bug

> [!IMPORTANT]
> **Run only checks you trust.** The CLI makes no network requests itself. Your script can read the original data and access the network with your permissions. Keep inputs, previews and temporary files off synced drives. Inspect every file before sharing.

With `fake-repro` on your PATH, create a starter project and run its sample check.

```sh
fake-repro init trial
cd trial
fake-repro run customers.csv
```

1. **Define the symptom.** Adapt [check.py](starter/check.py) and [repro.toml](starter/repro.toml). Your check prints `FAIL <id>`, `PASS` or `INVALID`. Python, Node.js, Ruby and Perl are supported.
2. **Preview the pair.** Run `fake-repro run your.csv`. The CLI reduces rows and columns, invents replacements and checks that changing one field makes the example pass.
3. **Review and export.** Run `fake-repro run your.csv --out report`. Read the preview and type `export` to write a new folder. Press Enter to cancel.

For a single CSV and a Python check, the folder contains `failing.csv`, `control.csv`, `check.py` and a `README.md` with replay commands. The CLI runs both cases in fresh folders before offering the export.

If a public word such as `IN` triggers a disclosure warning, use [`public_words`](docs/recipes.md#when-a-public-word-matches-the-check) only after confirming that the exact value is safe to share.

**What the result proves.** The check reproduced the symptom and verified a passing control. Those results cannot establish a common root cause or guarantee anonymity. Structure, whitespace, dates and the check itself can reveal information.

## Go further

| Task | Guide |
| --- | --- |
| Reproduce a product code losing its leading zeros | [pandas example](examples/pandas/README.md) |
| Check related files, declare public words or diagnose a blocked run | [Recipe guide](docs/recipes.md) |
| Review JSON and approve exact file contents | [Automation guide](docs/automation.md) |
| See five verified pairs and one blocked case based on public reports | [Test cases](research/README.md) |

[Contributing](CONTRIBUTING.md) · [Changelog](CHANGELOG.md) · [Report a vulnerability](SECURITY.md) · [MIT license](LICENSE)
