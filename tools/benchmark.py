"""Time full demo runs with distinct synthetic IDs. Run on a release build."""

import argparse
import json
import statistics
import subprocess
import time
from pathlib import Path

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("binary", type=Path)
parser.add_argument("--rows", type=int, nargs="+", default=[20000, 100000])
parser.add_argument("--runs", type=int, default=3)
args = parser.parse_args()
if args.runs < 1:
    parser.error("runs must be positive")
for count in args.rows:
    times = []
    ids = set()
    for _ in range(args.runs):
        start = time.perf_counter()
        cmd = [args.binary.resolve(), "demo", "--rows", str(count), "--json"]
        review = json.loads(subprocess.check_output(cmd))
        times.append(time.perf_counter() - start)
        if review["after"] != {"rows": 2, "columns": 1} or review["control"] != "PASS":
            raise SystemExit("Unexpected reduction")
        ids.add(review["review_id"])
    if len(ids) != 1:
        raise SystemExit("Unstable bundle")
    print(f"{count:,} rows | {args.runs} runs | median {statistics.median(times):.3f}s")
