"""The worst of a net's currents, cross-section by cross-section and cut
by cut (`Worst`): the most of its limit that a state or an activity at a
condition, a set of resistances, an exit and a figure put through each,
the first of those as near kept (`record`); and, for each layer, its worst
and every wire or cut over its limit, a wire a straight run of
cross-sections, as the report gives them (`layers`).

What is judged and what is named are apart (decisions/verification.md,
"Of tied places, the first is named"). The figures that the report's
verdicts and its judges read are kept as they always were (`record`'s
keys, `_first_worst`), within `_ROUNDING` of the figure itself. Which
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
from ledare.signoff.electromigration import electromigration_report_pb2, ties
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
    with the most (`tied`), the first of which names any other row. Kept in
    arrays of a row each, so that a record of many rows is read at once."""

    def __init__(self, rows: int) -> None:
        self.first_key = np.full(rows, np.nan)
        self.first_value = np.zeros(rows)
        self.first_limit = np.zeros(rows)
        self.first_by = np.full(rows, -1, dtype=np.int64)
        self.most = np.full(rows, -np.inf)
        self.largest = np.zeros(rows)
        self.capacity = 2
        self.key = np.zeros((rows, self.capacity))
        self.value = np.zeros((rows, self.capacity))
        self.limit = np.zeros((rows, self.capacity))
        self.by = np.zeros((rows, self.capacity), dtype=np.int64)
        self.start = np.zeros(rows, dtype=np.int64)
        self.count = np.zeros(rows, dtype=np.int64)

    def _grow(self) -> None:
        self.capacity *= 2
        for name in ("key", "value", "limit", "by"):
            old = getattr(self, name)
            grown = np.zeros((old.shape[0], self.capacity), dtype=old.dtype)
            grown[:, : old.shape[1]] = old
            setattr(self, name, grown)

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
        `first` on."""
        finite = np.isfinite(current)
        none = self.first_by[rows] < 0
        have = finite.any(axis=1)
        new = none & have
        if new.any():
            column = np.argmax(finite[new], axis=1)
            at = rows[new]
            picked = np.arange(len(at))
            self.first_key[at] = current[new][picked, column]
            self.first_value[at] = value[new][picked, column]
            self.first_limit[at] = limit[new][picked, column]
            self.first_by[at] = first + column
        sizes = np.where(finite, np.abs(value), 0.0)
        if sizes.size:
            self.largest[rows] = np.maximum(self.largest[rows], sizes.max(axis=1))
        # Each column's figures that are the most yet of their rows.
        prior = np.concatenate(
            [self.most[rows][:, None], np.where(finite, current, -np.inf)], axis=1
        )
        running = np.maximum.accumulate(prior, axis=1)
        breaks = finite & (current > running[:, :-1])
        for column in np.flatnonzero(breaks.any(axis=0)):
            hit = np.flatnonzero(breaks[:, column])
            at = rows[hit]
            while (self.count[at] >= self.capacity).any():
                self._grow()
            slot = self.count[at]
            self.key[at, slot] = current[hit, column]
            self.value[at, slot] = value[hit, column]
            self.limit[at, slot] = limit[hit, column]
            self.by[at, slot] = first + column
            self.count[at] += 1
            self.most[at] = current[hit, column]
            # Those no longer tied with the most, from the first on.
            while True:
                front = self.key[at, self.start[at]]
                most = self.most[at]
                gone = (self.start[at] < self.count[at] - 1) & (
                    most - front > ties.TIES * np.maximum(np.abs(front), np.abs(most))
                )
                if not gone.any():
                    break
                self.start[at[gone]] += 1

    def named(self, row: int, zero: float, over: bool) -> Named | None:
        """The figure that names `row`, of its judged verdict, `over` its
        limit or not: its first where every figure of it is within `zero`
        of nought, the floor of its net's rounding (`ties.noise`); else the
        first of those tied with its most. None where no figure of it is
        finite, or where that figure's verdict isn't `over`'s, which only
        the judged figure then names."""
        if self.first_by[row] < 0:
            return None
        if self.largest[row] <= zero:
            found = Named(
                float(self.first_key[row]),
                float(self.first_value[row]),
                float(self.first_limit[row]),
                int(self.first_by[row]),
            )
            return found if _over(found.key, found.limit) == over else None
        # The tied, from the first: the first of the judged verdict.
        for at in range(int(self.start[row]), int(self.count[row])):
            found = Named(
                float(self.key[row, at]),
                float(self.value[row, at]),
                float(self.limit[row, at]),
                int(self.by[row, at]),
            )
            if _over(found.key, found.limit) == over:
                return found
        return None

    def zero(self) -> float:
        """The floor of nought: the noise of the largest figure of the rows
        (`ties.noise`)."""
        return ties.noise(float(self.largest.max())) if len(self.largest) else 0.0


def _over(key: float, limit: float) -> bool:
    """Whether a figure against its limit, `key`, is over it: a limit of 0
    is of a layer that no source limits, never over."""
    return bool(limit > 0 and key > 1)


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
# which the verdicts read, as a fraction: more than the rounding of the solutions' arithmetic, so that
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
    figure is kept apart too, for the names (`Names`)."""
    assert section_value.shape[1] == cut_value.shape[1] == len(by), (
        "a column of values for each of `by`"
    )
    first = len(worst.by)
    worst.by.extend(by)
    for value, limits, key, kept, kept_limit, kept_by, names in (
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
    ):
        if not len(value):
            continue
        limit = np.broadcast_to(
            np.tile(limits, (1, value.shape[1] // limits.shape[1])), value.shape
        )
        with np.errstate(invalid="ignore", divide="ignore"):
            current = np.where(
                limit > 0,
                value / np.where(limit > 0, limit, 1),
                np.where(limit == 0, value, -np.inf),
            )
        most = current.max(axis=1)
        column = np.argmax(current * (1 + _ROUNDING) >= most[:, None], axis=1)
        rows = np.arange(len(value))
        chosen, measured = current[rows, column], value[rows, column]
        better = (chosen > key * (1 + _ROUNDING)) & (measured > 0)
        key[better] = chosen[better]
        kept[better] = measured[better]
        kept_limit[better] = limit[rows, column][better]
        kept_by[better] = first + column[better]
        names.add(np.arange(len(value)), current, value, np.asarray(limit), first)


def layers(
    network: Network, worst: Worst
) -> dict[str, electromigration_report_pb2.LayerCurrent]:
    """Each layer's worst cross-section or cut, and every wire or cut over
    its limit, a wire at its worst cross-section (`wires`): judged as
    `_first_worst` judges them, and each named as the first of the places of
    its verdict tied with the most (`_first_named`), the wires listed from
    the worst down, each next the first of those tied with the worst left
    (`ordered`)."""
    section_zero = worst.section_names.zero()
    cut_zero = worst.cut_names.zero()
    found: dict[str, electromigration_report_pb2.LayerCurrent] = {}
    by_layer: dict[str, list[int]] = defaultdict(list)
    for k, section in enumerate(network.sections):
        if worst.section_key[k] >= 0:
            by_layer[section.layer].append(k)
    for layer, ks in by_layer.items():
        k = _first_worst(ks, worst.section_key, worst.section_limit)
        measured = electromigration_report_pb2.LayerCurrent(layer=layer)
        named = _first_named(
            ks,
            k,
            worst.section_key,
            worst.section_value,
            worst.section_limit,
            section_zero,
        )
        measured.worst.CopyFrom(_section(network, worst, named, k, section_zero))
        over = [
            k for k in ks if worst.section_limit[k] > 0 and worst.section_key[k] > 1
        ]
        worsts = {}
        for wire in wires(network, over):
            judged = _first_worst(wire, worst.section_key, worst.section_limit)
            named = _first_named(
                wire,
                judged,
                worst.section_key,
                worst.section_value,
                worst.section_limit,
                section_zero,
            )
            worsts[named] = judged
        listed = ties.ordered(list(worsts), _keyed(worsts, worst.section_key), 0.0)
        measured.over.extend(
            _section(network, worst, k, worsts[k], section_zero) for k in listed
        )
        found[layer] = measured
    cuts_by_layer: dict[str, list[int]] = defaultdict(list)
    for k, cut in enumerate(network.cuts):
        if worst.cut_key[k] >= 0:
            cuts_by_layer[cut.layer].append(k)
    for layer, ks in cuts_by_layer.items():
        k = _first_worst(ks, worst.cut_key, worst.cut_limit)
        measured = electromigration_report_pb2.LayerCurrent(layer=layer)
        named = _first_named(
            ks, k, worst.cut_key, worst.cut_value, worst.cut_limit, cut_zero
        )
        measured.worst.CopyFrom(_cut(network, worst, named, k, cut_zero))
        over = [k for k in ks if worst.cut_limit[k] > 0 and worst.cut_key[k] > 1]
        measured.over.extend(
            _cut(network, worst, k, k, cut_zero)
            for k in ties.ordered(over, worst.cut_key, 0.0)
        )
        found[layer] = measured
    return found


def _first_worst(
    ks: Sequence[int],
    key: npt.NDArray[np.float64],
    limit: npt.NDArray[np.float64],
) -> int:
    """The first location within rounding of the largest figure, keeping
    an over-limit location when the largest exceeds its limit."""
    largest = max(ks, key=lambda k: key[k])
    exceeds = limit[largest] > 0 and key[largest] > 1
    return min(
        k
        for k in ks
        if key[k] * (1 + _ROUNDING) >= key[largest]
        and (not exceeds or (limit[k] > 0 and key[k] > 1))
    )


def _first_named(
    ks: Sequence[int],
    judged: int,
    key: npt.NDArray[np.float64],
    value: npt.NDArray[np.float64],
    limit: npt.NDArray[np.float64],
    zero: float,
) -> int:
    """The place that names what `_first_worst` judged at `judged`: the
    first of `ks` of its verdict, over its limit or not, tied with it
    (`tied`), by its figure against its limit, or both within `zero` of
    nought by their values."""
    over = limit[judged] > 0 and key[judged] > 1
    return min(
        k
        for k in ks
        if (limit[k] > 0 and key[k] > 1) == over
        and (
            ties.tied(float(key[k]), float(key[judged]), 0.0)
            or (abs(value[k]) <= zero and abs(value[judged]) <= zero)
        )
    )


def _keyed(
    places: dict[int, int], key: npt.NDArray[np.float64]
) -> npt.NDArray[np.float64]:
    """The judged figure of each named place of `places`, by the named
    place's position, for `ordered`."""
    found = np.full(len(key), -np.inf)
    for named, judged in places.items():
        found[named] = key[judged]
    return found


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


def _naming(
    names: Names, worst: Worst, k: int, zero: float, value: float, limit: float, by: int
) -> tuple[float, float, int]:
    """The figures that name place `k`, its value, its limit and which of
    `worst.by` put it there, of its judged verdict (`Names.named`); the
    judged where none does."""
    section = names is worst.section_names
    judged = worst.section_key if section else worst.cut_key
    over = _over(judged[k], (worst.section_limit if section else worst.cut_limit)[k])
    named = names.named(k, zero, over)
    # A figure that isn't finite names itself, as it was judged.
    if named is None or not math.isfinite(named.key) or not math.isfinite(judged[k]):
        return value, limit, by
    return named.value, named.limit, named.by


def _judged(
    wire: electromigration_report_pb2.WireCurrent, value: float, limit: float
) -> None:
    """Gives `wire` the judged figures, `value` against `limit`, where its
    own aren't them, which its verdicts read (`judged_of`)."""
    ratio = value / limit if limit else 0.0
    if (wire.value_ma, wire.limit_ma, wire.ratio) != (value, limit, ratio):
        wire.judged_value_ma = value
        wire.judged_limit_ma = limit
        wire.judged_ratio = ratio


def _section(
    network: Network, worst: Worst, k: int, judged: int, zero: float
) -> electromigration_report_pb2.WireCurrent:
    """Cross-section `k` named, by its own figures, with what was judged at
    cross-section `judged`."""
    section = network.sections[k]
    value, limit, by = _naming(
        worst.section_names,
        worst,
        k,
        zero,
        float(worst.section_value[k]),
        float(worst.section_limit[k]),
        int(worst.section_by[k]),
    )
    at, resistances, exit, figure = worst.by[by]
    x, y = section.middle
    instance, instance_net = network.holder(section)
    wire = electromigration_report_pb2.WireCurrent(
        value_ma=value,
        limit_ma=limit,
        ratio=value / limit if limit else 0.0,
        figure=figure,
        width_um=section.length_nm / 1000,
        x_um=x / 1000,
        y_um=y / 1000,
        state=at.state,
        condition=at.condition,
        resistances=resistances,
        exit=exit,
        shapes=[str(r) for r in network.crossed(section)],
        instance=instance,
        instance_net=instance_net,
    )
    _judged(
        wire, float(worst.section_value[judged]), float(worst.section_limit[judged])
    )
    return wire


def _cut(
    network: Network, worst: Worst, k: int, judged: int, zero: float
) -> electromigration_report_pb2.WireCurrent:
    """Cut `k` named, by its own figures, with what was judged at cut
    `judged`."""
    cut = network.cuts[k]
    value, limit, by = _naming(
        worst.cut_names,
        worst,
        k,
        zero,
        float(worst.cut_value[k]),
        float(worst.cut_limit[k]),
        int(worst.cut_by[k]),
    )
    at, resistances, exit, figure = worst.by[by]
    wire = electromigration_report_pb2.WireCurrent(
        value_ma=value,
        limit_ma=limit,
        ratio=value / limit if limit else 0.0,
        figure=figure,
        cuts=cut.cuts,
        below=cut.below,
        x_um=cut.x_nm / 1000,
        y_um=cut.y_nm / 1000,
        state=at.state,
        condition=at.condition,
        resistances=resistances,
        exit=exit,
        instance=cut.held[0],
        instance_net=cut.held[1],
    )
    _judged(wire, float(worst.cut_value[judged]), float(worst.cut_limit[judged]))
    return wire


def judged_of(
    wire: electromigration_report_pb2.WireCurrent,
) -> tuple[float, float, float]:
    """The figures that a wire's verdicts read: its value, its limit and its
    ratio, as the check judged them, which are its own unless the report
    gives them apart (`judged_*`)."""
    if wire.HasField("judged_value_ma"):
        return wire.judged_value_ma, wire.judged_limit_ma, wire.judged_ratio
    return wire.value_ma, wire.limit_ma, wire.ratio
