"""The worst of a net's currents, cross-section by cross-section and cut
by cut (`Worst`): the most of its limit that a state or an activity at a
condition, a set of resistances, an exit and a figure put through each,
the first of those as near kept (`record`); and a layer's cross-sections
by wire, a straight run of them (`wires`), as the poly checks read them
(poly.py). Each layer's worst and every wire or cut over its limit, as the
electromigration report gives them, are the crate's (measuring.rs's
`layers`).

What is judged and what is named are apart (decisions/verification.md,
"Of tied places, the first is named"). The figures that the report's
verdicts and its judges read are kept as they always were (`record`'s
keys), within `_ROUNDING` of the figure itself. Which
place, state, condition, set of resistances, exit and figure the report
names is chosen apart, once every figure is in, the first of those tied
with the most (`TIES`, `Names`): a solver's last bits name no other. A
named place gives its own figures; where they aren't the judged ones, the
report gives those too (`judged_*`)."""

from __future__ import annotations

import math
from collections import defaultdict
from collections.abc import Sequence
from dataclasses import dataclass, field

import numpy as np
import numpy.typing as npt

from ledare.layout.geometry import Rect
from ledare.layout.indexing import Index, Sets
from ledare.signoff.electromigration import _network
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.mesh import Axis
from ledare.signoff.electromigration.network import Network


@dataclass
class Named:
    """What a row's name gives: its figure against its limit (the key), its
    value, its limit and which of `Worst.by` put it there."""

    key: float
    value: float
    limit: float
    by: int


class Names:
    """For each row, a cross-section or a cut, the figures that may name
    it, so that its name is chosen once every figure is in (`named`): its
    first figure, which names a row that carries only its net's rounding;
    and those that were the most yet when they came, while they are tied
    with the most (`tied`), the first of which names any other row. Kept by
    the crate `em_network` (worst.rs), as the Python kept them."""

    def __init__(self, rows: int) -> None:
        if rows < 0:
            # NumPy's words of the Python's first array.
            raise ValueError("negative dimensions are not allowed")
        self.rows = rows
        self._names = _network.Names(rows)

    def add(
        self,
        rows: npt.NDArray[np.int64],
        current: npt.NDArray[np.float64],
        value: npt.NDArray[np.float64],
        limit: npt.NDArray[np.float64],
        first: int,
    ) -> None:
        """The figures of `rows`, a row of `current` (each against its
        limit, or the value, without one; -inf where it doesn't apply),
        `value` and `limit` each, a column for each of `Worst.by` from
        `first` on. Its contract, which the crate reads by, is held before
        anything is kept (`_contract`): `rows` an int64 vector of rows each
        given once and in range, an IndexError in NumPy's words past the
        last; the figures float64 matrices of a row for each; `first` 0 or
        more."""
        if not (
            isinstance(rows, np.ndarray) and rows.dtype == np.int64 and rows.ndim == 1
        ):
            raise ValueError(_contract("rows must be an int64 vector"))
        if (rows < 0).any() or len(np.unique(rows)) != len(rows):
            raise ValueError(_contract("rows must be given once each, 0 or more"))
        past = rows[rows >= self.rows]
        if len(past):
            raise IndexError(
                f"index {past[0]} is out of bounds for axis 0 with size {self.rows}"
            )
        if first < 0:
            raise ValueError(_contract("the first column must be 0 or more"))
        shapes = {_figures(m, "figures").shape for m in (current, value, limit)}
        if len(shapes) != 1 or next(iter(shapes))[0] != len(rows):
            raise ValueError(_contract("figures must be alike, a row for each row"))
        if first + next(iter(shapes))[1] - 1 > _LAST_COLUMN:
            raise ValueError(_contract("columns past what an int64 names"))
        self._names.add(
            np.ascontiguousarray(rows),
            np.ascontiguousarray(current),
            np.ascontiguousarray(value),
            np.ascontiguousarray(limit),
            first,
        )

    def named(self, row: int, zero: float, over: bool) -> Named | None:
        """The figure that names `row`, of its judged verdict, `over` its
        limit or not: its first where every figure of it is within `zero`
        of nought, the floor of its net's rounding (`ties.noise`); else the
        first of those tied with its most. None where no figure of it is
        finite, or where that figure's verdict isn't `over`'s, which only
        the judged figure then names."""
        found = self._names.named(row, zero, over)
        return None if found is None else Named(*found)

    def zero(self) -> float:
        """The floor of nought: the noise of the largest figure of the rows
        (`ties.noise`)."""
        return self._names.zero()


def _contract(words: str) -> str:
    """A refusal of what the crate's contract doesn't take, in `words`."""
    return (
        f"{words}: the worst's crate takes float64 figures, int64 rows given "
        "once each, and the kept figures' writable contiguous vectors, apart"
    )


def _figures(array: object, what: str) -> npt.NDArray[np.float64]:
    """`array`, a float64 matrix, which the crate reads copied whole, so
    that its strides and its flags change nothing; another kind refused,
    whose arithmetic NumPy did in its own type."""
    if not (
        isinstance(array, np.ndarray) and array.dtype == np.float64 and array.ndim == 2
    ):
        raise ValueError(_contract(f"{what} must be float64 matrices"))
    return array


