import os
import shutil
import sys
import tempfile
import unittest
from dataclasses import replace
from pathlib import Path
from unittest.mock import patch

from fakerepro.demo import example
from fakerepro.engine import DEFAULT_LIMITS, reproduce
from fakerepro.errors import Blocked
from fakerepro.recipe import STARTER, Recipe
from fakerepro.runner import Limits, Runner, Verdict

BASE = Recipe.load(STARTER / "repro.toml")
PRIVATE = b"record_key\nCanary773\n"


def custom(source, **kwargs):
    return replace(BASE, script=source.encode(), keep_headers=(), **kwargs)


class Execution(unittest.TestCase):
    def blocked(self, code, source, limits=DEFAULT_LIMITS, data=PRIVATE):
        with self.assertRaises(Blocked) as cm:
            reproduce((data,), custom(source), limits)
        self.assertEqual(cm.exception.code, code)
        self.assertNotIn("Canary", str(cm.exception))

    def test_verdict(self):
        for source, code in (
            ('print("FAIL customer-merge"); raise SystemExit(1)', "test_error"),
            ('raise RuntimeError("Sensitive log")', "test_error"),
            ('print("FAIL other")', "other_failure"),
            ('print("FAIL customer-merge\\nPASS")', "other_failure"),
            ('print("PASS")', "pass"),
            ('print("INVALID")', "invalid"),
            ('print("X"*500000)', "test_error"),
            ('print("FAIL customer-merge")', "control"),
        ):
            with self.subTest(code=code):
                self.blocked(code, source)

    def test_budget_and_timeout(self):
        self.blocked("budget", 'print("FAIL customer-merge")', Limits(max_tests=1))
        self.blocked("timeout", "import time\ntime.sleep(2)", Limits(timeout=0.1))

    def test_modified_input(self):
        self.blocked(
            "modified", 'import sys\nopen(sys.argv[1],"w").close()\nprint("FAIL customer-merge")'
        )

    def test_replacement_required(self):
        self.blocked(
            "replacement",
            """import sys
s=open(sys.argv[1]).read()
print("FAIL customer-merge" if "Can"+"ary773" in s else "PASS")
""",
        )

    def test_invalid_is_not_pass(self):
        self.blocked(
            "control",
            """import sys
s=open(sys.argv[1]).read().splitlines()
print("FAIL customer-merge" if len(s)>1 and s[1] else "INVALID")
""",
        )

    def test_roundtrip_required(self):
        self.blocked(
            "roundtrip",
            """import sys
print("FAIL customer-merge" if '"' in open(sys.argv[1]).read() else "PASS")
""",
            data=b'record_key\n"Canary773"\n',
        )

    def test_export_replayed(self):
        with self.assertRaises(Blocked) as cm:
            reproduce(
                (example(2),),
                replace(
                    BASE,
                    script=b"""import sys
if sys.argv[1].startswith("failing"):
    print("PASS")
    raise SystemExit()
"""
                    + BASE.script,
                ),
            )
        self.assertEqual(cm.exception.code, "replay")

    def test_no_environment_or_carryover(self):
        source = """import os, sys
from pathlib import Path
assert "FR_PRIVATE" not in os.environ
assert set(os.listdir())=={"input.csv","check.py"}
Path("extra.log").write_text("sensitive")
print("private output",file=sys.stderr)
print("FAIL customer-merge")
"""
        with patch.dict(os.environ, FR_PRIVATE="token"):
            result = Runner(custom(source), Limits(), lambda n: None).try_inputs((PRIVATE,))
        self.assertEqual(result, Verdict.FAIL)

    def test_repeats(self):
        for expected in (Verdict.PASS, Verdict.FAIL):
            runner = Runner(BASE, Limits(), lambda n: None)
            with (
                patch.object(runner, "observe", side_effect=(expected, Verdict.ERROR)),
                self.assertRaises(Blocked) as cm,
            ):
                runner.try_inputs((PRIVATE,), expected)
            self.assertEqual(cm.exception.code, "unstable")

    def test_linked(self):
        check = custom(
            """import csv,sys
a,b=[list(csv.reader(open(p, newline="")))[1:] for p in sys.argv[1:]]
if not a or not b or len(a[0])<2 or len(b[0])<2:
    print("INVALID")
elif a[0][0]==b[0][0] and a[0][1]>b[0][1]:
    print("FAIL customer-merge")
else:
    print("PASS")
""",
            arguments=("{csv}", "{csv2}"),
        )
        inputs = (
            b"sku_ref,arrival\nCanary773,2020-12-09\n",
            b"item_ref,dispatch\nCanary773,2019-06-30\n",
        )
        result = reproduce(inputs, check)
        self.assertEqual(len(result.files), 6)
        self.assertNotIn(b"Canary773", b"".join(result.files.values()))
        self.assertIn(b"failing.csv failing2.csv", result.files["README.md"])

    @unittest.skipUnless(shutil.which("node"), "Node is optional")
    def test_node(self):
        recipe = custom('console.log("PASS")', runtime="node")
        self.assertEqual(
            Runner(recipe, Limits(), lambda n: None).try_inputs((PRIVATE,), Verdict.PASS),
            Verdict.PASS,
        )

    def test_runtime_missing(self):
        with patch("shutil.which", return_value=None), self.assertRaises(Blocked):
            custom("", runtime="ruby").command(("input.csv",))
        self.assertEqual(BASE.command(("input.csv",))[0], sys.executable)

    def test_flaky_real_process(self):
        with tempfile.TemporaryDirectory() as work:
            marker = Path(work) / "flip"
            source = f"""from pathlib import Path
p=Path({str(marker)!r})
print("PASS" if p.exists() else "FAIL customer-merge")
p.touch()"""
            runner = Runner(custom(source), Limits(), lambda n: None)
            with self.assertRaises(Blocked) as cm:
                runner.try_inputs((PRIVATE,))
            self.assertEqual(cm.exception.code, "unstable")
