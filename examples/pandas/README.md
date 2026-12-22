# When a product code loses its leading zeros

The first synthetic product is labelled `00412`. Default numeric inference reads it as `412`. The check accepts only short ASCII digit strings in a single column and compares them with the imported results.

With Fake Repro installed, activate a fresh Python 3.12 virtual environment and run these commands from this folder.

```sh
python -m pip install pandas==3.0.1
python -I -B check.py products.csv
fake-repro run products.csv --timeout 30
```

Expect `FAIL zeros` from the script. The CLI should find a one-row example and a passing control. Review both before exporting. For the real importer, test `pd.read_csv(path, dtype=str)` to preserve identifiers as text.
