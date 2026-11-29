# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The PDK's electromigration limits as a check holds them: filled from
Ledare's estimates as a block takes them (`limits_of`), or as an answers
file gives them (`limited`), and a check's error that a use is uncovered
with each column that the block declines named (`uncovered`). A library of
its own, on shapes.py alone, apart from the check's benches
(simulation.py), so that a report's program, which reads its readings in
place of the pool (ledare/signoff/readings.py), carries none of them."""

from __future__ import annotations

import dataclasses
import re
from collections.abc import Collection, Mapping, Sequence
from dataclasses import dataclass

from ledare.pdk import check_estimates, estimate_part_pb2, pdk_pb2, planned_estimates
from ledare.pdk.pdk import Pdk
from ledare.signoff.electromigration.shapes import ElectromigrationError


@dataclass(frozen=True)
class Limits:
    """A PDK with its electromigration limits filled from Ledare's estimates
    (`limits_of`): `pdk`, whose descriptor has them, of which a `Tech` reads
    them; `filled`, its answers to what sign-off checks with each fill, which
    says whose each filled figure is; `deratings`, of each estimate of a
    column above the PDK's hottest that fills one, Ledare's derating of the
    hottest, whether or not a block's own figure replaced it; and
    `declined`, of each such estimate that the block declines, the
    temperatures of its columns above the hottest, which then cover no
    use (`uncovered`)."""

    pdk: Pdk
    filled: check_estimates.Filled[pdk_pb2.DescriptorSignoff]
    deratings: Mapping[str, float]
    declined: Mapping[str, tuple[float, ...]]


def derating(pdk: Pdk, estimate: estimate_part_pb2.EstimatePart) -> float:
    """The share of the PDK's hottest column that `estimate`'s column above
    it takes, its one figure (ledare/pdk/planned_estimates.py, `derating`).
    Raises ElectromigrationError where it gives no such column, or a figure
    that the hottest doesn't."""
    try:
        return planned_estimates.derating(pdk.descriptor, estimate)
    except planned_estimates.PlannedError as error:
        raise ElectromigrationError(str(error)) from None


def limits_of(
    pdk: Pdk,
    planned: Sequence[estimate_part_pb2.EstimatePart],
    checked: Sequence[estimate_part_pb2.EstimatePart] = (),
    declined: Collection[str] = (),
    overrides: Mapping[str, float] = {},
) -> Limits:
    """`pdk` with its electromigration limits filled from Ledare's estimates
    as a block takes them (ledare/pdk/planned_estimates.py, `take`):
    `planned`, those that the pool's planning reads, a column above the
    PDK's hottest, by which `conditions_of` finds a use's temperature
    covered, but each that the block declines (`declined`), as a declining
    block's use above the PDK's hottest fails as where no source covers it,
    and each that it gives its own figure for (`overrides`), its derating
    of the PDK's hottest column, at that figure; and `checked`, those of the
    check's figures alone, as a licon's, which the check holds whatever the
    block takes of them, as its test judges that. The checks' actions read
    the same from their answers file (`limited`); a sweep and tests fill
    them so. Raises ValueError (`estimates.taken`) for a decline or an
    override of none of `planned`, ElectromigrationError for a column that
    no derating gives, and FillError for an estimate that fills what it may
    not."""
    try:
        taken = planned_estimates.take(
            pdk.descriptor, planned, checked, declined, overrides
        )
    except planned_estimates.PlannedError as error:
        raise ElectromigrationError(str(error)) from None
    return limited(pdk, taken)


def limited(pdk: Pdk, taken: planned_estimates.Taken) -> Limits:
    """`pdk` with the electromigration limits of `taken`, as an answers
    file gives them (ledare/pdk/answers.py) or `limits_of` fills them:
    its descriptor's own but for them, which every other answer is read
    from."""
    descriptor = pdk_pb2.Pdk()
    descriptor.CopyFrom(pdk.descriptor)
    descriptor.signoff.electromigration.CopyFrom(taken.filled.answers.electromigration)
    return Limits(
        dataclasses.replace(pdk, descriptor=descriptor),
        taken.filled,
        taken.deratings,
        taken.declined,
    )


# A use's temperature that no column of the limits covers, as a Tech's
# error says it (`Tech.limit_column`).
_UNCOVERED = re.compile(r"no source covers \S+ at (-?[\d.]+) °C")


def uncovered(error: str, limits: Limits | None) -> str:
    """`error`, a check's, with each column above the PDK's hottest that
    the block declines named, where the error is that no limits cover the
    use's temperature (`Tech.limit_column`) and the declined column would
    have covered it, so that a test that fails on it says what to remove;
    `error` as it is otherwise."""
    found = _UNCOVERED.search(error)
    if limits is None or found is None:
        return error
    celsius = float(found.group(1))
    names = [
        name
        for name, temperatures in sorted(limits.declined.items())
        if any(celsius <= t for t in temperatures)
    ]
    if not names:
        return error
    return (
        f"{error}; the target declines {', '.join(names)}, Ledare's estimate of "
        "the limits above the PDK's hottest, which would cover it"
    )


def estimate_overrides(arguments: Sequence[str]) -> dict[str, float]:
    """A pool action's `--estimate-override` arguments, "<estimate>|<value>"
    (`planned_estimate_arguments` in ledare/listing.bzl), by estimate
    (ledare/pdk/planned_estimates.py, `overrides`)."""
    return planned_estimates.overrides(arguments)
