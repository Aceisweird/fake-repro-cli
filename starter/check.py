"""A self-contained, intentionally broken importer and a focused check."""

import csv
import sys


def import_customers(ids: list[str]) -> dict[str, str]:
    # Bug: removing trailing spaces collapses distinct customer IDs.
    return {value.rstrip(" "): value for value in ids}


def check(path: str) -> str:
    with open(path, encoding="utf-8-sig", newline="") as source:
        records = csv.reader(source, strict=True)
        ids = []
        try:
            header = next(records, [])
            if header.count("customer_id") != 1:
                return "INVALID"
            column = header.index("customer_id")
            for row in records:
                if len(row) != len(header) or not row[column].strip():
                    return "INVALID"
                ids.append(row[column])
        except csv.Error:
            return "INVALID"
    unique = set(ids)
    if len(ids) < 2 or len(unique) != len(ids):
        return "INVALID"
    stored = import_customers(ids)
    if len(stored) == len(ids):
        return "PASS"
    if len(stored) == len(ids) - 1 and any(
        value.endswith(" ") and value.rstrip(" ") in unique for value in ids
    ):
        return "FAIL customer-merge"
    return "INVALID"


if __name__ == "__main__":
    print(check(sys.argv[1]))
