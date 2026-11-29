# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What reads the electromigration check's pool in process: its benches of
a block's DC states and activities at the conditions of its use, bound to
its results, which must be its plan's (`bound`), and what a check's readings
read of them at the conditions that the readings give (`reader`), or, given
no pool, as tests and scratch code run a check, simulated in process. The
readings action, a sweep and the hot carrier check's program use it
(signoff/pool_readings.py); the reports' command line (pool.py) doesn't,
so that their programs carry none of the benches."""

from __future__ import annotations

from collections.abc import Callable, Sequence
from typing import Any, TypeVar

from ledare.signoff.electromigration.simulation import catalog
from ledare.signoff.pool import Simulations
from ledare.spec.conditions import Condition
from ledare.spec.spec import Spec

# What a check reads of the pool: its own readings of the DC states and the
# activities.
T = TypeVar("T")


def bound(
    simulations: Simulations, spec: Spec[Any, Any], conditions: Sequence[Condition]
) -> Sequence[object]:
    """The pool's benches of `spec`'s DC states and activities at
    `conditions`, bound to its results, which must be its plan's."""
    found = catalog(spec, conditions)
    found.validate(simulations.planned, complete=True)
    return found.bind(("bench", 0), simulations.planned, simulations.results)


def reader(
    simulations: Simulations | None,
    readings: Callable[[Spec[Any, Any], Sequence[object]], T],
    simulated: Callable[[Spec[Any, Any], Sequence[Condition]], T],
) -> Callable[[Spec[Any, Any], Sequence[Condition]], T]:
    """What a check reads of the pool at the conditions that it gives:
    `readings` of the pool's benches, bound to its results
    (`bound`), or, given no pool (`simulations` None), as tests
    and scratch code run it, `simulated` in process
    (signoff/electromigration/simulation.py's `prepared` and `simulated`,
    or
    `voltages` and `simulated_voltages`)."""

    def read(spec: Spec[Any, Any], conditions: Sequence[Condition]) -> T:
        if simulations is None:
            return simulated(spec, conditions)
        return readings(spec, bound(simulations, spec, conditions))

    return read
