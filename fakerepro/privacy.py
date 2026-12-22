"""Screen shareable text and replace values across all inputs together."""

from __future__ import annotations

import ast
import re
import unicodedata
import warnings
from collections.abc import Iterator
from dataclasses import dataclass, replace
from datetime import date, timedelta
from itertools import chain

from .errors import Blocked, invalid
from .recipe import Recipe
from .table import Dataset, swap

RISK = re.compile(
    r"(?i)-----BEGIN [\w ]*PRIVATE KEY|(?:gh[pousr]_|github_pat_|sk-)[\w-]{12,}"
    r"|AKIA[A-Z0-9]{16}|(?<![\w.+-])[\w.+-]+@[\w.-]+\.[a-z]{2,}"
    r"|(?:password|api_?key|secret|access_?token)\s*[:=]\s*['\"][^'\"]+"
    r"|(?:[a-z]:[\\/]|/(?:home|Users|root|private|var|tmp)/)"
)
DATE = re.compile(r"[0-9]{4}-[0-9]{2}-[0-9]{2}")
NUMBER = re.compile(r"([+-]?)([0-9]+)(\.[0-9]+)?")
SPACE = " \t\r\n"


def normalize(value: str) -> str:
    return unicodedata.normalize("NFKC", value).casefold().strip()


def values(data: Dataset) -> Iterator[str]:
    for table in data:
        yield from chain.from_iterable(table.rows)


def is_date(value: str) -> bool:
    if DATE.fullmatch(value):
        try:
            date.fromisoformat(value)
            return True
        except ValueError:
            pass
    return False


def formula(value: str) -> bool:
    v = unicodedata.normalize("NFKC", value).lstrip()
    return v.startswith(("=", "+", "-", "@")) and NUMBER.fullmatch(v) is None


def disclosure() -> Blocked:
    return Blocked(
        "disclosure",
        "A shareable field may contain private text.",
        "Check the script, arguments, descriptions and allowed headers for source values, paths or credentials.",
    )


@dataclass(frozen=True)
class Guard:
    private: frozenset[str]
    approved: frozenset[str]

    @classmethod
    def from_source(cls, dataset: Dataset, recipe: Recipe) -> Guard:
        headers = {h for t in dataset for h in t.header}
        approved = frozenset(recipe.keep_headers)
        if any(formula(label) for label in approved):
            raise disclosure()
        if not approved <= headers:
            raise invalid(
                "unknown_header",
                "An approved header is missing.",
                "Check keep_headers and the delimiter in the recipe.",
            )
        private = frozenset(
            k for s in chain(values(dataset), headers - approved) if (k := normalize(s))
        )
        guard = cls(private, approved)
        guard.screen(recipe)
        return guard

    def screen(self, recipe: Recipe) -> None:
        source = recipe.script.decode("utf-8-sig")
        text = [
            recipe.failure,
            recipe.expected,
            recipe.actual,
            recipe.requires,
            *recipe.keep_headers,
            *recipe.arguments,
        ]
        if recipe.script_name.endswith(".py"):
            try:
                with warnings.catch_warnings():
                    warnings.simplefilter("ignore")
                    tree = ast.parse(source)
            except (SyntaxError, ValueError, RecursionError):
                raise invalid(
                    "syntax",
                    "The Python check could not be parsed.",
                    "Fix the syntax in your test script.",
                ) from None
            text.extend(
                node.value if isinstance(node.value, str) else node.value.decode("utf-8", "ignore")
                for node in ast.walk(tree)
                if isinstance(node, ast.Constant) and isinstance(node.value, (str, bytes))
            )
        if any(normalize(part) in self.private for part in text) or any(
            normalize(word) in self.private
            for line in text
            for word in re.findall(r"\w{2,}", line)
        ):
            raise disclosure()
        joined = "\n".join([source, *text])
        if RISK.search(joined) or any(
            unicodedata.category(ch) in ("Cc", "Cf") and ch not in SPACE for ch in source
        ):
            raise disclosure()
        folded = normalize(joined)
        if any(len(token) >= 4 and token in folded for token in self.private):
            raise disclosure()

    def check_output(self, files: dict[str, bytes]) -> None:
        folded = normalize("\n".join(data.decode() for data in files.values()))
        if any(len(token) >= 6 and token in folded for token in self.private):
            raise disclosure()

    def clear(self, value: str) -> bool:
        return normalize(value) not in self.private and not formula(value)

    def safe(self, data: Dataset) -> bool:
        return all(self.clear(v) for v in values(data)) and all(
            self.clear(h) for t in data for h in t.header
        )


def _shape(body: str, serial: int) -> str:
    def substitute(match: re.Match[str]) -> str:
        token = match[0]
        if token.isascii() and token.isdigit():
            return str(serial).zfill(len(token))[-len(token) :]
        return ("X" if token.isupper() else "x") + str(serial)

    return re.sub(r"""[^ ,;|'\t"\r\n\0\[\].:_/-]+""", substitute, body)


