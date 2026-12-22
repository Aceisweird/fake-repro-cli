# Six public reports

Synthetic fixtures on CPython 3.12.16 and pandas 3.0.1. All six predicates were prototyped and checked in under 15 minutes total by the coding agent. Three clean runs per input and hand control agreed. No human time study was performed.

| Report | Delta | Hypothesis | Neosync | Fake Repro |
| --- | --- | --- | --- | --- |
| [Duplicate headings](https://github.com/python/cpython/issues/61739) | 1×2 | 1×3 | kept | 1×2 |
| [Pipe misread as space](https://github.com/python/cpython/issues/88843) | 2×2 | 2×2 | lost | 2×2 |
| [Semicolon misread as comma](https://github.com/python/cpython/issues/119123) | 1×2 | 1×2 | lost | 1×2 |
| [Leading zeros](https://github.com/pandas-dev/pandas/issues/54665) | 1×1 | 1×1 | lost | 1×1 |
| [NUL truncation](https://github.com/pandas-dev/pandas/issues/19886) | 1×1 | 1×1 | lost | 1×1 |
| [Input-independent exception](https://github.com/pandas-dev/pandas/issues/66639) | 1×1 | 1×1 | kept | blocked |

Dimensions count records × columns preserving the symptom. Some reports concern defaults or heuristics. Delta and [Hypothesis](https://hypothesis.readthedocs.io/en/latest/data.html) selected ordered subsets and retained original values. [Neosync Transform String](https://github.com/nucleuscloud/neosync/blob/main/docs/docs/transformers/system.md#transform-string) masked full data rows with length preservation and seed 17. Fake Repro retained no original nonempty cells in the five verified pairs. The sixth lacked a passing control. Results apply to these strategies and versions only.

One agent received the same five tasks twice, first with descriptions, then with generated CSVs. Both attempts passed [5/5 holdouts](holdout.py). Same-session carryover and a ceiling effect limit interpretation. No demonstrated fix-rate or developer-time benefit.

## Repeat locally

Use a disposable Python 3.12 environment with `pandas==3.0.1` and `hypothesis==6.177.1`. Use `python -m research.stress` for 1,000 randomized CSV checks. Run `python research/probe.py` from the root. For the optional masking baseline, copy `neosync/main.go` to an empty directory and run the following with Go 1.27.

```sh
go mod init example.invalid/benchmark
go get github.com/nucleuscloud/neosync/worker/pkg/benthos/transformers@8101c42dcdb0ac6f67558d4fabb41fefad97a101
go build -o mask.exe .
```

From the checkout run `python -m research.compare /path/to/mask.exe`. Arrays report rows, columns, target match and count of distinct retained data values. Only synthetic benchmarks use external libraries.
