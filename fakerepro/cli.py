from __future__ import annotations

import argparse
import json
import math
import sys
from dataclasses import asdict
from pathlib import Path
from typing import Any, NoReturn

from . import __version__
from .bundle import write_new
from .demo import example
from .engine import reproduce
from .errors import Blocked, invalid
from .recipe import STARTER, Recipe, read_file
from .runner import Limits
from .ui import Terminal

QUICKSTART = """Start here
  fake-repro demo                           try the sample locally
  fake-repro init trial                     create an editable example
  fake-repro run trial/customers.csv -r trial/repro.toml

Preview is the default. Add --out FOLDER to review and save.
Only run recipes you trust. Tests execute with your user permissions."""


class Parser(argparse.ArgumentParser):
    def __init__(self, **kwargs: Any) -> None:
        super().__init__(allow_abbrev=False, **kwargs)

    def error(self, message: str) -> NoReturn:
        option = message.partition(":")[0]
        if (
            message.startswith("argument --")
            and option.startswith("argument --")
            and len(option) < 50
        ):
            raise invalid(
                "usage",
                "Check " + option[9:] + ".",
                "Run fake-repro run --help for valid options.",
            )
        raise invalid(
            "usage", "Check command options.", "Run fake-repro --help or fake-repro run --help."
        )


def parser() -> Parser:
    root = Parser(
        prog="fake-repro",
        description="Fake Repro  /  Turn a CSV failure into a small, invented example.",
        epilog=QUICKSTART,
        formatter_class=argparse.RawDescriptionHelpFormatter,
    )
    root.add_argument("--version", action="version", version=f"Fake Repro {__version__}")
    sub = root.add_subparsers(dest="action", title="commands")
    demo = sub.add_parser("demo", help="try the trailing-space bug with synthetic data")
    demo.add_argument("--rows", type=int, default=64, help="sample size (default 64)")
    init = sub.add_parser("init", help="write a starter recipe, check and sample CSV")
    init.add_argument("folder", type=Path, nargs="?", default=Path("repro"))
    run = sub.add_parser(
        "run",
        help="reduce, replace and verify local CSV files",
        description="Each test runs in a fresh folder. Only use trusted recipes.",
    )
    run.add_argument("csv", type=Path, nargs="+", help="input files, in recipe slot order")
    run.add_argument(
        "-r",
        "--recipe",
        type=Path,
        default=Path("repro.toml"),
        help="test settings (default repro.toml)",
    )
    for p in (demo, run):
        limits = p.add_argument_group("test limits")
        limits.add_argument(
            "--timeout", type=float, default=10, help="seconds per test (default 10)"
        )
        limits.add_argument(
            "--repeat", type=int, default=2, help="checks for accepted results (minimum 2)"
        )
        limits.add_argument(
            "--max-tests", type=int, default=1000, help="total process budget (default 1000)"
        )
        output = p.add_argument_group("review and export")
        output.add_argument("-o", "--out", type=Path, help="new folder for the reviewed files")
        output.add_argument(
            "--approve", metavar="ID", help="approve a previously reviewed bundle by its full ID"
        )
        output.add_argument(
            "--json", action="store_true", help="machine-readable review including every file"
        )
        output.add_argument(
            "--plain", action="store_true", help="disable terminal color and progress"
        )
    return root


def _save(
    args: argparse.Namespace, term: Terminal, review_id: str, files: dict[str, bytes]
) -> None:
    if args.approve is not None:
        if args.approve != review_id:
            raise Blocked(
                "changed",
                "The review ID does not match.",
                "Review the latest files before approving the new ID.",
                4,
            )
    elif args.json or not (sys.stdin.isatty() and sys.stdout.isatty()):
        raise Blocked(
            "approval",
            "Export requires explicit approval.",
            "Preview without --out first. Review every file, then use --out FOLDER --approve ID.",
            4,
        )
    else:
        try:
            answer = input(
                term.accent("  Type export to write these files, or Enter to cancel  > ")
            )
        except EOFError:
            answer = ""
        if answer != "export":
            raise Blocked("cancelled", "Export cancelled.", "No files written.", 4)
    write_new(args.out, files)


def execute(args: argparse.Namespace, term: Terminal) -> None:
    if args.action == "init":
        write_new(
            args.folder,
            {name: (STARTER / name).read_bytes() for name in ("check.py", "repro.toml")}
            | {"customers.csv": example(24)},
        )
        term.title("Starter ready", sys.stdout)
        print("\n  Open the new folder and review check.py and repro.toml.")
        print("  From that folder, run fake-repro run customers.csv\n")
        return
    if args.approve is not None and not args.out:
        raise invalid("approval", "Approval requires an output folder.", "Add --out FOLDER.")
    if not (
        0 < args.timeout <= 3600
        and math.isfinite(args.timeout)
        and 2 <= args.repeat <= 100
        and args.max_tests > 0
    ):
        raise invalid(
            "limits",
            "Check the test limits.",
            "Use 0 < timeout <= 3600, 2-100 repeats and a positive test budget.",
        )
    inputs: tuple[bytes, ...]
    if args.action == "demo":
        if not 2 <= args.rows <= 1_000_000:
            raise invalid("rows", "Invalid sample size.", "Choose 2 to 1,000,000 rows.")
        recipe, inputs = Recipe.load(STARTER / "repro.toml"), (example(args.rows),)
    else:
        recipe = Recipe.load(args.recipe)
        inputs = tuple(
            read_file(path, f"CSV at position {i}") for i, path in enumerate(args.csv, 1)
        )
    result = reproduce(
        inputs, recipe, Limits(args.timeout, args.repeat, args.max_tests), term.progress
    )
    if not args.json:
        term.review(result, recipe)
    if args.out:
        _save(args, term, result.review_id, result.files)
    if args.json:
        print(
            json.dumps(
                {
                    "status": "exported" if args.out else "review",
                    "review_id": result.review_id,
                    "tests": result.calls,
                    "before": dict(zip(("rows", "columns"), result.before, strict=True)),
                    "after": dict(zip(("rows", "columns"), result.after, strict=True)),
                    "failure": recipe.marker,
                    "control": "PASS",
                    "kept_headers": result.headers,
                    "edit": asdict(result.change),
                    "files": {name: body.decode() for name, body in result.files.items()},
                }
            )
        )
    else:
        print(
            "  "
            + (
                term.accent("Saved.") + " Local files only."
                if args.out
                else "Preview only. Add --out FOLDER to save after review."
            )
            + "\n"
        )


def main(argv: list[str] | None = None) -> int:
    argv = list(sys.argv[1:] if argv is None else argv)
    machine = "--json" in argv
    term = Terminal("--plain" in argv, machine)
    try:
        cli = parser()
        if not argv:
            cli.print_help()
        else:
            execute(cli.parse_args(argv), term)
        return 0
    except Blocked as exc:
        error = exc
    except KeyboardInterrupt:
        error = Blocked("interrupted", "Interrupted.", "Run again when ready.", 130)
    except (OSError, UnicodeError, OverflowError):
        error = Blocked(
            "io",
            "Local file or process error.",
            "Check permissions, the temporary folder and the configured interpreter.",
        )
    if machine:
        print(
            json.dumps(
                {
                    "status": "blocked",
                    "code": error.code,
                    "message": str(error),
                    "hint": error.hint,
                }
            )
        )
    else:
        term.error(error)
    return error.status
