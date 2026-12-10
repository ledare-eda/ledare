# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""BrokenLoopGain: the loop gain of a loop closed inside the block under
test, broken at a terminal of one of its MOSFETs, from an AC analysis: its
DC value, its unity-gain frequency and its phase margin.

Its fixture is any that holds the block at an operating point where a loop
passes through the terminal that `broken_at` names, `DUT/M11.g`. The type
plans one AC analysis that breaks the loop there (`Simulation.broken`). The
framework moves the terminal onto a node of its own and injects a series
voltage and then a shunt current there, every other source's AC value 0.
Of the two runs it gives the loop gain at the break, T, by Tian's method
(decisions/netlists_and_simulation.md, "A break moves a device's terminal
onto a node of its own, ..."). Of T the type reads LoopGain's figures
(gain.py), but it reads the phase margin only where the sweep establishes
the reference that the margin's phase is read from (`unreferenced`). A loop
that passes through a net and a source of the fixture, a follower in unity
feedback, is LoopGain's (loop_gain.py).
"""

from __future__ import annotations

import math
from dataclasses import replace

import numpy as np
import numpy.typing as npt

from ledare.spec.measurements import program
from ledare.spec.measurements.figure import Figure
from ledare.spec.measurements.library import gain
from ledare.spec.measurements.library.broken_loop_gain_pb2 import (
    BrokenLoopGainParameters,
)
from ledare.spec.measurements.library.gain_pb2 import GainFigures
from ledare.spec.measurements.measurement_type import Fixture, Results, Simulation

# How far T's phase at the sweep's lowest frequency may stand from 0 degrees,
# T real and positive there, for that phase to be the reference that the
# phase margin is unwrapped from. fd_ota's T at 1 Hz stands 0.01 degrees from
# it. A loop's dominant pole lags it this far at tan(5 degrees), 0.087, of the
# pole's frequency, so a sweep that starts at a twelfth of it or lower reads
# the margin.
REFERENCE_TOLERANCE_DEGREES = 5.0


class BrokenLoopGain:
    """The loop gain T at a terminal inside the block under test, the loop
    broken there: at the lowest frequency, where it falls to 1, and the
    phase margin there, read only where T is real and positive at the
    lowest frequency."""

    parameters = BrokenLoopGainParameters
    result = GainFigures

    def plan(
        self,
        parameters: BrokenLoopGainParameters,
        fixture: Fixture,
    ) -> Simulation:
        return replace(
            gain.sweep(parameters), broken=fixture.terminal(parameters.broken_at)
        )

    def extract(
        self,
        parameters: BrokenLoopGainParameters,
        fixture: Fixture,
        results: Results,
    ) -> GainFigures:
        frequency, loop = _loop(results)
        found = gain.figures(frequency, loop)
        if unreferenced(frequency, loop) is not None:
            found.ClearField("phase_margin")
        return found

    def show(
        self,
        parameters: BrokenLoopGainParameters,
        fixture: Fixture,
        results: Results,
        result: GainFigures,
    ) -> Figure:
        frequency, loop = _loop(results)
        return gain.broken_loop_figure(
            frequency,
            loop,
            result,
            fixture.terminal(parameters.broken_at),
            _missing(frequency, loop, result),
        )


def unreferenced(
    frequency: npt.NDArray[np.float64], loop: npt.NDArray[np.complex128]
) -> str | None:
    """Why T's phase at the sweep's lowest frequency is no reference for a
    phase margin, a sentence's end; None where it is, T there real and
    positive within `REFERENCE_TOLERANCE_DEGREES`. T negative there is
    positive feedback at DC; T not yet real there is a sweep that starts
    above the loop's dominant pole, whose ordinary phase lag can put T's
    real part below 0 too."""
    first = complex(loop[0])
    hz = float(frequency[0])
    if not (math.isfinite(first.real) and math.isfinite(first.imag)) or first == 0:
        return (
            f"T at the sweep's lowest frequency, {hz:g} Hz, is {first}, which "
            "has no phase"
        )
    degrees = math.degrees(math.atan2(first.imag, first.real))
    if abs(degrees) <= REFERENCE_TOLERANCE_DEGREES:
        return None
    if abs(degrees) >= 180 - REFERENCE_TOLERANCE_DEGREES:
        return (
            f"T is negative at the sweep's lowest frequency, {hz:g} Hz, "
            "positive feedback at DC"
        )
    return (
        f"T's phase at the sweep's lowest frequency, {hz:g} Hz, is {degrees:.1f}°, "
        f"not within {REFERENCE_TOLERANCE_DEGREES:g}° of 0°, so the sweep starts "
        "above the loop's dominant pole"
    )


def _missing(
    frequency: npt.NDArray[np.float64],
    loop: npt.NDArray[np.complex128],
    result: GainFigures,
) -> str | None:
    """Why `result` has no phase margin, in a sentence; None where it has
    one."""
    if result.HasField("phase_margin"):
        return None
    why = unreferenced(frequency, loop)
    if why is not None:
        return f"phase_margin is unset: {why}."
    return "T doesn't fall to 1 within the sweep, so phase_margin is unset."


def _loop(
    results: Results,
) -> tuple[npt.NDArray[np.float64], npt.NDArray[np.complex128]]:
    """The analysis's frequencies, in hertz, and the loop gain at the break
    at each, the framework's (`Result.broken`)."""
    (ac,) = results.sessions[0]
    return ac.x, ac.broken


if __name__ == "__main__":
    program.serve(BrokenLoopGain())