def _token(body: str, serial: int, style: int) -> str:
    if not body:
        return " " * (serial % 4 + 1)
    if style != 2:
        number = NUMBER.fullmatch(body)
        if number:
            sign, whole, fraction = number.groups()
            zeros = min(len(whole) - len(whole.lstrip("0")), len(whole) - 1)
            digits = str(serial).rjust(len(whole) - zeros, "7")[-(len(whole) - zeros) :]
            tail = "." + "3" * (len(fraction) - 1) if fraction else ""
            return sign + "0" * zeros + digits + tail
        if "@" in body and not body.startswith("@"):
            return f"person{serial}@example.invalid"
    if style == 1 or (style == 0 and any(c in body for c in ",;|'\t\"\r\n\0[]")):
        shaped = _shape(body, serial)
        if not formula(shaped) and shaped != body:
            return shaped
    return f"demo-{serial}"


def invent(data: Dataset, guard: Guard, attempt: int) -> Dataset | None:
    style = attempt % 3
    serial = 17 + 101 * attempt
    used = set(guard.private)
    names: dict[str, str] = {}
    mapping: dict[str, str] = {}
    bodies = dict.fromkeys(s.strip(SPACE) for s in values(data) if s)
    day = date(2032 + attempt, 1, 1)
    for key in sorted(s for s in bodies if is_date(s)):
        while day.isoformat() in used:
            day += timedelta(days=1)
        mapping[key] = day.isoformat()
        used.add(mapping[key])
        day += timedelta(days=1)

    groups: dict[tuple[str, str], list[str]] = {}
    for body in bodies:
        if body in mapping:
            continue
        group = ("plain", body)
        if style != 2 and body.isascii():
            if body.isdigit():
                group = ("number", body.lstrip("0") or "0")
            elif body.isalpha() and (body.isupper() or body.islower() or body.istitle()):
                group = ("case", body.lower())
        groups.setdefault(group, []).append(body)

    for (kind, base), members in groups.items():
        for _ in range(128):
            token = _token(base if len(members) > 1 else members[0], serial, style)
            serial += 1
            if kind == "number" and len(members) > 1:
                variants = [token.zfill(len(b)) for b in members]
            elif kind == "case" and len(members) > 1:
                variants = [
                    token.upper() if b.isupper() else token.title() if b.istitle() else token
                    for b in members
                ]
            else:
                variants = [token]
            if len(set(variants)) == len(members) and not any(
                normalize(v) in used for v in variants
            ):
                mapping.update(zip(members, variants, strict=True))
                used.update(map(normalize, variants))
                break
        else:
            return None

    def cell(value: str) -> str:
        if not value:
            return ""
        body = value.strip(SPACE)
        if not body:
            return value + mapping[body]
        return (
            value[: len(value) - len(value.lstrip(SPACE))]
            + mapping[body]
            + value[len(value.rstrip(SPACE)) :]
        )

    def heading(label: str) -> str:
        nonlocal serial
        if label in guard.approved or not label:
            return label
        if label not in names:
            while f"column_{serial}" in used or f"column_{serial}" in guard.approved:
                serial += 1
            names[label] = f"column_{serial}"
            serial += 1
        return names[label]

    result = tuple(
        replace(
            t,
            header=tuple(map(heading, t.header)),
            rows=tuple(tuple(map(cell, row)) for row in t.rows),
        )
        for t in data
    )
    return result if guard.safe(result) else None


@dataclass(frozen=True)
class Change:
    file: int
    row: int
    column: int
    old: str
    new: str


def _alternatives(value: str, fresh: str) -> Iterator[str]:
    if value != value.strip():
        yield value.strip()
        yield fresh
    if "\0" in value:
        yield value.replace("\0", "")
    if value.startswith("0") and value.isdigit():
        yield value.lstrip("0") or "0"
    if is_date(value):
        yield "1999-01-01"
        yield "2099-01-01"
    if value.isdigit():
        yield "731"
    yield fresh
    yield ""


def controls(data: Dataset, guard: Guard) -> Iterator[tuple[Dataset, Change]]:
    occupied = guard.private.union(normalize(v) for v in values(data))
    serial = 18
    while f"demo-{serial}" in occupied:
        serial += 1
    fresh = f"demo-{serial}"
    for file, table in enumerate(data):
        for col, h in enumerate(table.header):
            if h in table.header[:col] and fresh not in table.header:
                yield swap(data, file, table.edit(-1, col, fresh)), Change(file, -1, col, h, fresh)
        for special in (True, False):
            for row, record in enumerate(table.rows):
                for col, old in enumerate(record):
                    if (old != old.strip() or "\0" in old or old.startswith("0")) != special:
                        continue
                    for new in dict.fromkeys(_alternatives(old, fresh)):
                        if new != old and guard.clear(new):
                            yield (
                                swap(data, file, table.edit(row, col, new)),
                                Change(file, row, col, old, new),
                            )
