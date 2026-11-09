"""The worst of a net's currents, cross-section by cross-section and cut
by cut (`Worst`): the most of its limit that a state or an activity at a
condition, a set of resistances, an exit and a figure put through each,
the first of those as near kept (`record`); and, for each layer, its worst
and every wire or cut over its limit, a wire a straight run of
cross-sections, as the report gives them (`layers`)."""

from __future__ import annotations

import math
from collections import defaultdict
from collections.abc import Sequence
from dataclasses import dataclass, field

import numpy as np
import numpy.typing as npt

from ic.ledare.layout.geometry import Rect
from ic.ledare.signoff.electromigration import electromigration_report_pb2
from ic.ledare.signoff.electromigration.at import At
from ic.ledare.signoff.electromigration.mesh import Axis
from ic.ledare.signoff.electromigration.network import Network
from ic.ledare.signoff.electromigration.shapes import Index, Sets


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


# How much larger a current must be than another to be another's worst, as
# a fraction: more than the rounding of the solutions' arithmetic, so that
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
    or for each of its figures, repeated for each of its states."""
    assert section_value.shape[1] == cut_value.shape[1] == len(by), (
        "a column of values for each of `by`"
    )
    first = len(worst.by)
    worst.by.extend(by)
    for value, limits, key, kept, kept_limit, kept_by in (
        (
            section_value,
            section_limits,
            worst.section_key,
            worst.section_value,
            worst.section_limit,
            worst.section_by,
        ),
        (
            cut_value,
            cut_limits,
            worst.cut_key,
            worst.cut_value,
            worst.cut_limit,
            worst.cut_by,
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


def layers(
    network: Network, worst: Worst
) -> dict[str, electromigration_report_pb2.LayerCurrent]:
    """Each layer's worst cross-section or cut, and every wire or cut over
    its limit, a wire at its worst cross-section (`wires`)."""
    found: dict[str, electromigration_report_pb2.LayerCurrent] = {}
    by_layer: dict[str, list[int]] = defaultdict(list)
    for k, section in enumerate(network.sections):
        if worst.section_key[k] >= 0:
            by_layer[section.layer].append(k)
    for layer, ks in by_layer.items():
        k = _first_worst(ks, worst.section_key, worst.section_limit)
        measured = electromigration_report_pb2.LayerCurrent(layer=layer)
        measured.worst.CopyFrom(_section(network, worst, k))
        over = [
            k for k in ks if worst.section_limit[k] > 0 and worst.section_key[k] > 1
        ]
        worsts = [
            _first_worst(wire, worst.section_key, worst.section_limit)
            for wire in wires(network, over)
        ]
        measured.over.extend(
            _section(network, worst, k)
            for k in sorted(worsts, key=lambda k: (-worst.section_key[k], k))
        )
        found[layer] = measured
    cuts_by_layer: dict[str, list[int]] = defaultdict(list)
    for k, cut in enumerate(network.cuts):
        if worst.cut_key[k] >= 0:
            cuts_by_layer[cut.layer].append(k)
    for layer, ks in cuts_by_layer.items():
        k = _first_worst(ks, worst.cut_key, worst.cut_limit)
        measured = electromigration_report_pb2.LayerCurrent(layer=layer)
        measured.worst.CopyFrom(_cut(network, worst, k))
        measured.over.extend(
            _cut(network, worst, k)
            for k in sorted(
                (k for k in ks if worst.cut_limit[k] > 0 and worst.cut_key[k] > 1),
                key=lambda k: -worst.cut_key[k],
            )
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
        for r in (rects[k] for k in near)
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


def _section(
    network: Network, worst: Worst, k: int
) -> electromigration_report_pb2.WireCurrent:
    section = network.sections[k]
    at, resistances, exit, figure = worst.by[worst.section_by[k]]
    x, y = section.middle
    limit = worst.section_limit[k]
    instance, instance_net = network.holder(section)
    return electromigration_report_pb2.WireCurrent(
        value_ma=worst.section_value[k],
        limit_ma=limit,
        ratio=worst.section_value[k] / limit if limit else 0.0,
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


def _cut(
    network: Network, worst: Worst, k: int
) -> electromigration_report_pb2.WireCurrent:
    cut = network.cuts[k]
    at, resistances, exit, figure = worst.by[worst.cut_by[k]]
    limit = worst.cut_limit[k]
    return electromigration_report_pb2.WireCurrent(
        value_ma=worst.cut_value[k],
        limit_ma=limit,
        ratio=worst.cut_value[k] / limit if limit else 0.0,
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
