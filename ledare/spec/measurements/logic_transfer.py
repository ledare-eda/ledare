# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""LogicTransfer: a logic gate's static levels, switching threshold and gain,
from a DC sweep of its input from ground to the supply.

Its fixture drives the gate's input through the voltage source that it
sweeps, in `points` steps of the supply over them, so that the sweep's
value is the input's voltage. The output's levels are its values at the
sweep's ends, the high one at ground's end for an inverting gate and at
the supply's for a non-inverting one. The threshold is where the output
first crosses, in its direction, falling for an inverting gate and rising
for a non-inverting one, `level`, half the supply, or, without one, the
input itself, interpolated linearly between the sweep's points either
side, unset where the output doesn't cross within the sweep, so that the
levels and the gain stand. The gain is the steepest slope of the output in
its direction, of numpy's `gradient` over the points. It shows the output
with its levels and threshold crossing above the slope in its direction
with its peak gain (`LogicTransfer.show`).
"""

from __future__ import annotations

import numpy as np
import numpy.typing as npt

from ledare import analysis
from ledare.quantity.quantity import Quantity, value_in
from ledare.sim.simulator import Dc
from ledare.spec.conditions import Condition
from ledare.spec.measurements import figure as shown
from ledare.spec.measurements import program
from ledare.spec.measurements.logic_transfer_pb2 import (
    LogicTransferParameters,
    LogicTransferResult,
)
from ledare.spec.measurements.measurement_type import Fixture, Results, Simulation


def _curve(
    parameters: LogicTransferParameters, fixture: Fixture, results: Results
) -> tuple[npt.NDArray[np.float64], npt.NDArray[np.float64], npt.NDArray[np.float64]]:
    """The swept input voltage, the output voltage, and the output's slope
    in its direction (`-d(output)/d(input)` for an inverting gate,
    `d(output)/d(input)` otherwise)."""
    (dc,) = results.sessions[0]
    vin = dc.x
    vout = np.real(dc.v(fixture.net(parameters.output)))
    slopes = np.gradient(vout, vin)
    return vin, vout, -slopes if parameters.inverting else slopes


class LogicTransfer:
    """A logic gate's transfer curve, its input swept from ground to the
    supply: its levels, its threshold and its steepest gain."""

    parameters = LogicTransferParameters
    result = LogicTransferResult

    def plan(
        self,
        parameters: LogicTransferParameters,
        fixture: Fixture,
        condition: Condition,
    ) -> Simulation:
        """The sweep, of `fixture`, whose roles it checks; raises
        ValueError for a supply or a count of points that can't make one."""
        fixture.net(parameters.output)
        source = fixture.source(parameters.source).name
        supply = value_in(parameters.supply, "V")
        points = parameters.points
        if not (0 < supply and 0 < points):
            raise ValueError(f"a sweep to {supply:g} V in {points} steps")
        return Simulation(analyses=(Dc(source, 0, supply, supply / points),))

    def extract(
        self,
        parameters: LogicTransferParameters,
        fixture: Fixture,
        results: Results,
    ) -> LogicTransferResult:
        vin, vout, slopes = _curve(parameters, fixture, results)
        inverting = parameters.inverting
        high, low = (vout[0], vout[-1]) if inverting else (vout[-1], vout[0])
        found = LogicTransferResult(
            high=Quantity(value=float(high), unit="V"),
            low=Quantity(value=float(low), unit="V"),
            gain=Quantity(value=float(np.max(slopes)), unit="V/V"),
        )
        direction = "falling" if inverting else "rising"
        crossed, level = (
            (vout, value_in(parameters.level, "V"))
            if parameters.HasField("level")
            else (vout - vin, 0)
        )
        try:
            threshold = analysis.crossing(vin, crossed, level, direction)
        except ValueError:
            # The output doesn't cross within the sweep: an expectation
            # that reads the threshold records its absence as its error,
            # and the levels and the gain stand.
            return found
        found.threshold.CopyFrom(Quantity(value=threshold, unit="V"))
        return found

    def show(
        self,
        parameters: LogicTransferParameters,
        fixture: Fixture,
        results: Results,
        result: LogicTransferResult,
    ) -> shown.Figure:
        """The transfer curve over the swept input, with high, low and the
        threshold crossing on the top panel, and the slope in the output's
        direction with its peak gain on the bottom panel."""
        vin, vout, slopes = _curve(parameters, fixture, results)
        inverting = parameters.inverting
        high_at, low_at = (0, -1) if inverting else (-1, 0)
        x = shown.axis("input", "V")
        top_curves = [shown.curve("output", vin, vout)]
        top_markers = [
            shown.marker(vin[high_at], value_in(result.high, "V"), "high", "high"),
            shown.marker(vin[low_at], value_in(result.low, "V"), "low", "low"),
        ]
        references: list[shown.Reference] = []
        fields = [shown.place("high", 0, "y"), shown.place("low", 0, "y")]
        if parameters.HasField("level"):
            level = value_in(parameters.level, "V")
            references.append(shown.reference("y", level, "threshold level"))
            crossing_text = "threshold where the output crosses the level"
        else:
            top_curves.append(
                shown.curve(
                    "output = input",
                    [float(vin[0]), float(vin[-1])],
                    [float(vin[0]), float(vin[-1])],
                )
            )
            crossing_text = "threshold where the output equals the input"
        if result.HasField("threshold"):
            threshold = value_in(result.threshold, "V")
            threshold_y = (
                value_in(parameters.level, "V")
                if parameters.HasField("level")
                else threshold
            )
            top_markers.append(
                shown.marker(threshold, threshold_y, "threshold", "threshold")
            )
            fields.append(shown.place("threshold", 0, "x"))
        peak = int(np.argmax(slopes))
        fields.append(shown.place("gain", 1, "y"))
        slope_label = "−d(output)/d(input)" if inverting else "d(output)/d(input)"
        ends = (
            "high is the output at ground, low at the supply"
            if inverting
            else "low is the output at ground, high at the supply"
        )
        return shown.figure(
            [
                shown.panel(
                    x,
                    shown.axis("output", "V"),
                    top_curves,
                    markers=top_markers,
                    references=references,
                ),
                shown.panel(
                    x,
                    shown.axis(f"gain ({slope_label})", "V/V"),
                    [shown.curve("gain", vin, slopes)],
                    markers=[
                        shown.marker(
                            vin[peak], value_in(result.gain, "V/V"), "gain", "gain"
                        )
                    ],
                ),
            ],
            f"{ends}, {crossing_text}, and gain the peak of {slope_label}.",
            fields,
            shared_x=True,
        )


if __name__ == "__main__":
    program.serve(LogicTransfer())
