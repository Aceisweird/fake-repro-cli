import itertools
import random
import unittest
from dataclasses import replace

from fakerepro.demo import example
from fakerepro.errors import Blocked
from fakerepro.privacy import Guard, controls, invent, values
from fakerepro.recipe import STARTER, Recipe
from fakerepro.reduce import ddmin, minimize
from fakerepro.runner import Verdict, classify
from fakerepro.table import Table

BASE = Recipe.load(STARTER / "repro.toml")


class TableTests(unittest.TestCase):
    def test_roundtrip(self):
        for sep, nl, bom, end in itertools.product(
            ",;|\t", ("\n", "\r\n", "\r"), [True, False], [True, False]
        ):
            t = Table(
                ("a", "a", "", "b"),
                (("𝛑", "a\r\nb", "c\rd", 'x,"\n;|'), ("", " ", "\0", "尾")),
                sep,
                nl,
                bom,
                end,
            )
            self.assertEqual(Table.parse(t.encode(), sep), t)

    def test_error_messages(self):
        for raw, code in [
            (b"\xff", "encoding"),
            (b"", "header"),
            (b'a\n"unclosed', "csv"),
            (b"a,b\nprivate\n", "row_width"),
        ]:
            with self.assertRaises(Blocked) as cm:
                Table.parse(raw)
            self.assertEqual(cm.exception.code, code)
            self.assertNotIn("private", str(cm.exception))

    def test_protocol(self):
        for code, msg, expected in [
            (0, b"FAIL match", Verdict.FAIL),
            (0, b"FAIL match\r\n", Verdict.FAIL),
            (0, b"FAIL match x", Verdict.OTHER),
            (0, b"FAIL other", Verdict.OTHER),
            (5, b"FAIL match", Verdict.ERROR),
            (1, b"", Verdict.ERROR),
            (0, b"PASS\n", Verdict.PASS),
            (0, b"INVALID", Verdict.INVALID),
            (0, b" PASS", Verdict.ERROR),
            (0, b"PASS\n\n", Verdict.ERROR),
            (0, b"\xff", Verdict.ERROR),
        ]:
            self.assertEqual(classify(code, msg, "FAIL match"), expected)

    def test_generator(self):
        with self.assertRaises(ValueError):
            example(1)
        self.assertEqual(len(Table.parse(example(20000)).rows), 20000)


class ReductionTests(unittest.TestCase):
    def test_necessary_indices(self):
        rng = random.Random(174)
        for size in range(70):
            for _ in range(4):
                needed = set(rng.sample(range(size), rng.randint(0, size)))
                self.assertEqual(ddmin(size, needed.issubset), tuple(sorted(needed)))

    def test_local_minimum(self):
        rng = random.Random(22)
        for _ in range(100):
            size = 6
            valid = {tuple(range(size))}
            for n in range(size):
                valid.update(
                    s for s in itertools.combinations(range(size), n) if rng.random() < 0.3
                )
            kept = ddmin(size, valid.__contains__)
            self.assertIn(kept, valid)
            for i in range(len(kept)):
                self.assertNotIn(kept[:i] + kept[i + 1 :], valid)

    def test_fixed_point(self):
        table = Table(("x", "y"), (("1", "1"), ("2", "2")))

        def valid(t):
            return (
                bool(t[0].rows)
                and "x" in t[0].header
                and (len(t[0].rows) == 2 or "y" not in t[0].header)
            )

        result = minimize((table,), valid)
        self.assertEqual((len(result[0].rows), result[0].header), (1, ("x",)))


class PrivacyTests(unittest.TestCase):
    def transform(self, data):
        guard = Guard.from_source(data, replace(BASE, keep_headers=()))
        fake = invent(data, guard, 0)
        self.assertIsNotNone(fake)
        self.assertTrue(guard.safe(fake))
        self.assertTrue(set(values(data)).difference({""}).isdisjoint(values(fake)))
        return guard, fake

    def test_join_dates_and_blanks(self):
        data = (
            Table(
                ("record_key", "birth_date", "code_label"),
                (("Orchard", "1998-01-03", ""), ("Orchard ", "1992-03-17", "00319")),
            ),
            Table(("order_ref", "start_time"), (("Orchard", "1998-01-03"),)),
        )
        _, (a, b) = self.transform(data)
        self.assertEqual(a.rows[0][:2], b.rows[0])
        self.assertEqual(a.rows[0][0] + " ", a.rows[1][0])
        self.assertGreater(a.rows[0][1], a.rows[1][1])
        self.assertEqual(a.rows[0][2], "")
        self.assertTrue(a.rows[1][2].startswith("00"))

    def test_collisions(self):
        data = (Table(("staff_ref",), (("demo-17",), ("DEMo-18 ",), ("Saffron",), ("Saffron ",))),)
        guard, fake = self.transform(data)
        for control, edit in controls(fake, guard):
            self.assertTrue(guard.safe(control))
            self.assertNotEqual(edit.old, edit.new)

    def test_source_disclosures(self):
        table = Table(("customer_id", "internal_reference"), (("ABC-4567", "Narrowgate"),))
        for r in (
            replace(BASE, actual="Narrowgate returned"),
            replace(BASE, script=BASE.script + b"\n# abc-4567"),
            replace(BASE, script=BASE.script + b"\n# person@example.org"),
            replace(BASE, script=BASE.script + b"\n# /home/person/foo"),
            replace(BASE, script=BASE.script + b"\n# secret='access'"),
            replace(BASE, requires="internal_reference"),
            replace(BASE, arguments=("{csv}", "Narrowgate")),
        ):
            with self.assertRaises(Blocked) as cm:
                Guard.from_source((table,), r)
            self.assertEqual(cm.exception.code, "disclosure")

    def test_header_collision(self):
        with self.assertRaises(Blocked):
            Guard.from_source((Table(("customer_id",), (("customer_id",),)),), BASE)
