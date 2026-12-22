import contextlib
import io
import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from fakerepro.bundle import fingerprint, write_new
from fakerepro.cli import main
from fakerepro.errors import Blocked
from fakerepro.recipe import STARTER, Recipe, read_file
from fakerepro.ui import Terminal, visible


def invoke(*args):
    stdout, stderr = io.StringIO(), io.StringIO()
    with contextlib.redirect_stdout(stdout), contextlib.redirect_stderr(stderr):
        status = main(list(map(str, args)))
    return status, stdout.getvalue(), stderr.getvalue()


class TempTest(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.path = Path(self.temp.name)


class RecipeTests(TempTest):
    def test_bad_options(self):
        base = (STARTER / "repro.toml").read_text()
        (self.path / "check.py").write_text('print("PASS")')
        path = self.path / "repro.toml"
        for text in [
            "[\n",
            "command='shell'",
            base + "\nextra=1",
            base.replace("customer-merge", "bad word"),
            base.replace("check.py", "../check.py"),
            base.replace("python", "bash"),
            base.replace("{csv}", "{csv2}"),
            base.replace('["customer_id"]', "false"),
            base.replace('delimiter = ","', 'delimiter = "ab"'),
            base.replace("expected =", 'expected = ""\n#'),
            base.replace('"{csv}"', '"{csv}", "{csv}"'),
            base.replace('"{csv}"', '"{csv}", "--shell"'),
        ]:
            path.write_text(text)
            with self.subTest(text=text[:12]), self.assertRaises(Blocked):
                Recipe.load(path)

    def test_invalid_script(self):
        (self.path / "check.py").write_bytes(b"\xff")
        recipe = self.path / "repro.toml"
        recipe.write_bytes((STARTER / "repro.toml").read_bytes())
        with self.assertRaises(Blocked):
            Recipe.load(recipe)
        with self.assertRaises(Blocked):
            read_file(recipe, "recipe", limit=4)

    def test_numbered_slots(self):
        path = self.path / "repro.toml"
        path.write_text(
            (STARTER / "repro.toml").read_text().replace('"{csv}"', '"{csv2}", "public", "{csv}"')
        )
        (self.path / "check.py").write_bytes(b"pass")
        recipe = Recipe.load(path)
        self.assertEqual(recipe.count, 2)
        self.assertEqual(recipe.command(("a", "b"))[-3:], ["b", "public", "a"])


class CLITests(TempTest):
    def test_start(self):
        self.assertIn("Start here", invoke()[1])
        dest = self.path / "starter project"
        self.assertEqual(invoke("init", dest)[0], 0)
        self.assertEqual(invoke("init", dest)[0], 4)
        status, out, err = invoke(
            "run", dest / "customers.csv", "-r", dest / "repro.toml", "--plain"
        )
        self.assertEqual((status, err), (0, ""))
        self.assertIn("Review ID", out)
        self.assertIn(r"demo-17\u0020", out)
        self.assertNotIn("\x1b", out)
        self.assertNotIn("member-", out)

    def test_export_and_replay(self):
        dest = self.path / "reviewed folder"
        args = ("demo", "--rows", "2", "--json")
        status, output, err = invoke(*args)
        self.assertEqual((status, err), (0, ""))
        preview = json.loads(output)
        self.assertEqual(preview["status"], "review")
        self.assertEqual(preview["after"], {"rows": 2, "columns": 1})
        self.assertFalse(list(self.path.iterdir()))
        status, out, err = invoke(*args, "--approve", preview["review_id"], "--out", dest)
        self.assertEqual((status, err), (0, ""))
        self.assertEqual(json.loads(out)["status"], "exported")
        files = {f.name: f.read_bytes() for f in dest.iterdir()}
        self.assertEqual(fingerprint(files), preview["review_id"])
        self.assertEqual(set(files), {"failing.csv", "control.csv", "check.py", "README.md"})
        for name, data in files.items():
            self.assertEqual(data.decode(), preview["files"][name])
        for filename, want in (("failing.csv", "FAIL customer-merge"), ("control.csv", "PASS")):
            p = subprocess.run(
                [sys.executable, "-I", "-B", "check.py", filename],
                cwd=dest,
                capture_output=True,
                text=True,
                check=True,
                timeout=10,
            )
            self.assertEqual(p.stdout.strip(), want)

    def test_unsigned_and_stale(self):
        dest = self.path / "nothing"
        for args in [(), ("--approve", "deadbeef")]:
            status, out, err = invoke("demo", "--json", "--rows", 2, "--out", dest, *args)
            self.assertEqual((status, err), (4, ""))
            self.assertEqual(json.loads(out)["status"], "blocked")
            self.assertFalse(dest.exists())

    def test_invalid_json(self):
        for args in (
            ("demo", "--rows", 1),
            ("run", "absent.csv"),
            ("demo", "--approve", "a"),
            ("demo", "--timeout", "nan"),
            ("demo", "--repeat", 1),
            ("demo", "--max-tests", 0),
            ("run",),
            ("demo", "--timeout", "bad"),
        ):
            status, out, err = invoke(*args, "--json")
            self.assertEqual((status, err), (2, ""))
            self.assertEqual(json.loads(out)["status"], "blocked")
            self.assertNotIn("absent", out)

    def test_no_files_or_logs_on_error(self):
        invoke("init", self.path / "project")
        project = self.path / "project"
        (project / "check.py").write_text(
            'import sys\nprint("SECRET LOG", file=sys.stderr)\nraise SystemExit(1)'
        )
        status, out, err = invoke(
            "run",
            project / "customers.csv",
            "-r",
            project / "repro.toml",
            "--out",
            self.path / "out",
        )
        self.assertEqual((status, out), (3, ""))
        self.assertNotIn("SECRET", err)
        self.assertNotIn(str(project), err)
        self.assertFalse((self.path / "out").exists())

    def test_partial_write(self):
        folder = self.path / "new"
        with self.assertRaises(Blocked):
            write_new(folder, {"ok": b"x", "missing/nested": b"x"})
        self.assertFalse(folder.exists())

    def test_tty(self):
        with (
            patch("sys.stdout", io.StringIO()) as stdout,
            patch("sys.stderr", io.StringIO()) as stderr,
            patch.dict("os.environ", TERM="xterm"),
        ):
            with (
                patch.object(stdout, "isatty", return_value=True),
                patch.object(stderr, "isatty", return_value=True),
            ):
                term = Terminal()
                term.progress("Stage", 1)
                term.finish()
            self.assertIn("Stage", stderr.getvalue())
        self.assertNotIn("\x1b", visible("\x1b[0m"))
