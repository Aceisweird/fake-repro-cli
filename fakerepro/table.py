"""Loss-aware CSV parsing and positional operations, including duplicate headers."""

from __future__ import annotations

import csv
import io
from dataclasses import dataclass, replace
from typing import TypeAlias

from .errors import invalid

Row: TypeAlias = tuple[str, ...]
BOM = b"\xef\xbb\xbf"


@dataclass(frozen=True)
class Table:
    header: Row
    rows: tuple[Row, ...]
    delimiter: str = ","
    newline: str = "\n"
    bom: bool = False
    final_newline: bool = True

    @classmethod
    def parse(cls, data: bytes, delimiter: str = ",") -> Table:
        try:
            text = data.decode("utf-8-sig")
        except UnicodeError:
            raise invalid(
                "encoding", "The input is not UTF-8.", "Save a UTF-8 copy first."
            ) from None
        source = io.StringIO(text, newline="")
        reader = csv.reader(source, delimiter=delimiter, strict=True)
        try:
            header = tuple(next(reader, []))
            prefix = text[: source.tell()]
            if not header:
                raise invalid("header", "A header row is missing.", "Use a CSV with column names.")
            rows = []
            for index, values in enumerate(reader, 2):
                if len(values) != len(header):
                    raise invalid(
                        "row_width",
                        f"Record {index} has a different number of fields.",
                        "Check the delimiter, empty lines and quoting.",
                    )
                rows.append(tuple(values))
        except csv.Error:
            raise invalid(
                "csv",
                f"CSV parsing stopped near line {reader.line_num}.",
                "Check quoting and field lengths. Use a consistent delimiter.",
            ) from None
        newline = "\r\n" if prefix.endswith("\r\n") else "\r" if prefix.endswith("\r") else "\n"
        return cls(
            header,
            tuple(rows),
            delimiter,
            newline,
            data.startswith(BOM),
            text.endswith(("\r", "\n")),
        )

    def encode(self) -> bytes:
        output = io.StringIO(newline="")
        newline = self.newline

        class Sink:
            def write(self, record: str) -> int:
                return output.write(record[:-2] + newline)

        writer = csv.writer(Sink(), delimiter=self.delimiter, lineterminator="\r\n")
        writer.writerow(self.header)
        writer.writerows(self.rows)
        text = output.getvalue()
        if not self.final_newline:
            text = text[: -len(newline)]
        return (BOM if self.bom else b"") + text.encode()

    def select(self, indices: tuple[int, ...], columns: bool) -> Table:
        if not columns:
            return replace(self, rows=tuple(self.rows[i] for i in indices))

        def subset(row: Row) -> Row:
            return tuple(row[i] for i in indices)

        return replace(self, header=subset(self.header), rows=tuple(map(subset, self.rows)))

    def edit(self, row: int, column: int, value: str) -> Table:
        original = self.header if row == -1 else self.rows[row]
        updated = (*original[:column], value, *original[column + 1 :])
        if row == -1:
            return replace(self, header=updated)
        return replace(self, rows=(*self.rows[:row], updated, *self.rows[row + 1 :]))


Dataset: TypeAlias = tuple[Table, ...]


def shape(tables: Dataset) -> tuple[int, int]:
    return sum(len(t.rows) for t in tables), sum(len(t.header) for t in tables)


def swap(tables: Dataset, position: int, updated: Table) -> Dataset:
    return (*tables[:position], updated, *tables[position + 1 :])
