"""Execute one trusted test in a new directory for each observation."""

from __future__ import annotations

import contextlib
import os
import signal
import subprocess
import sys
import tempfile
import threading
from collections.abc import Callable, Mapping
from dataclasses import dataclass
from enum import Enum
from pathlib import Path

from .errors import Blocked
from .recipe import Recipe, filenames


class Verdict(Enum):
    FAIL = "target"
    PASS = "pass"
    INVALID = "invalid"
    OTHER = "other_failure"
    ERROR = "test_error"


@dataclass(frozen=True)
class Limits:
    timeout: float = 10.0
    repeat: int = 2
    max_tests: int = 1000


def classify(status: int, output: bytes, marker: str) -> Verdict:
    if status != 0:
        return Verdict.ERROR
    # Remove at most one line ending. Never match a log substring.
    if output.endswith(b"\r\n"):
        output = output[:-2]
    elif output.endswith(b"\n"):
        output = output[:-1]
    if output == marker.encode("ascii"):
        return Verdict.FAIL
    if output == b"PASS":
        return Verdict.PASS
    if output == b"INVALID":
        return Verdict.INVALID
    return Verdict.OTHER if output.startswith(b"FAIL ") else Verdict.ERROR


def _environment(root: Path) -> dict[str, str]:
    allow = ("PATH", "SystemRoot", "WINDIR", "SYSTEMDRIVE", "LANG", "LC_ALL", "TZ")
    env = {key: os.environ[key] for key in allow if key in os.environ}
    for name in ("HOME", "USERPROFILE", "TMP", "TEMP", "TMPDIR"):
        env[name] = str(root)
    return env


def _terminate(proc: subprocess.Popen[bytes]) -> None:
    if sys.platform != "win32":
        with contextlib.suppress(ProcessLookupError):
            os.killpg(proc.pid, signal.SIGKILL)
    elif os.name == "nt" and proc.poll() is None:
        taskkill = Path(os.environ["SYSTEMROOT"], "System32", "taskkill.exe")
        with contextlib.suppress(OSError, subprocess.TimeoutExpired):
            subprocess.run(
                [str(taskkill), "/PID", str(proc.pid), "/T", "/F"],
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
                timeout=3,
                check=False,
            )
    if proc.poll() is None:
        proc.kill()
    proc.wait()


def _execute(command: list[str], root: Path, timeout: float) -> tuple[int, bytes]:
    # Bound stdout in memory. A noisy adapter must never create a log file.
    read_fd, write_fd = os.pipe()
    try:
        try:
            proc = subprocess.Popen(
                command,
                stdin=subprocess.DEVNULL,
                stdout=write_fd,
                stderr=subprocess.DEVNULL,
                cwd=root,
                env=_environment(root),
                start_new_session=(os.name == "posix"),
            )
        finally:
            os.close(write_fd)
    except BaseException:
        os.close(read_fd)
        raise

    output = bytearray()

    def receive() -> None:
        with os.fdopen(read_fd, "rb") as reader, contextlib.suppress(OSError):
            output.extend(reader.read(129))

    thread = threading.Thread(target=receive, daemon=True)
    try:
        thread.start()
        status = proc.wait(timeout=timeout)
        thread.join(timeout=min(1.0, timeout))
        if thread.is_alive():
            _terminate(proc)
            raise Blocked(
                "open_pipe",
                "A child process kept the test output open.",
                "Wait for all child processes in your test.",
            )
    except subprocess.TimeoutExpired:
        _terminate(proc)
        thread.join(timeout=1.0)
        raise Blocked(
            "timeout",
            "A test exceeded the time limit.",
            "Check the script locally or increase --timeout.",
        ) from None
    except BaseException:
        if proc.poll() is None:
            _terminate(proc)
        raise
    return status, bytes(output)


class Runner:
    def __init__(self, recipe: Recipe, limits: Limits, progress: Callable[[int], None]) -> None:
        self.recipe = recipe
        self.limits = limits
        self.progress = progress
        self.calls = 0

    def observe(self, files: Mapping[str, bytes], names: tuple[str, ...]) -> Verdict:
        if self.calls >= self.limits.max_tests:
            raise Blocked(
                "budget", "Reached the test budget.", "Try a narrower input or raise --max-tests."
            )
        self.calls += 1
        self.progress(self.calls)
        with tempfile.TemporaryDirectory(prefix="fake-repro-") as temp:
            root = Path(temp)
            for name, payload in files.items():
                (root / name).write_bytes(payload)
            status, output = _execute(self.recipe.command(names), root, self.limits.timeout)
            for name, payload in files.items():
                path = root / name
                if (
                    path.is_symlink()
                    or not path.is_file()
                    or path.stat().st_size != len(payload)
                    or path.read_bytes() != payload
                ):
                    raise Blocked(
                        "modified",
                        "The test changed a staged file.",
                        "Read inputs without modifying them.",
                    )
        return classify(status, output, self.recipe.marker)

    def stable(self, files: Mapping[str, bytes], names: tuple[str, ...], want: Verdict) -> Verdict:
        first = self.observe(files, names)
        if first == want:
            for _ in range(self.limits.repeat - 1):
                if self.observe(files, names) != first:
                    raise Blocked(
                        "unstable",
                        "The same input produced conflicting results.",
                        "Remove time, randomness and external state from the test.",
                    )
        return first

    def try_inputs(self, inputs: tuple[bytes, ...], want: Verdict = Verdict.FAIL) -> Verdict:
        names = filenames("input", len(inputs))
        files = dict(zip(names, inputs, strict=True))
        files[self.recipe.script_name] = self.recipe.script
        return self.stable(files, names, want)
