# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""SweptOffset: a differential amplifier's input-referred offset, the inputs'
difference at which its outputs are equal, from a DC sweep of one input.

Its fixture holds both inputs at a common mode, one of them through the
source that it sweeps, from `span` below that source's DC value in the
fixture to `span` above, in steps of `step`: the swept input's distance
from its DC value is the inputs' difference, as the other stays, and the
offset is where the outputs' difference crosses 0 rising, interpolated
linearly between the points either side, which steps over which the
outputs are linear make exact enough. The common mode moves by half the
offset, which changes nothing that matters. It shows the outputs'
difference against the inputs' difference, with every sweep sample as a
point for coarse sweeps or only the two samples bracketing the crossing
for denser ones, the 0 V line, and the offset at the crossing
(`SweptOffset.show`).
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
from ledare.spec.measurements.measurement_type import Fixture, Results, Simulation
from ledare.spec.measurements.swept_offset_pb2 import (
    SweptOffsetParameters,
    SweptOffsetResult,
)

# Show every sweep sample as a discrete point up to this many samples: discrete
# point series are never thinned by the view, and beyond ~60 points the plot's
# ~6-pixel dots crowd together on a 470-unit panel while denser sweeps would
# bloat the page. Denser sweeps show only the two samples bracketing the
# crossing.
_ALL_SAMPLES_AT_MOST = 64


def _level(parameters: SweptOffsetParameters, fixture: Fixture) -> float:
    """The swept source's DC value, the common mode, about which it
    sweeps."""
    return fixture.source(parameters.source).voltage_source.value.dc


def _sweep(
    parameters: SweptOffsetParameters, fixture: Fixture, results: Results
) -> tuple[npt.NDArray[np.float64], npt.NDArray[np.float64]]:
    """The inputs' difference (the swept source's distance from its DC
    value) and the outputs' difference across the sweep, both in volts."""
    (dc,) = results.sessions[0]
    difference = dc.x - _level(parameters, fixture)
    outputs = np.real(dc.v(fixture.net(parameters.positive_output))) - np.real(
        dc.v(fixture.net(parameters.negative_output))
    )
    return difference, outputs


def _crossing_index(outputs: npt.NDArray[np.float64]) -> int | None:
    """Index of the first rising 0 V crossing (`outputs[i] < 0 <= outputs[i + 1]`),
    matching `analysis.crossing(..., 0.0, 'rising')`, or None."""
    for i in range(len(outputs) - 1):
        if outputs[i] < 0.0 <= outputs[i + 1]:
            return i
    return None


class SweptOffset:
    """The input difference at which a differential amplifier's outputs
    are equal, one input swept about the common mode."""

    parameters = SweptOffsetParameters
    result = SweptOffsetResult

    def plan(
        self,
        parameters: SweptOffsetParameters,
        fixture: Fixture,
        condition: Condition,
    ) -> Simulation:
        fixture.net(parameters.positive_output)
        fixture.net(parameters.negative_output)
        level = _level(parameters, fixture)
        span = value_in(parameters.span, "V")
        step = value_in(parameters.step, "V")
        if not 0 < step <= span:
            raise ValueError(f"a sweep of {span:g} V either way in steps of {step:g} V")
        return Simulation(
            analyses=(Dc(parameters.source.name, level - span, level + span, step),)
        )

    def extract(
        self,
        parameters: SweptOffsetParameters,
        fixture: Fixture,
        results: Results,
    ) -> SweptOffsetResult:
        difference, outputs = _sweep(parameters, fixture, results)
        try:
            offset = analysis.crossing(difference, outputs, 0.0, "rising")
        except ValueError:
            # The outputs don't cross within the sweep: an expectation that
            # reads the offset records its absence as its error.
            return SweptOffsetResult()
        return SweptOffsetResult(offset=Quantity(value=offset, unit="V"))

    def show(
        self,
        parameters: SweptOffsetParameters,
        fixture: Fixture,
        results: Results,
        result: SweptOffsetResult,
    ) -> shown.Figure:
        """The outputs' difference against the inputs' difference across the
        sweep, with all samples as points up to `_ALL_SAMPLES_AT_MOST` or only
        the two samples bracketing the crossing for denser sweeps, the 0 V
        line, and the offset where it crosses rising."""
        difference, outputs = _sweep(parameters, fixture, results)
        curves = [shown.curve("output difference", difference, outputs)]
        if len(difference) <= _ALL_SAMPLES_AT_MOST:
            curves.append(shown.points("samples", difference, outputs))
        elif result.HasField("offset"):
            crossing = _crossing_index(outputs)
            if crossing is not None:
                curves.append(
                    shown.points(
                        "bracketing samples",
                        difference[crossing : crossing + 2],
                        outputs[crossing : crossing + 2],
                    )
                )
        markers: list[shown.Marker] = []
        fields: list[shown.FieldPlace] = []
        if result.HasField("offset"):
            offset = value_in(result.offset, "V")
            markers.append(shown.marker(offset, 0.0, "offset", "offset"))
            fields.append(shown.place("offset", 0, "x"))
        return shown.figure(
            [
                shown.panel(
                    shown.axis("input difference", "V"),
                    shown.axis("output difference", "V"),
                    curves,
                    markers=markers,
                    references=[shown.reference("y", 0.0, "0 V")],
                )
            ],
            "offset is the input difference where the output difference crosses "
            "0 V rising, interpolated linearly between the sweep's samples either "
            "side.",
            fields,
        )


if __name__ == "__main__":
    program.serve(SweptOffset())
