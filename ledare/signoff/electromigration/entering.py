# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Where a block's currents enter its cell's nets: what the check reads of
them, each device's at a DC state (`Currents`) and over a period of an
activity (`Waveforms`), where it takes them, a state or an activity at a
condition (`At`, at.py), and what enters each region at a state, or at
each time of an activity's period (`Entering`). Where each device lets its
terminals' currents in is inlets.py's, apart from this module, which the
check's planner reads."""

from __future__ import annotations

from collections.abc import Mapping
from dataclasses import dataclass, field

import numpy as np
import numpy.typing as npt

from ledare.signoff.electromigration.shapes import ElectromigrationError

# A current smaller than this, in amperes, 1 pA, is none: far below any
# that wears a wire, and above the rounding of the simulator's and the
# solutions' arithmetic, so that leakage neither fails the balance nor
# fills the report. A resistor, a capacitor or a diode that draws less at
# every time lets nothing in, and what it would have let in is kept apart
# (`Entering.left_out`), which the balance tolerates.
FLOOR = 1e-12


# A DC state's currents: into each terminal of each device of the block, by
# the device's name in its flat netlist and the terminal, in amperes.
Currents = Mapping[str, Mapping[str, float]]


@dataclass(frozen=True)
class Waveforms:
    """The currents of a period of an activity: into each terminal of each
    device of the block, by the device's name in its flat netlist and the
    terminal, in amperes, at each of `times`, in seconds, which run from
    the period's start to its end, between which a current is linear."""

    times: npt.NDArray[np.float64]
    currents: Mapping[str, Mapping[str, npt.NDArray[np.float64]]]

    @staticmethod
    def over(
        times: npt.NDArray[np.float64],
        currents: Mapping[str, Mapping[str, npt.NDArray[np.float64]]],
        start: float,
        stop: float,
    ) -> Waveforms:
        """`currents` at `times`, a transient's, from `start`, where each is
        interpolated, to `stop`, the transient's last time (`period`)."""
        return Waveforms(*period(times, currents, start, stop))


# Each terminal of each device's waveform, by the device's name in the
# block's flat netlist and the terminal, at each time of a transient.
Series = Mapping[str, Mapping[str, npt.NDArray[np.float64]]]


def period(
    times: npt.NDArray[np.float64], series: Series, start: float, stop: float
) -> tuple[npt.NDArray[np.float64], dict[str, dict[str, npt.NDArray[np.float64]]]]:
    """The times of a transient, `times`, from `start`, to `stop`, its last
    time, and `series` at them, each interpolated at `start`, linearly, as
    a waveform is between a transient's times: the period that an
    activity's transient ends with, whose currents the electromigration
    check holds (`Waveforms`) and whose voltages the voltage check
    (ledare/signoff/voltages/voltages.py). Raises ElectromigrationError
    for a period that isn't within the transient."""
    if not times[0] <= start < stop <= times[-1] * (1 + 1e-9):
        raise ElectromigrationError(
            f"the period from {start:g} s to {stop:g} s isn't within the "
            f"transient's {times[0]:g} s to {times[-1]:g} s"
        )
    keep = times > start
    return np.concatenate([[start], times[keep]]), {
        device: {
            terminal: np.concatenate(
                [[float(np.interp(start, times, values))], values[keep]]
            )
            for terminal, values in terminals.items()
        }
        for device, terminals in series.items()
    }


# What the check reads of a DC state, or of a period of an activity.
Measured = Currents | Waveforms


# A current, in amperes: a DC state's, or an activity's at each time of its
# period.
Amperes = float | npt.NDArray[np.float64]


@dataclass(frozen=True)
class Entering:
    """The current that enters each diffusion, tap and poly region of a
    cell's nets (`regions`) at a DC state, in amperes, by the region; and
    the sum of the sizes of the devices' currents that make it up, which
    the balance of what nothing leads out of is held to (measuring.rs's
    `KCL_TOLERANCE`);
    and the sum of the sizes of the currents that the floor left out of
    it, the resistors', capacitors' and diodes' that draw less than 1 pA
    at every time (`FLOOR`), which the balance tolerates (measuring.rs's
    `unbalanced`),
    so that what balances with them balances without them too. Over a
    period of an activity, each at each of `times`, its `Waveforms.times`;
    None at a DC state."""

    amperes: Mapping[int, Amperes]
    gross: Mapping[int, Amperes]
    times: npt.NDArray[np.float64] | None = None
    left_out: Mapping[int, Amperes] = field(default_factory=dict)
