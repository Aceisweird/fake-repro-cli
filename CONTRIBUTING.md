# Contributing

Use stable Rust and Python 3.11+ on PATH. Work with synthetic fixtures only. A good regression test distinguishes the target failure, invalid input and a passing control.

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo run --release --locked -- demo --rows 20000 --plain
cargo package --locked
python -m research.verify_package
```

Before release, run [the comparison](research/README.md), inspect `cargo package --list --locked`, install the package in a clean folder and replay both exported CSVs. Check commit email privacy, package naming, the security contact and CI before publishing. Keep any test data and generated reports out of commits.
