"""Make synthetic data with two distant, distinct IDs that the importer merges."""

import argparse
import csv
import io
from pathlib import Path


def example(count: int) -> bytes:
    if count < 2:
        raise ValueError("Use at least two rows.")
    with io.StringIO(newline="") as stream:
        writer = csv.writer(stream)
        writer.writerow(["customer_id", "email", "signed_up", "note"])
        for i in range(count):
            key = f"member-{i:07}"
            if i == count // 5:
                key = "member-unique"
            elif i == count - 1 - count // 5:
                key = "member-unique "
            writer.writerow(
                [
                    key,
                    f"contact{i}@example.invalid",
                    f"2024-04-{i % 28 + 1:02}",
                    'Two lines,\n"quoted"' if i % 11 == 0 else "",
                ]
            )
        return stream.getvalue().encode()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("destination", type=Path)
    parser.add_argument("--rows", type=int, default=20_000)
    args = parser.parse_args()
    payload = example(args.rows)
    with args.destination.open("xb") as output:
        output.write(payload)
