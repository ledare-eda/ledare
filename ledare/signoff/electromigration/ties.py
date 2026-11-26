"""Ties of a check's figures, which choose what its report names and in
what order it lists them, never a verdict (decisions/verification.md, "Of
tied places, the first is named"): `TIES`, `tied` and `ordered`, apart
from the checks' measuring, so that their judges, which order what they
re-hold, read them without it."""

from __future__ import annotations

import heapq
import math
from collections.abc import Sequence
from typing import Protocol

# Two figures nearer than this are tied, as a fraction of the larger. It
# is far above the rounding of the solve, which moves a figure by up to
# 5e-8 of its net's largest (proposals/layout_in_rust.md, step 16g), so
# that another solver, or another order of its arithmetic, names the same;
# and far below anything physical. Ties choose names alone: no verdict
# reads them.
TIES = 1e-6

# A figure within this of nought, as a fraction of its net's largest figure
# of its kind (a cross-section's current per um, a cut's current, a run's
# drop), is its net's rounding: the tolerance to which a port of the solve
# holds every figure (decisions/verification.md, "A port matches the
# reports within 1e-7 of each net's largest figure"), above which another
# solver moves none. Two figures within it tie, as nought does, whatever
# their ratio; one above it never ties with one within it, but by `TIES`.
NOISE = 1e-7


def noise(largest: float) -> float:
    """The floor of a net's rounding (`NOISE`), of `largest`, its largest
    figure of a kind."""
    return NOISE * largest


def tied(a: float, b: float, zero: float) -> bool:
    """Whether figures `a` and `b` are tied: within `TIES` of the larger,
    or both within `zero` of nought, the floor of their net's rounding
    (`noise`). A figure that isn't finite ties only with itself."""
    if not (math.isfinite(a) and math.isfinite(b)):
        return a == b
    return abs(a - b) <= TIES * max(abs(a), abs(b)) or (
        abs(a) <= zero and abs(b) <= zero
    )


class Indexed(Protocol):
    """Figures by position: a sequence's or an array's."""

    def __getitem__(self, k: int, /) -> float: ...


def ordered(ks: Sequence[int], value: Indexed, zero: float) -> list[int]:
    """`ks`, positions, from the largest `value` down, each next the first
    by position of those tied with the largest left (`tied`). Where a value
    is NaN, which orders against none, as base's sort ordered them:
    `sorted` by the value, from the largest down, which keeps the order of
    `ks` where it can't compare."""
    if any(math.isnan(value[k]) for k in ks):
        return sorted(ks, key=lambda k: -value[k])
    left = sorted(ks)
    found: list[int] = []
    # The positions by value, the largest first, among which the tied with
    # the largest left are a prefix; a heap gives the first by position.
    order = sorted(left, key=lambda k: (-value[k], k))
    taken: set[int] = set()
    eligible: list[int] = []
    added = top = 0
    while len(found) < len(order):
        while order[top] in taken:
            top += 1
        most = value[order[top]]
        while added < len(order) and tied(value[order[added]], most, zero):
            heapq.heappush(eligible, order[added])
            added += 1
        k = heapq.heappop(eligible)
        taken.add(k)
        found.append(k)
    return found