def _kept(array: object, dtype: type[np.generic], rows: int) -> None:
    """Refuses `array` unless it is a writable, aligned, contiguous vector of
    `dtype` of `rows`, which the crate writes in place, as `Worst.of`
    makes them."""
    if not (
        isinstance(array, np.ndarray)
        and array.dtype == dtype
        and array.ndim == 1
        and len(array) == rows
        and array.flags.c_contiguous
        and array.flags.aligned
        and array.flags.writeable
    ):
        raise ValueError(
            _contract(
                f"the kept figures must be writable, aligned, contiguous "
                f"{dtype.__name__}s"
            )
        )


@dataclass
class Worst:
    """For each cross-section and cut of a net, the most of its limit (or
    of its value, without one) that a state or an activity at a
    condition, a set of resistances and an exit put through it, which
    figure of its current that is, its limit, and which put it there."""

    section_key: npt.NDArray[np.float64]
    section_value: npt.NDArray[np.float64]
    section_limit: npt.NDArray[np.float64]
    section_by: npt.NDArray[np.int64]
    cut_key: npt.NDArray[np.float64]
    cut_value: npt.NDArray[np.float64]
    cut_limit: npt.NDArray[np.float64]
    cut_by: npt.NDArray[np.int64]
    # Each (state or activity at a condition, set of resistances, exit,
    # figure) that `*_by` names.
    by: list[tuple[At, str, str, str]] = field(default_factory=list)
    # What may name each cross-section and cut (`Names`).
    section_names: Names = field(init=False)
    cut_names: Names = field(init=False)

    def __post_init__(self) -> None:
        self.section_names = Names(len(self.section_key))
        self.cut_names = Names(len(self.cut_key))

    @staticmethod
    def of(network: Network) -> Worst:
        sections, cuts = len(network.sections), len(network.cuts)
        return Worst(
            np.full(sections, -1.0),
            np.zeros(sections),
            np.zeros(sections),
            np.zeros(sections, dtype=np.int64),
            np.full(cuts, -1.0),
            np.zeros(cuts),
            np.zeros(cuts),
            np.zeros(cuts, dtype=np.int64),
        )


# How much larger a current must be than another to be another's worst,
# which the verdicts read, as a fraction: more than the rounding of the
# solutions' arithmetic, so that
# in a tree, where every set of resistances gives the same, the typical
# one is named, and where every corner gives the same, as through a
# resistor, which the MOSFET corners don't vary, or through a block
# without resistors, which the passive corners don't, the typical corner.
_ROUNDING = 1e-9


def record(
    worst: Worst,
    section_value: npt.NDArray[np.float64],
    cut_value: npt.NDArray[np.float64],
    section_limits: npt.NDArray[np.float64],
    cut_limits: npt.NDArray[np.float64],
    by: Sequence[tuple[At, str, str, str]],
) -> None:
    """Each cross-section's and cut's figures against their limits, a row
    each and a column for each of `by`, kept where one is the most yet:
    of the columns, the first within rounding of the most (`_ROUNDING`),
    and only where it is more than what was kept beyond rounding, so that
    an earlier state, condition, set of resistances, exit and figure is
    named where a later one is as near its limit. A limit of 0 is of a
    layer that no source limits, whose values are compared; NaN is of a
    figure that doesn't apply. The limits have a column for each of `by`,
    or for each of its figures, repeated for each of its states. Every
    figure is kept apart too, for the names (`Names`). The crate
    `em_network` keeps them in place (worst.rs's `record`), as the Python
    kept them, bit for bit."""
    assert section_value.shape[1] == cut_value.shape[1] == len(by), (
        "a column of values for each of `by`"
    )
    kinds: list[_Kind] = [
        (
            section_value,
            section_limits,
            worst.section_key,
            worst.section_value,
            worst.section_limit,
            worst.section_by,
            worst.section_names,
        ),
        (
            cut_value,
            cut_limits,
            worst.cut_key,
            worst.cut_value,
            worst.cut_limit,
            worst.cut_by,
            worst.cut_names,
        ),
    ]
    # The contract, held for both kinds whole before anything is kept or
    # `worst.by` extended: where the Python raised after it kept the
    # cross-sections, this raises first.
    first = len(worst.by)
    _contracted(kinds, first)
    worst.by.extend(by)
    for value, limits, key, kept, kept_limit, kept_by, names in kinds:
        if not len(value):
            continue
        _network.record(
            key,
            kept,
            kept_limit,
            kept_by,
            names._names,
            np.ascontiguousarray(value),
            np.ascontiguousarray(limits),
            first,
        )


# The largest column that an int64 holds, which names one (`Worst.by`).
_LAST_COLUMN = np.iinfo(np.int64).max


