# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What a block takes of Ledare's estimates that the pool's planning reads,
a column of the electromigration limits above the PDK's hottest (`plans`
in ESTIMATES, ledare/listing.bzl), and the descriptor's answers filled
from them as it takes them (`take`): each that it declines left out, each
that it gives its own figure for derated by that figure, the share of the
PDK's hottest column that the column takes; then the check's figures
alone, which the check holds whatever the block takes, as its test
judges that (check_estimates.py, `filled`). The answers action of the
pool's programs and of the electromigration check's report writes what
this gives (answers.py), and a sweep, which fills in process, calls it
through ledare/signoff/electromigration/simulation.py's `limits_of`
(decisions/pdks_and_tools.md, "A check's figure that the PDK leaves out
is filled from Ledare's estimate ...")."""

from __future__ import annotations

from collections.abc import Collection, Mapping, Sequence
from dataclasses import dataclass

from ledare.pdk import check_estimates, estimate_part_pb2, estimates, pdk_pb2
from ledare.quantity import quantity
from ledare.quantity.quantity import Quantity


class PlannedError(ValueError):
    """An estimate of a column that no derating of the PDK's hottest
    column gives, or a PDK without one."""


@dataclass(frozen=True)
class Taken:
    """The descriptor's answers filled from the estimates as a block takes
    them, with each fill (`filled`); of each planned estimate that it
    doesn't decline, Ledare's derating of the PDK's hottest column, whether
    or not the block's own figure replaced it (`deratings`); and of each
    that it declines, the temperatures of its columns above the hottest,
    which then cover no use (`declined`)."""

    filled: check_estimates.Filled[pdk_pb2.DescriptorSignoff]
    deratings: Mapping[str, float]
    declined: Mapping[str, tuple[float, ...]]


def _celsius(column: pdk_pb2.CurrentLimits) -> float:
    """A column's temperature, in °C."""
    return quantity.value_in(column.temperature, "degC")


def hottest(descriptor: pdk_pb2.Pdk) -> pdk_pb2.CurrentLimits:
    """The PDK's own column of electromigration limits at its hottest
    temperature. Raises PlannedError where it gives none."""
    columns = descriptor.signoff.electromigration.limits.columns
    if not columns:
        raise PlannedError(
            f"{descriptor.name}'s descriptor gives no electromigration limits"
        )
    return max(columns, key=lambda column: _celsius(column))


def derated_columns(
    descriptor: pdk_pb2.Pdk, estimate: estimate_part_pb2.EstimatePart
) -> list[pdk_pb2.CurrentLimits]:
    """The columns of `estimate` above the PDK's hottest."""
    top = _celsius(hottest(descriptor))
    return [
        column
        for column in estimate.signoff.electromigration.limits.columns
        if _celsius(column) > top
    ]


def derating(
    descriptor: pdk_pb2.Pdk, estimate: estimate_part_pb2.EstimatePart
) -> float:
    """The share of the PDK's hottest column that `estimate`'s column above
    it takes, its one figure, the same of every figure that it gives (the
    estimates' test holds it), to nine places. Raises PlannedError where it
    gives no such column, or a figure that the hottest doesn't."""
    own_limits = {
        (limit.layer, limit.below): limit for limit in hottest(descriptor).limits
    }
    for column in derated_columns(descriptor, estimate):
        for limit in column.limits:
            own = own_limits.get((limit.layer, limit.below))
            if own is None or not own.HasField("unidirectional"):
                continue
            # Both in the hottest's unit, of the layer's kind.
            unit = own.unidirectional.unit
            steady = quantity.value_in(own.unidirectional, unit)
            if steady > 0:
                return round(quantity.value_in(limit.unidirectional, unit) / steady, 9)
    raise PlannedError(
        f"{estimate.name} gives no column of {descriptor.name}'s limits above its "
        "hottest to derate"
    )


def derated(
    descriptor: pdk_pb2.Pdk, estimate: estimate_part_pb2.EstimatePart, factor: float
) -> estimate_part_pb2.EstimatePart:
    """`estimate` with each figure of its column above the PDK's hottest
    `factor` times the hottest's: a block's own derating in place of
    Ledare's."""
    found = estimate_part_pb2.EstimatePart()
    found.CopyFrom(estimate)
    own_limits = {
        (limit.layer, limit.below): limit for limit in hottest(descriptor).limits
    }
    for column in derated_columns(descriptor, found):
        for limit in column.limits:
            own = own_limits.get((limit.layer, limit.below))
            if own is None:
                raise PlannedError(
                    f"{estimate.name} gives {limit.layer} at "
                    f"{_celsius(column):g} °C, which {descriptor.name}'s hottest "
                    "column doesn't limit, so that no derating of it gives the "
                    "block's own figure"
                )
            for figure in ("unidirectional", "bidirectional", "rms"):
                limit.ClearField(figure)
                if own.HasField(figure):
                    given = getattr(own, figure)
                    getattr(limit, figure).CopyFrom(
                        Quantity(
                            value=factor * quantity.value_in(given, given.unit),
                            unit=given.unit,
                        )
                    )
    return found


def overrides(arguments: Sequence[str]) -> dict[str, float]:
    """An action's `--estimate-override` arguments, "<estimate>|<value>"
    (`planned_estimate_arguments` in ledare/listing.bzl), by estimate."""
    found: dict[str, float] = {}
    for argument in arguments:
        estimate, separator, value = argument.partition("|")
        if not separator:
            raise ValueError(f"--estimate-override={argument} isn't <estimate>|<value>")
        found[estimate] = float(value)
    return found


def take(
    descriptor: pdk_pb2.Pdk,
    planned: Sequence[estimate_part_pb2.EstimatePart],
    checked: Sequence[estimate_part_pb2.EstimatePart] = (),
    declined: Collection[str] = (),
    overrides: Mapping[str, float] = {},
) -> Taken:
    """`descriptor`'s answers filled from Ledare's estimates
    (check_estimates.py): `planned`, those that the pool's planning reads,
    a column above the PDK's hottest, but each that the block declines
    (`declined`), and each that it gives its own figure for (`overrides`),
    its derating of the PDK's hottest column, at that figure; then
    `checked`, those of the check's figures alone, as a licon's. Raises
    ValueError (`estimates.taken`) for a decline or an override of none of
    `planned`, PlannedError for a column that it can't derate, and
    FillError for an estimate that fills what it may not."""
    estimates.taken(planned, declined, overrides)
    kept = [
        derated(descriptor, estimate, overrides[estimate.name])
        if estimate.name in overrides
        else estimate
        for estimate in planned
        if estimate.name not in declined
    ]
    return Taken(
        check_estimates.filled(descriptor.signoff, [*kept, *checked]),
        {
            estimate.name: derating(descriptor, estimate)
            for estimate in planned
            if estimate.name not in declined
        },
        {
            estimate.name: tuple(
                _celsius(column) for column in derated_columns(descriptor, estimate)
            )
            for estimate in planned
            if estimate.name in declined
        },
    )
