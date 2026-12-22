"""Deterministic, order-preserving delta debugging over record and field indices."""

from collections.abc import Callable
from itertools import pairwise

from .table import Dataset, Table, swap


def collision(table: Table) -> tuple[int, ...]:
    """Propose one pair that normalizes to the same key. The test still decides."""
    for column in range(len(table.header)):
        seen: dict[str, int] = {}
        for i, row in enumerate(table.rows):
            value = row[column]
            key = value.strip().casefold()
            if key:
                other = seen.setdefault(key, i)
                if table.rows[other][column] != value:
                    return other, i
    return ()


def ddmin(
    size: int, interesting: Callable[[tuple[int, ...]], bool], minimum: int = 0
) -> tuple[int, ...]:
    """Try empty, balanced chunk deletions and isolated subsets. Finish at singletons."""
    live = tuple(range(size))
    if not minimum and size and interesting(()):
        return ()
    granularity = 2
    while len(live) >= 2 and len(live) > minimum:
        n = len(live)
        cuts = [i * n // granularity for i in range(granularity + 1)]
        chunks = list(pairwise(cuts))
        for start, stop in chunks:
            kept = live[:start] + live[stop:]
            if len(kept) >= minimum and interesting(kept):
                live = kept
                granularity = max(2, granularity - 1)
                break
        else:
            if granularity > 2:
                for start, stop in chunks:
                    subset = live[start:stop]
                    if len(subset) >= minimum and interesting(subset):
                        live = subset
                        granularity = 2
                        break
                else:
                    if granularity == n:
                        return live
                    granularity = min(n, 2 * granularity)
                continue
            if granularity == n:
                break
            granularity = min(n, 2 * granularity)
    return live


def minimize(tables: Dataset, interesting: Callable[[Dataset], bool]) -> Dataset:
    """Repeat rows, then columns, since a later removal can unlock an earlier one."""
    for i, table in enumerate(tables):
        if len(table.rows) > 16 and (indices := collision(table)):
            proposed = swap(tables, i, table.select(indices, False))
            if interesting(proposed):
                tables = proposed
    while True:
        before = tables
        for columns in (False, True):
            for i, table in enumerate(tables):

                def candidate(
                    indices: tuple[int, ...],
                    pos: int = i,
                    axis: bool = columns,
                    data: Dataset = tables,
                ) -> Dataset:
                    return swap(data, pos, data[pos].select(indices, axis))

                count = len(table.header if columns else table.rows)
                indices = ddmin(count, lambda kept: interesting(candidate(kept)), int(columns))
                if len(indices) < count:
                    tables = candidate(indices)
        if before == tables:
            return tables
