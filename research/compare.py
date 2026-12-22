"""Run only on the six built-in public-report fixtures."""

import json
import subprocess
import sys
import time
from dataclasses import replace
from pathlib import Path

from hypothesis import find, settings
from hypothesis import strategies as st

from fakerepro.bundle import write_new
from fakerepro.engine import reproduce
from fakerepro.errors import Blocked
from fakerepro.recipe import Recipe
from fakerepro.reduce import minimize
from fakerepro.table import Table
from research.cases import CASES
from research.check import check


def compare(case, mask, output):
    start = time.monotonic()
    table = Table.parse(case.data.encode(), case.delimiter)
    source = set(sum(table.rows, ()))

    def target(t):
        return check(t.encode().decode(), case.name) == f"FAIL {case.name}"

    def score(t):
        return [len(t.rows), len(t.header), target(t), len(source.intersection(sum(t.rows, ())))]

    reduced = minimize((table,), lambda items: target(items[0]))[0]

    def indices(size, minimum=0):
        return (
            st.sets(st.integers(min_value=0, max_value=size - 1), min_size=minimum)
            .map(sorted)
            .map(tuple)
        )

    def select(pair):
        return table.select(pair[0], False).select(pair[1], True)

    strategy = st.tuples(indices(len(table.rows)), indices(len(table.header), 1)).map(select)
    shrunk = find(
        strategy,
        target,
        settings=settings(database=None, derandomize=True, deadline=None, max_examples=500),
    )
    masked = subprocess.run(
        [mask], input=json.dumps(table.rows).encode(), capture_output=True, timeout=20, check=True
    )
    masked_table = replace(table, rows=tuple(map(tuple, json.loads(masked.stdout))))
    result = {
        "case": case.name,
        "delta": score(reduced),
        "hypothesis": score(shrunk),
        "neosync": score(masked_table),
    }
    recipe = Recipe(
        "python",
        Path(__file__).with_name("check.py").read_bytes(),
        ("{csv}", case.name),
        case.name,
        case.expected,
        case.actual,
        (),
        case.delimiter,
        "Python 3.12.16" + (" and pandas 3.0.1" if "pandas" in case.issue else ""),
    )
    try:
        run = reproduce((case.data.encode(),), recipe)
        result["fake_repro"] = score(Table.parse(run.files["failing.csv"], case.delimiter))
        assert result["fake_repro"][2:] == [True, 0] and case.name != "no-control"
        assert check(run.files["control.csv"].decode(), case.name) == "PASS"
        if output:
            write_new(output / ("case-" + case.name), run.files)
    except Blocked as exc:
        if exc.code != "control" or case.name != "no-control":
            raise
        result["fake_repro"] = "blocked"
    result["seconds"] = round(time.monotonic() - start, 2)
    print(json.dumps(result), flush=True)


if __name__ == "__main__":
    out = Path(sys.argv[2]) if len(sys.argv) > 2 else None
    if out:
        out.mkdir()
    for item in CASES:
        compare(item, sys.argv[1], out)
