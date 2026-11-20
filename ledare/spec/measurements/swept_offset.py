"""SweptOffset: a differential amplifier's input-referred offset, the inputs'
difference at which its outputs are equal, from a DC sweep of one input.

Its fixture holds both inputs at a common mode, one of them through the
source that it sweeps, from `span` below that source's DC value in the
fixture to `span` above, in steps of `step`: the swept input's distance
from its DC value is the inputs' difference, as the other stays, and the
offset is where the outputs' difference crosses 0 rising, interpolated
linearly between the points either side, which steps over which the
outputs are linear make exact enough. The common mode moves by half the
offset, which changes nothing that matters.
"""

from __future__ import annotations

import numpy as np

from ledare import analysis
from ledare.quantity.quantity import Quantity, value_in
from ledare.sim.simulator import Dc
from ledare.spec.conditions import Condition
from ledare.spec.measurements import program
from ledare.spec.measurements.measurement_type import Fixture, Results, Simulation
from ledare.spec.measurements.swept_offset_pb2 import (
    SweptOffsetParameters,
    SweptOffsetResult,
)


def _level(parameters: SweptOffsetParameters, fixture: Fixture) -> float:
    """The swept source's DC value, the common mode, about which it
    sweeps."""
    return fixture.source(parameters.source).voltage_source.value.dc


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
        (dc,) = results.sessions[0]
        difference = dc.x - _level(parameters, fixture)
        outputs = np.real(dc.v(fixture.net(parameters.positive_output))) - np.real(
            dc.v(fixture.net(parameters.negative_output))
        )
        try:
            offset = analysis.crossing(difference, outputs, 0.0, "rising")
        except ValueError:
            # The outputs don't cross within the sweep: an expectation that
            # reads the offset records its absence as its error.
            return SweptOffsetResult()
        return SweptOffsetResult(offset=Quantity(value=offset, unit="V"))


if __name__ == "__main__":
    program.serve(SweptOffset())