# One kind of row that `record` keeps: its figures and limits, its kept
# key, value, limit and by, and its names.
_Kind = tuple[
    npt.NDArray[np.float64],
    npt.NDArray[np.float64],
    npt.NDArray[np.float64],
    npt.NDArray[np.float64],
    npt.NDArray[np.float64],
    npt.NDArray[np.int64],
    Names,
]


def _contracted(kinds: Sequence[_Kind], first: int) -> None:
    """Refuses what `record` can't keep of `kinds`, the cross-sections and
    the cuts, as the Python kept them, before anything is kept of either:
    as the Python, limits of no column (a ZeroDivisionError), figures of
    none on a row (NumPy's ValueError) and names of fewer rows than the
    figures (NumPy's IndexError); by the crate's contract (`_contract`),
    other kinds and shapes, kept figures that aren't writable, aligned,
    contiguous vectors of a row each, columns past what an int64 names
    from `first`, and any kept vector sharing memory with another, of
    either kind, or with any of the figures."""
    held: list[npt.NDArray[np.generic]] = []
    figures: list[npt.NDArray[np.float64]] = []
    for value, limits, key, kept, kept_limit, kept_by, names in kinds:
        if not len(value):
            continue
        value, limits = _figures(value, "figures"), _figures(limits, "limits")
        rows, columns = value.shape
        if not limits.shape[1]:
            raise ZeroDivisionError("integer division or modulo by zero")
        if columns % limits.shape[1] or limits.shape[0] not in (1, rows):
            raise ValueError(
                _contract("the limits' columns must repeat across the figures'")
            )
        if not columns:
            raise ValueError(
                "zero-size array to reduction operation maximum which has no identity"
            )
        if first + columns - 1 > _LAST_COLUMN:
            raise ValueError(_contract("columns past what an int64 names"))
        vectors = (key, kept, kept_limit, kept_by)
        for array, dtype in zip(
            vectors, (np.float64, np.float64, np.float64, np.int64)
        ):
            _kept(array, dtype, rows)
        if names.rows < rows:
            raise IndexError(
                f"index {names.rows} is out of bounds for axis 0 with size {names.rows}"
            )
        held.extend(vectors)
        figures.extend((value, limits))
    for i, array in enumerate(held):
        for other in (*held[i + 1 :], *figures):
            if np.shares_memory(array, other):
                raise ValueError(_contract("the kept figures must share no memory"))


def wires(network: Network, ks: Sequence[int]) -> list[list[int]]:
    """The cross-sections `ks` of a layer of `network` by wire: a straight
    run of metal, the cross-sections on one axis whose spans overlap with
    unbroken metal between them over their overlap, so that a rail is one
    wire however its shapes were drawn and wherever stubs join it, and an
    L's arms are two."""
    sets = Sets()
    for _ in ks:
        sets.new()
    sections = [network.sections[k] for k in ks]
    if sections:
        rects = network.shapes.get(sections[0].layer, [])
        index = Index()
        for k, rect in enumerate(rects):
            index.add(k, rect)
        for axis in ("x", "y"):
            # The last cross-section of each run yet, by its place in `ks`.
            runs: list[int] = []
            for i in sorted(
                (i for i, s in enumerate(sections) if s.axis == axis),
                key=lambda i: (sections[i].at, sections[i].low),
            ):
                s = sections[i]
                joined = []
                for j in runs:
                    last = sections[j]
                    low, high = max(s.low, last.low), min(s.high, last.high)
                    if high > low and _covered(
                        rects, index, axis, last.at, s.at, low, high
                    ):
                        sets.union(i, j)
                        joined.append(j)
                runs = [j for j in runs if j not in joined] + [i]
    found: dict[int, list[int]] = defaultdict(list)
    for i, k in enumerate(ks):
        found[sets.find(i)].append(k)
    return list(found.values())


def _covered(
    rects: Sequence[Rect],
    index: Index,
    axis: Axis,
    first: float,
    last: float,
    low: float,
    high: float,
) -> bool:
    """Whether `rects` cover the rectangle from line `first` to line `last`
    of `axis`, from `low` to `high` along them."""
    x0, x1, y0, y1 = (
        (first, last, low, high) if axis == "x" else (low, high, first, last)
    )
    near = index.near(
        Rect(math.floor(x0), math.floor(y0), math.ceil(x1) + 1, math.ceil(y1) + 1)
    )
    clipped = [
        (max(r.x0, x0), max(r.y0, y0), min(r.x1, x1), min(r.y1, y1))
        for r in (rects[k] for k in sorted(near))
        if r.x0 < x1 and x0 < r.x1 and r.y0 < y1 and y0 < r.y1
    ]
    xs = sorted({x0, x1, *(c[0] for c in clipped), *(c[2] for c in clipped)})
    ys = sorted({y0, y1, *(c[1] for c in clipped), *(c[3] for c in clipped)})
    for xa, xb in zip(xs, xs[1:]):
        for ya, yb in zip(ys, ys[1:]):
            x, y = (xa + xb) / 2, (ya + yb) / 2
            if not any(c[0] <= x <= c[2] and c[1] <= y <= c[3] for c in clipped):
                return False
    return True
