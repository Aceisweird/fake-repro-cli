"""Detect numeric inference stripping significant zeros from short product codes."""

import csv
import sys

import pandas as pd


def check(path):
    with open(path, encoding="utf-8-sig", newline="") as source:
        header, *rows = csv.reader(source)
    if len(header) != 1 or not rows or any(len(row) != 1 for row in rows):
        return "INVALID"
    codes = [row[0] for row in rows]
    if not all(c.isascii() and c.isdigit() and len(c) <= 12 for c in codes):
        return "INVALID"
    observed = pd.read_csv(path).iloc[:, 0].astype(str).tolist()
    if observed == codes:
        return "PASS"
    if observed == [str(int(c)) for c in codes]:
        return "FAIL zeros"
    return "INVALID"


if __name__ == "__main__":
    print(check(sys.argv[1]))
