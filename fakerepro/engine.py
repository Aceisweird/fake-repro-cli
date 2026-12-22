from __future__ import annotations

import hashlib
from collections.abc import Callable
from dataclasses import dataclass

from .bundle import assemble, fingerprint
from .errors import Blocked, invalid
from .privacy import Change, Guard, controls, invent
from .recipe import Recipe, filenames
from .reduce import minimize
from .runner import Limits, Runner, Verdict
from .table import Dataset, Table, shape


@dataclass(frozen=True)
class Result:
    files: dict[str, bytes]
    before: tuple[int, int]
    after: tuple[int, int]
    change: Change
    calls: int
    headers: list[str]

    @property
    def review_id(self) -> str:
        return fingerprint(self.files)


def encoded(tables: Dataset) -> tuple[bytes, ...]:
    return tuple(t.encode() for t in tables)


def find_pair(data: Dataset, guard: Guard, runner: Runner) -> tuple[Dataset, Dataset, Change]:
    found_failure = False
    seen: set[Dataset] = set()
    for attempt in range(9):
        fake = invent(data, guard, attempt)
        if fake is None or fake in seen:
            continue
        seen.add(fake)
        if runner.try_inputs(encoded(fake)) != Verdict.FAIL:
            continue
        found_failure = True
        for control, change in controls(fake, guard):
            if runner.try_inputs(encoded(control), Verdict.PASS) == Verdict.PASS:
                return fake, control, change
    if not found_failure:
        raise Blocked(
            "replacement",
            "Invented values did not reproduce the failure.",
            "Check for a dependency on private data or a required field format. No source values are kept.",
        )
    raise Blocked(
        "control",
        "No one-field change produced a valid PASS.",
        "Check the predicate. It must distinguish a valid working case from INVALID.",
    )


DEFAULT_LIMITS = Limits()


def reproduce(
    inputs: tuple[bytes, ...],
    recipe: Recipe,
    limits: Limits = DEFAULT_LIMITS,
    progress: Callable[[str, int], None] = lambda _s, _n: None,
) -> Result:
    if len(inputs) != recipe.count:
        raise invalid(
            "inputs",
            f"This recipe requires {recipe.count} CSV file(s).",
            "Match the order of the numbered slots in the recipe.",
        )
    stage = "Check the failure"
    runner = Runner(recipe, limits, lambda calls: progress(stage, calls))
    tables = tuple(Table.parse(raw, recipe.delimiter) for raw in inputs)
    guard = Guard.from_source(tables, recipe)
    verdict = runner.try_inputs(inputs)
    if verdict != Verdict.FAIL:
        hint = {
            Verdict.ERROR: "Run the script locally. It must exit 0 and print exactly one verdict.",
            Verdict.INVALID: "Check the input shape and the test's preconditions.",
            Verdict.PASS: "Use a failing example or check the installed dependency versions.",
            Verdict.OTHER: "Match the failure ID exactly and remove extra output.",
        }
        raise Blocked(
            verdict.value, "The input did not confirm the requested failure.", hint[verdict]
        )
    canonical = encoded(tables)
    if canonical != inputs and runner.try_inputs(canonical) != Verdict.FAIL:
        raise Blocked(
            "roundtrip",
            "Rewriting the CSV changed the symptom.",
            "This may be a byte-level bug. Use the original locally.",
        )

    stage = "Reduce rows and columns"
    cache: dict[tuple[bytes, ...], bool] = {}

    def retains(candidate: Dataset) -> bool:
        payloads = encoded(candidate)
        key = tuple(hashlib.sha256(raw).digest() for raw in payloads)
        if key not in cache:
            cache[key] = runner.try_inputs(payloads) == Verdict.FAIL
        return cache[key]

    reduced = minimize(tables, retains)
    stage = "Invent values and find a control"
    fake, control, change = find_pair(reduced, guard, runner)
    stage = "Replay in clean folders"
    files = assemble(recipe, fake, control, change)
    guard.check_output(files)
    for label, want in (("failing", Verdict.FAIL), ("control", Verdict.PASS)):
        if runner.stable(files, filenames(label, len(tables)), want) != want:
            raise Blocked(
                "replay",
                "The exact bundle failed clean replay.",
                "Remove dependencies on filenames, other files, or external state.",
            )
    retained = sorted({h for t in fake for h in t.header if h in guard.approved})
    return Result(files, shape(tables), shape(fake), change, runner.calls, retained)
