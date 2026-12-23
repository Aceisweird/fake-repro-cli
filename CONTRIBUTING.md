# Contributing

Use stable Rust and Python 3.11+ on PATH. Work with synthetic fixtures only. A good regression test distinguishes the target failure, invalid input and a passing control.

## Get the source

```sh
git clone https://github.com/Aceisweird/fake-repro-cli.git
cd fake-repro-cli
```

For a preview without installing, run `cargo run --locked --release -- demo --rows 20000`.

## Check a change

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo run --release --locked -- demo --rows 20000 --plain
cargo package --locked
python -m research.verify_package
```

Before release, run [the comparison](research/README.md), inspect `cargo package --list --locked`, install the package in a clean folder and replay both exported CSVs. Check commit email privacy, package naming, the security contact and CI before publishing. Keep any test data and generated reports out of commits.

## Measuring performance

Run `python tools/benchmark.py target/release/fake-repro` after a locked release build. Use `--rows 20000 100000 1000000 --runs 3` for an extended local run. On Linux, prefix the command with `/usr/bin/time -v` to capture peak resident memory. Report the OS, CPU, interpreter, toolchain, row counts and median elapsed times. This demo measures the collision shortcut, not general reduction speed.

## Preparing an approved release

1. Check the exact commit, history scan, advisory report, supported toolchain and platform jobs. Inspect older Actions logs and artifacts privately before changing visibility. Verify the reporting channel and branch protections.
2. Run [Release candidates](https://github.com/Aceisweird/fake-repro-cli/actions/workflows/candidates.yml) on the approved revision. Pull requests into `main` build from the PR head. Changes to the CLI or its bundled files on `main` also trigger native builds. The workflow creates temporary Actions artifacts only. Extract the outer download and verify the inner archive against its SHA-256 file. Use `sha256sum -c FILE.sha256` on Linux, `shasum -a 256 -c FILE.sha256` on macOS or compare `Get-FileHash FILE -Algorithm SHA256` in PowerShell.
3. Confirm all six native jobs verified the version, demo, export and both replays from the extracted archive. The Windows ARM64 job runs the full test suite on `windows-11-arm`. Record any missing coverage. Checksums detect corruption and do not authenticate the publisher.
4. Confirm the release version, changelog, registry name availability and signing plan. Obtain owner approval before merging, tagging, publishing packages or changing visibility.
