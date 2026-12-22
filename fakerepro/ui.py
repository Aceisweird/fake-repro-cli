from __future__ import annotations

import json
import os
import shutil
import sys
import time
from typing import TextIO

from . import __version__
from .engine import Result
from .errors import Blocked
from .recipe import Recipe


def paint(text: str, code: str, enabled: bool) -> str:
    return f"\x1b[{code}m{text}\x1b[0m" if enabled else text


def visible(line: str) -> str:
    return json.dumps(line, ensure_ascii=True)[1:-1].replace('\\"', '"')


class Terminal:
    def __init__(self, plain: bool = False, quiet: bool = False) -> None:
        self.tty = not plain and not quiet and sys.stderr.isatty() and os.getenv("TERM") != "dumb"
        self.color = self.tty and "NO_COLOR" not in os.environ and sys.stdout.isatty()
        self.stage = ""
        self.last = 0.0
        self.width = min(80, shutil.get_terminal_size().columns)

    def accent(self, value: str) -> str:
        return paint(value, "1;36", self.color)

    def dim(self, value: str) -> str:
        return paint(value, "90", self.color)

    def title(self, label: str, stream: TextIO) -> None:
        print(
            "\n  " + self.accent("Fake Repro") + self.dim(f"  {__version__}    /    ") + label,
            file=stream,
        )

    def progress(self, stage: str, count: int) -> None:
        if not self.tty:
            return
        now = time.monotonic()
        if stage != self.stage or now - self.last > 0.2:
            self.last = now
            self.stage = stage
            text = f"  {stage}  /  {count:,} tests"[: max(8, self.width - 1)]
            print("\r\x1b[2K" + self.accent(text), file=sys.stderr, end="", flush=True)

    def finish(self) -> None:
        if self.stage:
            print("\r\x1b[2K", file=sys.stderr, end="", flush=True)
            self.stage = ""

    def error(self, exc: Blocked) -> None:
        self.finish()
        print(paint("  Stopped", "1;33", self.color), f" [{exc.code}]  {exc}", file=sys.stderr)
        print("  " + exc.hint, file=sys.stderr)

    def review(self, result: Result, recipe: Recipe) -> None:
        self.finish()
        self.title("Review before sharing", sys.stdout)
        x, y = result.before, result.after

        def size(dims: tuple[int, int]) -> str:
            a, b = dims
            return f"{a:,} row{'s' if a != 1 else ''} x {b} column{'s' if b != 1 else ''}"

        print(
            f"\n  {size(x)}  ->  " + self.accent(size(y)) + self.dim(f"    {result.calls} tests")
        )
        print(
            "  Reproduced   "
            + self.accent(recipe.marker)
            + "    Control   "
            + paint("PASS", "1;32", self.color)
        )
        print("  Original headers kept   " + (", ".join(map(visible, result.headers)) or "none"))
        edit = result.change
        before, after = (json.dumps(v).replace(" ", r"\u0020") for v in (edit.old, edit.new))
        print(f"  Control edit   {before} -> {after}")
        if edit.old.endswith(" ") and not edit.new.endswith(" "):
            print(self.dim("  The failing value ends with a space. The control does not."))
        print(
            "\n  "
            + self.accent(f"{len(result.files)} files")
            + "    "
            + self.dim(r"Escaped view  /  end spaces appear as \u0020")
        )
        for name, data in result.files.items():
            payload = data.decode("utf-8")
            status = (
                "CRLF"
                if payload.endswith("\r\n")
                else "LF"
                if payload.endswith("\n")
                else "no final LF"
            )
            print("\n  " + self.accent(name) + self.dim(f"    {len(data):,} bytes    {status}"))
            for line in payload.removesuffix("\n").split("\n"):
                body = line.removesuffix("\r")
                escaped = visible(body.rstrip(" ")) + r"\u0020" * (
                    len(body) - len(body.rstrip(" "))
                )
                print(
                    self.dim("  | ") + escaped + (self.dim(r"\r") if line.endswith("\r") else "")
                )
        print("\n  " + self.accent("Review ID") + "  " + result.review_id)
        print("  Check the test, data and descriptions before sharing.")
        print("  Reproduction alone cannot establish privacy or a common root cause.\n")
