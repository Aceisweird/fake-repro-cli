"""Check the public report predicates and hand controls before running any reduction."""

import subprocess
import sys
import tempfile
from pathlib import Path

from research.cases import CASES

CHECK = Path(__file__).with_name("check.py").resolve()


def main():
    for case in CASES:
        for kind, data in (("source", case.data), ("control", case.control)):
            expected = (
                "FAIL " + case.name if kind == "source" or case.name == "no-control" else "PASS"
            )
            for _ in range(3):
                with tempfile.TemporaryDirectory() as work:
                    path = Path(work, "input.csv")
                    path.write_bytes(data.encode())
                    run = subprocess.run(
                        [sys.executable, "-I", str(CHECK), path.name, case.name],
                        cwd=work,
                        capture_output=True,
                        timeout=20,
                        check=True,
                    )
                    if run.stdout not in [(expected + end).encode() for end in ("", "\n", "\r\n")]:
                        raise RuntimeError(f"{case.name} {kind} failed the verdict contract")
            print(f"{case.issue:26} {kind:8}  3/3  {expected}", flush=True)


if __name__ == "__main__":
    main()
