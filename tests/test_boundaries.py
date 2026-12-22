import contextlib
import io
import tempfile
import unittest
import warnings
from argparse import Namespace
from dataclasses import replace
from pathlib import Path
from unittest.mock import patch

from fakerepro.bundle import write_new
from fakerepro.cli import _save
from fakerepro.engine import reproduce
from fakerepro.errors import Blocked
from fakerepro.privacy import Guard, controls, invent
from fakerepro.recipe import STARTER, Recipe, local_path
from fakerepro.reduce import minimize
from fakerepro.starter.check import check
from fakerepro.table import Table
from fakerepro.ui import Terminal

BASE = Recipe.load(STARTER / "repro.toml")


class BoundaryTests(unittest.TestCase):
    def test_manual_check(self):
        with tempfile.TemporaryDirectory() as d:
            path = Path(d) / "input.csv"
            for data, verdict in [
                ("customer_id\ndemo-17\ndemo-17 \n", "FAIL customer-merge"),
                ("customer_id\ndemo-17\ndemo-18\n", "PASS"),
                ("customer_id\nx\nx\n", "INVALID"),
                ("customer_id\nx\n", "INVALID"),
                ("customer_id\nx \nx  \n", "INVALID"),
                ("renamed\na\nb\n", "INVALID"),
            ]:
                path.write_text(data)
                self.assertEqual(check(str(path)), verdict)

    def test_prompt(self):
        with tempfile.TemporaryDirectory() as parent:
            dest = Path(parent) / "approved"
            args = Namespace(approve=None, out=dest, json=False)
            with (
                patch("sys.stdin.isatty", return_value=True),
                patch("sys.stdout.isatty", return_value=True),
            ):
                for value in ("yes", "", "EXPORT"):
                    with patch("builtins.input", return_value=value), self.assertRaises(Blocked):
                        _save(args, Terminal(), "sample", {})
                    self.assertFalse(dest.exists())
                with patch("builtins.input", side_effect=EOFError), self.assertRaises(Blocked):
                    _save(args, Terminal(), "sample", {})
                with patch("builtins.input", return_value="export"):
                    _save(args, Terminal(), "sample", {"one": b"checked"})
                self.assertEqual((dest / "one").read_bytes(), b"checked")

    def test_input_count(self):
        with self.assertRaises(Blocked):
            reproduce((), BASE)

    def test_unsafe_targets(self):
        with tempfile.TemporaryDirectory() as work:
            parent = Path(work)
            for target in ("../escape", "a/b.csv", "NUL", "con.txt", "file:stream", ".."):
                with self.assertRaises(Blocked):
                    write_new(parent / "out", {target: b"bad"})
            self.assertFalse(list(parent.iterdir()))
        self.assertFalse(local_path(Path("//files.example.invalid/share/report.csv")))

    def test_formula_headers(self):
        for h in ("=1+1", "+cmd", "-formula", "@read", "\uff1dSUM(2)"):
            with self.assertRaises(Blocked):
                Guard.from_source((Table((h,), ()),), replace(BASE, keep_headers=(h,)))

    def test_no_formula_invention(self):
        table = Table(("unshared",), (("=SUM(7,8)",), (" @private",), ("=2+2",)))
        guard = Guard.from_source((table,), replace(BASE, keep_headers=()))
        for i in range(3):
            fake = invent((table,), guard, i)
            self.assertTrue(guard.safe(fake))
            for row in fake[0].rows:
                self.assertFalse(row[0].strip().startswith(("=", "+", "-", "@")))

    def test_distinct_equivalents(self):
        data = (
            Table(("stock_ref",), (("00342",), ("342",), ("MARBLE",), ("Marble",), ("marble",))),
        )
        guard = Guard.from_source(data, replace(BASE, keep_headers=()))
        fake = invent(data, guard, 0)
        a, b, c, d, e = [r[0] for r in fake[0].rows]
        self.assertEqual(int(a), int(b))
        self.assertEqual(len({a, b, c, d, e}), 5)
        self.assertEqual(c.casefold(), d.casefold())
        self.assertEqual(c.casefold(), e)

    def test_collision_proposal_rejected(self):
        records = (("dup",), ("dup ",), *((str(i),) for i in range(50)))
        data = (Table(("ident",), records),)
        calls = []

        def predicate(tables):
            calls.append(tables[0].rows)
            return {("7",), ("42",)}.issubset(tables[0].rows)

        selection = minimize(data, predicate)
        self.assertEqual(calls[0], records[:2])
        self.assertEqual(selection[0].rows, (("7",), ("42",)))

    def test_collision_proposal_accepted(self):
        data = (Table(("key",), (*tuple((str(i),) for i in range(60)), ("12 ",))),)

        def valid(tables):
            return {("12",), ("12 ",)}.issubset(tables[0].rows)

        result = minimize(data, valid)
        self.assertEqual(result[0].rows, (("12",), ("12 ",)))

    def test_non_decodable_text(self):
        guard = Guard(frozenset({"client183", "xy"}), frozenset())
        for source in (
            b"x=b'client\\x31\\x38\\x33'",
            b'print("code XY")',
            b"x='bad\x00'",
            b"x=",
            b"#\xe2\x80\xad",
        ):
            with self.assertRaises(Blocked):
                guard.screen(replace(BASE, script=source))

    def test_no_raw_warnings(self):
        output = io.StringIO()
        with warnings.catch_warnings(), contextlib.redirect_stderr(output):
            warnings.simplefilter("always")
            with self.assertRaises(Blocked):
                Guard(frozenset({"sensitive"}), frozenset()).screen(
                    replace(BASE, script=b'print("sensitive\\q")')
                )
        self.assertEqual(output.getvalue(), "")

    def test_output_overlap(self):
        with self.assertRaises(Blocked):
            Guard(frozenset({"private314"}), frozenset()).check_output(
                {"output": b"value,PRIVATE314x"}
            )

    def test_structural_values(self):
        data = (
            Table(
                ("ref", "contact", "calendar", "amount"),
                (
                    (" \t", "user@example.org", "2032-01-01", "-012.90"),
                    ("hidden\0leaf", "other@contact.net", "2000-01-09", "0.00"),
                ),
            ),
        )
        guard = Guard.from_source(data, replace(BASE, keep_headers=()))
        fake = invent(data, guard, 0)
        self.assertIn("@example.invalid", fake[0].rows[0][1])
        self.assertIn("\x00", fake[0].rows[1][0])
        self.assertGreater(fake[0].rows[0][2], fake[0].rows[1][2])
        self.assertTrue(guard.safe(fake))
        for candidate, _ in controls(fake, guard):
            self.assertTrue(guard.safe(candidate))

    def test_duplicate_header(self):
        data = (Table(("secret-h", "secret-h"), (("left", "right"),)),)
        guard = Guard.from_source(data, replace(BASE, keep_headers=()))
        fake = invent(data, guard, 0)
        other, edit = next(controls(fake, guard))
        self.assertEqual(edit.row, -1)
        self.assertEqual(len(set(other[0].header)), 2)

    def test_unknown_shareable_header(self):
        with self.assertRaises(Blocked):
            Guard.from_source((Table(("wrong",), ()),), BASE)
