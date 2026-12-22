"""Load an explicit, portable test contract. No shell or command interpolation."""

from __future__ import annotations

import os
import re
import shutil
import stat
import sys
import tomllib
from dataclasses import dataclass
from pathlib import Path

from .errors import invalid

STARTER = Path(__file__).with_name("starter")
FIELDS = {"command", "failure", "expected", "actual", "keep_headers", "delimiter", "requires"}
RUNTIMES = {"python": ".py", "python3": ".py", "node": ".js", "ruby": ".rb", "perl": ".pl"}
TOKEN = re.compile(r"[a-zA-Z0-9][a-zA-Z0-9._-]{0,63}")
SCRIPT_LIMIT = 64 * 1024
DEVICE = re.compile(r"(?i)(?:con|prn|aux|nul|com[1-9]|lpt[1-9])(?:\.|$)")


def local_path(path: Path) -> bool:
    if str(path).startswith(("\\\\", "//")):
        return False
    if sys.platform == "win32":
        if ":" in str(path)[len(path.drive) :] or any(DEVICE.match(part) for part in path.parts):
            return False
        for part in reversed((path, *path.parents)):
            try:
                if part.lstat().st_file_attributes & stat.FILE_ATTRIBUTE_REPARSE_POINT:
                    return False
            except FileNotFoundError:
                continue
    return not path.is_symlink()


def placeholder(index: int) -> str:
    return "{csv}" if index == 0 else f"{{csv{index + 1}}}"


def filenames(prefix: str, count: int) -> tuple[str, ...]:
    return tuple(f"{prefix}{i + 1 if i else ''}.csv" for i in range(count))


def read_file(path: Path, what: str, *, limit: int | None = None) -> bytes:
    try:
        if local_path(path) and path.is_file():
            with path.open("rb") as stream:
                contents = stream.read(limit + 1 if limit else -1)
            if limit and len(contents) > limit:
                raise invalid(
                    "size", f"The {what} exceeds {limit:,} bytes.", "Use a smaller file."
                )
            return contents
    except OSError:
        pass
    raise invalid(
        "read",
        f"Could not read the {what}.",
        "Use a readable local file, not a symlink or directory. Check the path.",
    )


def _label(data: dict[str, object], key: str) -> str:
    value = data.get(key)
    if (
        not isinstance(value, str)
        or not value.strip()
        or not value.isprintable()
        or len(value) > 300
    ):
        raise invalid(
            "recipe_field",
            f"Check the '{key}' field.",
            "Use a nonempty line of up to 300 printable characters.",
        )
    return value.strip()


@dataclass(frozen=True)
class Recipe:
    runtime: str
    script: bytes
    arguments: tuple[str, ...]
    failure: str
    expected: str
    actual: str
    keep_headers: tuple[str, ...] = ()
    delimiter: str = ","
    requires: str = ""

    @property
    def script_name(self) -> str:
        return "check" + RUNTIMES[self.runtime]

    @property
    def marker(self) -> str:
        return f"FAIL {self.failure}"

    @property
    def count(self) -> int:
        return sum(arg.startswith("{") for arg in self.arguments)

    def command(self, names: tuple[str, ...], *, local: bool = True) -> list[str]:
        binary = self.runtime
        python = binary in ("python", "python3")
        if local:
            if python:
                binary = sys.executable
            else:
                found = None
                for directory in os.get_exec_path():
                    if not Path(directory).is_absolute() or directory.startswith(("\\\\", "//")):
                        continue
                    name = binary + ".exe" if sys.platform == "win32" else binary
                    found = shutil.which(str(Path(directory, name)))
                    if found:
                        break
                if not found:
                    raise invalid(
                        "runtime",
                        "The configured runtime is unavailable.",
                        "Install the local interpreter and check your PATH.",
                    )
                binary = str(Path(found).resolve())
        prefix = [binary, "-I", "-B"] if python else [binary]
        paths = {placeholder(i): name for i, name in enumerate(names)}
        return [*prefix, self.script_name, *(paths.get(arg, arg) for arg in self.arguments)]

    @classmethod
    def load(cls, path: Path) -> Recipe:
        raw = read_file(path, "recipe", limit=SCRIPT_LIMIT)
        try:
            data = tomllib.loads(raw.decode("utf-8-sig"))
        except (ValueError, RecursionError):
            raise invalid(
                "recipe",
                "The recipe is not valid UTF-8 TOML.",
                "Compare it with a fresh 'fake-repro init' recipe.",
            ) from None
        if set(data) - FIELDS:
            raise invalid(
                "recipe_keys",
                "The recipe contains an unknown option.",
                "Supported fields are " + ", ".join(sorted(FIELDS)) + ".",
            )
        cmd = data.get("command")
        if not isinstance(cmd, list) or len(cmd) < 3 or not all(isinstance(s, str) for s in cmd):
            raise invalid(
                "command",
                "Provide one command as a TOML array.",
                'For example, command = ["python", "check.py", "{csv}"].',
            )
        runtime, script, *args = cmd
        if (
            runtime not in RUNTIMES
            or not script.endswith(RUNTIMES[runtime])
            or not TOKEN.fullmatch(script)
        ):
            raise invalid(
                "script",
                "Use a supported runtime and a local script filename.",
                "Put a .py, .js, .rb or .pl file beside the recipe. Use python, node, ruby or perl.",
            )
        slots = sorted(a for a in args if not TOKEN.fullmatch(a))
        if not slots or slots != sorted(placeholder(i) for i in range(len(slots))):
            raise invalid(
                "arguments",
                "The command needs one slot for each CSV.",
                "Use {csv}, then {csv2}, {csv3} as needed. Use simple public words for extra arguments.",
            )
        marker = _label(data, "failure")
        if not TOKEN.fullmatch(marker):
            raise invalid("failure", "Use a short failure ID.", "For example, customer-merge.")
        headers = data.get("keep_headers", [])
        if not isinstance(headers, list) or not all(
            isinstance(h, str) and h.strip() and h.isprintable() and len(h) <= 128 for h in headers
        ):
            raise invalid(
                "keep_headers",
                "Check 'keep_headers'.",
                "List only shareable, nonempty column names.",
            )
        delimiter = data.get("delimiter", ",")
        if delimiter not in (",", ";", "|", "\t"):
            raise invalid(
                "delimiter", "Unsupported delimiter.", "Use comma, semicolon, pipe or tab."
            )
        source = read_file(path.parent / script, "test script", limit=SCRIPT_LIMIT)
        try:
            source.decode("utf-8")
        except UnicodeError:
            raise invalid(
                "script_encoding", "The test is not UTF-8.", "Save a UTF-8 copy."
            ) from None
        expected, actual = _label(data, "expected"), _label(data, "actual")
        if expected == actual:
            raise invalid(
                "behavior",
                "Expected and actual behavior are identical.",
                "Describe how the specific result differs.",
            )
        return cls(
            runtime,
            source,
            tuple(args),
            marker,
            expected,
            actual,
            tuple(headers),
            delimiter,
            _label(data, "requires") if "requires" in data else "",
        )
