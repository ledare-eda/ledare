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
the reference that the margin's phase is read from (`unreferenced`), and
where |T| falls through 1 once (`ambiguous`). A loop that passes through a
net and a source of the fixture, a follower in unity feedback, is
LoopGain's (loop_gain.py).

The sweep must start well below the loop's dominant pole, where T of a loop
of negative feedback is real and positive. The type sees T's phase at that
one frequency, its principal value, so it can't tell 0 degrees from -360
degrees: a sweep that starts above two poles and a right-half-plane zero,
say, may pass its check and read a margin 360 degrees off.
"""

from __future__ import annotations

import math
from dataclasses import replace

import numpy as np
import numpy.typing as npt

from ledare.spec.measurements import analysis, program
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
# pole's frequency, so a sweep that starts at a twelfth of it or lower passes.
REFERENCE_TOLERANCE_DEGREES = 5.0


class BrokenLoopGain:
    """The loop gain T at a terminal inside the block under test, the loop
    broken there: at the lowest frequency, where it first falls to 1, and
    the phase margin there, read only where T is real and positive at the
    lowest frequency and falls through 1 once."""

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
        if _unread(frequency, loop):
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
    phase margin, a sentence's end, its phase there and what to do; None
    where it is, T there real and positive within
    `REFERENCE_TOLERANCE_DEGREES`. One point says nothing of why: a sweep
    that starts too high, or a loop whose feedback is positive at DC."""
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
    return (
        f"T at the sweep's lowest frequency, {hz:g} Hz, isn't real and positive, "
        f"its phase there {degrees:.1f}°, more than "
        f"{REFERENCE_TOLERANCE_DEGREES:g}° from 0°; start the sweep lower, well "
        "below the loop's dominant pole"
    )


def ambiguous(
    frequency: npt.NDArray[np.float64], loop: npt.NDArray[np.complex128]
) -> str | None:
    """Why the phase margin at T's first fall through 1 doesn't judge the
    loop, a sentence's end: where |T| falls through 1 more than once within
    the sweep, as a loop with peaking at high frequency does, each fall has
    a margin of its own, and the first's may pass where a later one's
    fails. None where it falls through 1 once or never. Each fall is found
    as `gain.unity_gain` finds the first."""
    falls = analysis.crossings(np.log10(frequency), analysis.db(loop), 0.0, "falling")
    if len(falls) < 2:
        return None
    at = ", ".join(f"{10**fall:.4g} Hz" for fall in falls)
    return (
        f"|T| falls through 1 {len(falls)} times within the sweep, at {at}, "
        "so which fall's margin judges the loop is ambiguous"
    )


def _unread(
    frequency: npt.NDArray[np.float64], loop: npt.NDArray[np.complex128]
) -> list[str]:
    """Why the type reads no phase margin of T, each a sentence's end; none
    where it reads one, or where only T's fall through 1 is missing."""
    found = [unreferenced(frequency, loop), ambiguous(frequency, loop)]
    return [why for why in found if why is not None]


def _missing(
    frequency: npt.NDArray[np.float64],
    loop: npt.NDArray[np.complex128],
    result: GainFigures,
) -> str | None:
    """Why `result` has no phase margin, in a sentence; None where it has
    one."""
    if result.HasField("phase_margin"):
        return None
    why = _unread(frequency, loop)
    if why:
        return f"phase_margin is unset: {'; and '.join(why)}."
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
