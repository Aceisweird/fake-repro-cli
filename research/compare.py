"""Compare the Rust executable with ordered subsets and optional Neosync masking."""

import argparse
import csv
import io
import json
import shutil
import subprocess
import tempfile
import time
from itertools import chain
from pathlib import Path

from hypothesis import find, settings
from hypothesis import strategies as st

from research.cases import CASES
from research.check import check


def read(data, delimiter):
    return list(csv.reader(io.StringIO(data, newline=""), delimiter=delimiter, strict=True))


def encode(table, delimiter):
    stream = io.StringIO(newline="")
    csv.writer(stream, delimiter=delimiter, lineterminator="\n").writerows(table)
    return stream.getvalue()


def shrink(table, target):
    while True:
        before = table
        for axis in (0, 1):
            n = len(table) - 1 if axis == 0 else len(table[0])
            parts = 2
            while n >= 2:
                for i in range(parts):
                    a, b = i * n // parts, (i + 1) * n // parts
                    candidate = (
                        table[: a + 1] + table[b + 1 :]
                        if axis == 0
                        else [row[:a] + row[b:] for row in table]
                    )
                    if target(candidate):
                        table = candidate
                        n -= b - a
                        parts = max(2, parts - 1)
                        break
                else:
                    if parts == n:
                        break
                    parts = min(n, 2 * parts)
        if before == table:
            return table


def reproduce(case, binary):
    with tempfile.TemporaryDirectory() as work:
        root = Path(work)
        shutil.copyfile(Path(__file__).with_name("check.py"), root / "check.py")
        (root / "input.csv").write_bytes(case.data.encode())
        recipe = {
            "command": ["python", "check.py", "{csv}", case.name],
            "failure": case.name,
            "expected": case.expected,
            "actual": case.actual,
            "delimiter": case.delimiter,
            "requires": "Python 3.12" + (" and pandas 3.0.1" if "pandas" in case.issue else ""),
        }
        (root / "repro.toml").write_text(
            "\n".join(f"{key} = {json.dumps(v)}" for key, v in recipe.items()), encoding="utf-8"
        )
        run = subprocess.run(
            [binary, "run", "input.csv", "--json"],
            cwd=work,
            capture_output=True,
            timeout=180,
            check=False,
        )
        report = json.loads(run.stdout)
        if case.name == "no-control":
            if run.returncode != 3 or report.get("code") != "control":
                raise RuntimeError("Expected a blocked control")
            return None
        if run.returncode or report["status"] != "review":
            raise RuntimeError(f"{case.name} stopped at {report.get('code')}")
        return report["files"]


def compare(case, binary, mask):
    start = time.monotonic()
    table = read(case.data, case.delimiter)
    source = set(chain.from_iterable(table[1:])) - {""}

    def target(t):
        return check(encode(t, case.delimiter), case.name) == f"FAIL {case.name}"

    def score(t):
        return [
            len(t) - 1,
            len(t[0]),
            target(t),
            len(source.intersection(chain.from_iterable(t[1:]))),
        ]

    def indices(size, minimum=0):
        return st.sets(st.integers(0, size - 1), min_size=minimum).map(sorted)

    def select(pair):
        return [[table[i][j] for j in pair[1]] for i in [0] + [k + 1 for k in pair[0]]]

    strategy = st.tuples(indices(len(table) - 1), indices(len(table[0]), 1)).map(select)
    shrunk = find(
        strategy,
        target,
        settings=settings(database=None, derandomize=True, deadline=None, max_examples=500),
    )
    result = {
        "case": case.name,
        "delta": score(shrink(table, target)),
        "hypothesis": score(shrunk),
    }
    if mask:
        masked = subprocess.run(
            [mask],
            input=json.dumps(table[1:]).encode(),
            capture_output=True,
            timeout=20,
            check=True,
        )
        result["neosync"] = score([table[0], *json.loads(masked.stdout)])
    files = reproduce(case, binary)
    if files is None:
        result["fake_repro"] = "blocked"
    else:
        a, b = [read(files[f"{label}.csv"], case.delimiter) for label in ("failing", "control")]
        changed = sum(
            x != y
            for left, right in zip(a, b, strict=True)
            for x, y in zip(left, right, strict=True)
        )
        if changed != 1 or check(files["control.csv"], case.name) != "PASS":
            raise RuntimeError(f"{case.name} invalid control")
        if check(files["failing.csv"], case.name) != f"FAIL {case.name}":
            raise RuntimeError(f"{case.name} wrong failure")
        if score(a)[2:] != [True, 0] or score(b)[2:] != [False, 0]:
            raise RuntimeError(f"{case.name} retained source data or changed the symptom")
        result["fake_repro"] = score(a)
    result["seconds"] = round(time.monotonic() - start, 2)
    print(json.dumps(result), flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--mask", type=Path)
    args = parser.parse_args()
    for item in CASES:
        compare(item, args.binary.resolve(), args.mask.resolve() if args.mask else None)
