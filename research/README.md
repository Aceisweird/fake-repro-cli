# Six public reports

These synthetic fixtures exercise the Rust CLI with CPython 3.12 and pandas 3.0.1. Three clean runs per original and hand control agreed. Counts show data rows × columns that retained the target symptom.

| Report | Delta | Hypothesis | Neosync¹ | Fake Repro |
| --- | --- | --- | --- | --- |
| [Duplicate headings](https://github.com/python/cpython/issues/61739) | 1×2 | 1×3 | kept | 1×2 |
| [Pipe misread as space](https://github.com/python/cpython/issues/88843) | 2×2 | 2×2 | lost | 2×2 |
| [Semicolon misread as comma](https://github.com/python/cpython/issues/119123) | 1×2 | 1×2 | lost | 1×2 |
| [Leading zeros](https://github.com/pandas-dev/pandas/issues/54665) | 1×1 | 1×1 | lost | 1×1 |
| [NUL truncation](https://github.com/pandas-dev/pandas/issues/19886) | 1×1 | 1×1 | lost | 1×1 |
| [Input-independent exception](https://github.com/pandas-dev/pandas/issues/66639) | 1×1 | 1×1 | kept | blocked |

The delta and [Hypothesis](https://hypothesis.readthedocs.io/en/latest/data.html) baselines select ordered subsets. Fake Repro retained no original nonempty data cells in either file of the five verified pairs. The sixth had no passing control. Some reports involve defaults or heuristics. These results cover only the listed strategies and fixtures.

¹ The [Neosync](https://github.com/nucleuscloud/neosync/blob/main/docs/docs/transformers/system.md#transform-string) baseline masks full rows with length preservation and seed 17. It is optional and runs separately from CI.

In the initial exploratory repair exercise one agent tried descriptions first and generated examples second. Both scored 5/5 on the [holdouts](holdout.py). The same-session design and ceiling effect prevent a conclusion about agent improvement. No human timing data was collected.

## Repeat locally

From the root with Python 3.12 in a virtual environment, run the following. On Windows add `.exe` to the binary path.

```sh
python -m pip install -r research/requirements.txt
cargo build --release --locked
python -m research.probe
python -m research.compare target/release/fake-repro
```

Arrays report rows, columns, target match and distinct retained data values. The comparison checks both outputs and counts differences independently. `cargo test --locked` includes 1,000 randomized CSV cases.

For optional masking, copy [main.go](neosync/main.go) to an empty folder and build with Go 1.27. Add `--mask /path/to/mask` to the comparison command.

```sh
go mod init example.invalid/benchmark
go get github.com/nucleuscloud/neosync/worker/pkg/benthos/transformers@8101c42dcdb0ac6f67558d4fabb41fefad97a101
go build -o mask .
```
