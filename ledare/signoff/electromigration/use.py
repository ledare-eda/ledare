# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The conditions of a block's use that the electromigration check's pool
simulates at, as the readings of the checks that read the pool record
them, of the block's spec: what the spec declares that the check reads
(`declared`); the use's conditions apart from the PDK's limits, or why it
states no lifetime (`use_of`); and those conditions held to the limits
that cover the use's junction temperature (`conditions_of`). The pool's
planner and the readings' programs, which a sweep runs too
(ledare/signoff/local_pool.py's `written`), find them alike in Rust
(ledare/signoff/measure/hooks.rs's `use_of` and `conditions_of`); the
readings that the checks' fixtures and tests build in process find them
here (ledare/signoff/pool_readings.py's `base`), and the tests the
conditions that they simulate at."""

from __future__ import annotations

from typing import Any

from ledare import requirements as requirements_lib
from ledare.layout.tech import Tech
from ledare.quantity import quantity
from ledare.signoff.readings import condition_part, declared_names, held_conditions
from ledare.signoff.readings_pb2 import PoolReadings
from ledare.spec.conditions import (
    Condition,
    corners,
    passive_corners,
    temperatures,
    use_supplies,
)
from ledare.spec.spec import Spec, activities, dc_states


def declared(spec_class: type[Spec[Any, Any]] | None) -> list[str]:
    """What a block's spec class declares that the check reads, for
    people: its DC states and its activities, by their methods' names."""
    if spec_class is None:
        return []
    return declared_names(
        [state.name for state in dc_states(spec_class)],
        [found.name for found in activities(spec_class)],
    )


def use_of(spec: Spec[Any, Any], target: str, pdk: str) -> PoolReadings.Use | None:
    """The conditions of `spec`'s use, `target`'s on `pdk`, apart from the
    PDK's limits, as the readings record them: every combination of a
    MOSFET corner (`corners()`) and a corner of the resistors and capacitors
    (`passive_corners()`), the typical ones first, at each supply that the
    use states, never capped (`use_supplies`), as the voltage check holds
    them to the PDK's figures, at the junction temperature that it states;
    or why the use states no lifetime (`requirements.lifetime`), which
    `held_conditions` raises after it finds the PDK's limits. None where
    the spec declares no DC state and no activity."""
    if not declared(type(spec)):
        return None
    try:
        use = requirements_lib.lifetime(spec.requirements, target, pdk)
    except requirements_lib.RequirementError as error:
        return PoolReadings.Use(lifetime_error=str(error))
    celsius = quantity.value_in(use.temperature, "degC")
    stated = (
        corners()
        * passive_corners()
        * temperatures(celsius)
        * use_supplies(*use.supply_scales)
    )
    return PoolReadings.Use(
        temperature_c=celsius,
        conditions=[condition_part(found) for found in stated.resolve(spec.pdk)],
    )


def conditions_of(spec: Spec[Any, Any], tech: Tech, target: str) -> list[Condition]:
    """The conditions at which the check simulates the DC states and the
    activities that `spec` declares (`use_of`), held to `tech`'s limits
    (readings.py's `held_conditions`), as each check that reads the pool
    holds its readings' to its own. None (`[]`) where the spec declares
    neither. Raises ElectromigrationError for a PDK whose descriptor gives
    no limits, RequirementError for a use that states no lifetime
    (`requirements.lifetime`), and TechError for one that no limits
    cover."""
    return held_conditions(use_of(spec, target, tech.name), tech, target, spec.pdk)
