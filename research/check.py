"""Small executable predicates for public reports. Run with CSV path and case name."""

import csv
import io
import sys
from pathlib import Path


def check(data, case):
    sep = {"semicolon": ";", "pipe": "|"}.get(case, ",")
    header, *rows = csv.reader(io.StringIO(data, newline=""), delimiter=sep)
    if not rows or not header or any(len(row) != len(header) for row in rows):
        return "INVALID"

    if case == "duplicate":
        parsed = list(csv.DictReader(io.StringIO(data, newline="")))
        if len(set(header)) == len(header):
            return (
                "PASS"
                if all(list(row.values()) == raw for row, raw in zip(parsed, rows, strict=True))
                else "INVALID"
            )
        for j, label in enumerate(header):
            i = header.index(label)
            if i < j and any(
                raw[i] != raw[j] and row[label] == raw[j] and len(row) < len(raw)
                for row, raw in zip(parsed, rows, strict=True)
            ):
                return "FAIL duplicate"
        return "INVALID"

    if case in ("pipe", "semicolon"):
        if len(header) < 2:
            return "INVALID"
        try:
            guess = csv.Sniffer().sniff(data, delimiters=",;" if sep == ";" else None)
        except csv.Error:
            return "INVALID"
        if guess.delimiter == sep:
            return "PASS"
        if guess.delimiter == (" " if sep == "|" else ","):
            return "FAIL " + case
        return "INVALID"

    import pandas as pd

    if case == "zeros":
        keys = [row[0] for row in rows]
        if not all(k.isascii() and k.isdigit() for k in keys):
            return "INVALID"
        observed = pd.read_csv(io.StringIO(data)).iloc[:, 0].astype(str).tolist()
        if observed == keys:
            return "PASS"
        if [str(int(key)) for key in keys] == observed:
            return "FAIL zeros"
        return "INVALID"

    if case == "nul":
        actual = pd.read_csv(io.StringIO(data), engine="c", dtype=str, na_filter=False)
        if actual.values.tolist() == rows:
            return "PASS"
        truncated = [[v.partition("\x00")[0] for v in row] for row in rows]
        if truncated == actual.values.tolist() and any(
            "\x00" in value and value.partition("\x00")[2] for row in rows for value in row
        ):
            return "FAIL nul"
        return "INVALID"

    if case == "no-control":
        try:
            frame = pd.read_csv(io.StringIO(data), sep=None)
        except TypeError as exc:
            if str(exc) == "object of type 'NoneType' has no len()":
                return "FAIL no-control"
            raise
        return "PASS" if frame.shape == (len(rows), len(header)) else "INVALID"
    return "INVALID"


if __name__ == "__main__":
    print(check(Path(sys.argv[1]).read_bytes().decode("utf-8-sig"), sys.argv[2]))
