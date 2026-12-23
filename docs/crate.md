# Fake Repro

Turn a CSV failure into a small, runnable example with invented values. Fake Repro checks that the example still fails, changes one field to produce a passing control, and previews every file before export.

## Try it

Install with Rust 1.88 or newer. The demo and starter check need Python 3.11 or newer.

```sh
cargo install fake-repro --locked
fake-repro demo --rows 20000
```

The demo reduces 20,000 synthetic rows to two customer IDs that differ by a trailing space. Trimming the space merges two customers. Look for `FAIL customer-merge` and a control that prints `PASS`. The demo only previews the files.

## Start a case

```sh
fake-repro init trial
fake-repro run trial/customers.csv -r trial/repro.toml
```

Read the generated `trial/check.py` and `trial/repro.toml` before adapting them. To save the reviewed example, add `--out report`, inspect the preview and type `export`. Choose a new directory for each export.

**Only run checks you trust.** Your script can read the original data and runs with your permissions. Keep inputs, temporary storage and previews local. Review every output before sharing. A passing check cannot guarantee anonymity.

[Full guide and examples](https://github.com/Aceisweird/fake-repro-cli) · [Security policy](https://github.com/Aceisweird/fake-repro-cli/security/policy) · MIT license
