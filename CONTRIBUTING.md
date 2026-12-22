# Contributing

Use Python 3.11+ and synthetic fixtures. Add a regression test that distinguishes the target failure, an invalid candidate and a passing control. Keep runtime dependencies at zero.

```sh
python -m pip install -r requirements-dev.txt
python -m unittest discover
ruff check .
ruff format --check .
python -m mypy
python -m build
```

Before a release, run [the comparison](research/README.md), install the wheel in a clean environment, replay both exported CSVs and inspect the Git history for private material. Verify the package name, license, reporting channel and CI before publishing.
