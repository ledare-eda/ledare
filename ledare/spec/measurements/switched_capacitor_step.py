# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""SwitchedCapacitorStep: a switched-capacitor stage's output as its
sampling capacitor's plate steps down and, a phase later, up again: how
long each of the output's steps takes to settle within a tolerance of where
it ends, and how fast it slews.

The stage is the fixture's: an amplifier with its sampling capacitor from
a source, the plate, into its inverting input and its feedback capacitor
from there to its output, its DC levels held. The step is the type's: it
drives the plate's source at `swing`, down to 0 V half a settling time in
and up again a phase later, as a stage's switches step it, and reads the
output at those times, which its parameters choose (decisions/specs.md, "A
source's waveform in a transient that its bench fixes is its fixture's,
..."). A phase is two settling times, each edge a hundredth of one, and the
transient's time steps a thousandth.
"""

from __future__ import annotations

import math

import numpy as np
import numpy.typing as npt

from ledare import analysis
from ledare.quantity.quantity import Quantity, value_in
from ledare.sim.simulator import Tran
from ledare.spec.conditions import Condition
from ledare.spec.measurements import figure as shown
from ledare.spec.measurements import program
from ledare.spec.measurements.measurement_type import (
    Fixture,
    Results,
    Simulation,
    drive,
)
from ledare.spec.measurements.switched_capacitor_step_pb2 import (
    SwitchedCapacitorStepParameters,
    SwitchedCapacitorStepResult,
)

# Each phase lasts this many settling times, the first step comes half of
# one in, each step's edge takes this fraction of one, as switches do, and
# the transient's time steps this fraction, which bound its own steps too.
_PHASE = 2.0
_EDGE_FRACTION = 0.01
_STEP_FRACTION = 1 / 1000

# The slew rate is the output's fastest slope over a tenth of a step,
# between these fractions of it: past the start, where the step's
# feedthrough moves the output the wrong way, and short of the end, where
# it settles.
_SLEW_FROM = 0.1
_SLEW_TO = 0.9
_SLEW_TENTHS = 8


def _phases(settling_s: float) -> tuple[float, float]:
    """When the plate steps down, half a settling time of `settling_s` in,
    and up again, a phase later: when the stage's output rises and falls."""
    rise = settling_s / 2
    return rise, rise + _PHASE * settling_s


def _slew(
    time: npt.NDArray[np.float64],
    output: npt.NDArray[np.float64],
    start: float,
    end: float,
) -> tuple[float, tuple[float, float], tuple[float, float], float, float]:
    """The slew rate of `output` in a step from `start` to the level `end`:
    its fastest slope over a tenth of the step, between 10 and 90 % of the
    way, as a positive rate whichever way it goes; the start and the end of
    that tenth, each a time and a level; and the step's first level and
    span. Raises ValueError where it doesn't cross a level."""
    first = output[np.searchsorted(time, start)]
    span = end - first
    direction = "rising" if span > 0 else "falling"
    after = time >= start
    t, y = time[after], output[after]
    levels = np.linspace(_SLEW_FROM, _SLEW_TO, _SLEW_TENTHS + 1)
    times = [analysis.crossing(t, y, first + f * span, direction) for f in levels]
    slopes = np.diff(levels) / np.diff(times)
    i = int(np.argmax(slopes))
    return (
        abs(span) * float(np.max(slopes)),
        (times[i], float(first + levels[i] * span)),
        (times[i + 1], float(first + levels[i + 1] * span)),
        float(first),
        float(span),
    )


def _slew_rate(
    time: npt.NDArray[np.float64],
    output: npt.NDArray[np.float64],
    start: float,
    end: float,
) -> float:
    """The slew rate of `output` in a step from `start` to the level `end`
    (`_slew`). Raises ValueError where it doesn't cross a level."""
    return _slew(time, output, start, end)[0]


class SwitchedCapacitorStep:
    """A switched-capacitor stage's step up and down: each one's settling
    within the tolerance and its slew rate, the plate driven by the type."""

    parameters = SwitchedCapacitorStepParameters
    result = SwitchedCapacitorStepResult

    def plan(
        self,
        parameters: SwitchedCapacitorStepParameters,
        fixture: Fixture,
        condition: Condition,
    ) -> Simulation:
        """The transient over the step's two phases after half a settling
        time, its plate driven; raises ValueError for a settling time that
        isn't positive."""
        fixture.net(parameters.output)
        fixture.source(parameters.source)
        swing = value_in(parameters.swing, "V")
        settling_s = value_in(parameters.settling_time, "s")
        if not settling_s > 0:
            raise ValueError(f"a settling time of {settling_s:g} s")
        edge = settling_s * _EDGE_FRACTION
        rise, fall = _phases(settling_s)
        steps = [
            (0.0, swing),
            (rise, swing),
            (rise + edge, 0.0),
            (fall, 0.0),
            (fall + edge, swing),
        ]
        stop = fall + _PHASE * settling_s
        step = settling_s * _STEP_FRACTION
        return Simulation(
            analyses=(Tran(step, stop, max_step_s=step),),
            drives=(drive(parameters.source, swing, transient=steps),),
        )

    def extract(
        self,
        parameters: SwitchedCapacitorStepParameters,
        fixture: Fixture,
        results: Results,
    ) -> SwitchedCapacitorStepResult:
        rise, fall = _phases(value_in(parameters.settling_time, "s"))
        tolerance = value_in(parameters.tolerance, "V")
        (transient,) = results.sessions[0]
        time = transient.x
        output = np.real(transient.v(fixture.net(parameters.output)))
        settled_high = analysis.value_at(time, output, fall)
        settled_low = float(output[-1])
        before = time <= fall
        rising = analysis.settling_time(
            time[before], output[before], settled_high, tolerance, rise
        )
        falling = analysis.settling_time(time, output, settled_low, tolerance, fall)
        found = SwitchedCapacitorStepResult(
            settling_rising=Quantity(value=rising - rise, unit="s"),
            settling_falling=Quantity(value=falling - fall, unit="s"),
            low=Quantity(value=analysis.value_at(time, output, rise), unit="V"),
            high=Quantity(value=settled_high, unit="V"),
            time=time.tolist(),
            output=output.tolist(),
        )
        for field, (t, y, start, end) in {
            "slew_rising": (time[before], output[before], rise, settled_high),
            "slew_falling": (time, output, fall, settled_low),
        }.items():
            try:
                rate = _slew_rate(t, y, start, end)
            except ValueError:
                continue
            getattr(found, field).CopyFrom(Quantity(value=rate, unit="V/s"))
        return found

    def show(
        self,
        parameters: SwitchedCapacitorStepParameters,
        fixture: Fixture,
        results: Results,
        result: SwitchedCapacitorStepResult,
    ) -> shown.Figure:
        """The output against the time since each step, up and then down, as
        `extract` reads it: the level that it ends at and the tolerance's
        band about it, a marker where it settles, its settling time on the
        time axis, and the tenth of the step that its slew rate is read
        over, the slope through it drawn from 10 to 90 % of the way, its
        rate the marker's value."""
        rise, fall = _phases(value_in(parameters.settling_time, "s"))
        tolerance = value_in(parameters.tolerance, "V")
        (transient,) = results.sessions[0]
        time = transient.x
        output = np.real(transient.v(fixture.net(parameters.output)))
        before = time <= fall
        steps = (
            (rise, time[before], output[before], value_in(result.high, "V"), "rising"),
            (fall, time, output, float(output[-1]), "falling"),
        )
        x = shown.axis("time since the step", "s")
        panels: list[shown.Panel] = []
        fields: list[shown.FieldPlace] = [
            shown.place("low", 0, "y"),
            shown.place("high", 0, "y"),
        ]
        for k, (start, t, y, level, word) in enumerate(steps):
            inside = t >= start
            curves = [shown.curve("output", t[inside] - start, y[inside])]
            markers: list[shown.Marker] = []
            settling = f"settling_{word}"
            settled = (
                value_in(getattr(result, settling), "s")
                if result.HasField(settling)
                else math.inf
            )
            if np.isfinite(settled):
                at = analysis.value_at(t, y, start + settled)
                markers.append(shown.marker(settled, at, "settled", settling))
                fields.append(shown.place(settling, k, "x"))
            slew = f"slew_{word}"
            if result.HasField(slew):
                _, (t0, y0), (t1, y1), first, span = _slew(t, y, start, level)
                slope = (y1 - y0) / (t1 - t0)
                ends = [first + _SLEW_FROM * span, first + _SLEW_TO * span]
                curves.append(
                    shown.curve(
                        "slope",
                        [t0 - start + (end - y0) / slope for end in ends],
                        ends,
                    )
                )
                markers.append(
                    shown.marker(
                        (t0 + t1) / 2 - start,
                        (y0 + y1) / 2,
                        "slew rate",
                        slew,
                        value=getattr(result, slew),
                    )
                )
            panels.append(
                shown.panel(
                    x,
                    shown.axis(f"output, step {'up' if k == 0 else 'down'}", "V"),
                    curves,
                    markers=markers,
                    references=[
                        shown.reference("y", level, "where it ends"),
                        shown.reference("y", level + tolerance, "tolerance"),
                        shown.reference("y", level - tolerance, ""),
                    ],
                )
            )
        return shown.figure(
            panels,
            "Each settling time runs from its step until the output stays within "
            "the tolerance of where it ends; each slew rate is the output's "
            "fastest slope over a tenth of its step, between 10 and 90 % of the "
            "way, drawn through that tenth.",
            fields,
            shared_x=True,
        )


if __name__ == "__main__":
    program.serve(SwitchedCapacitorStep())
