"""AmplifierSwing, the OTA's own measurement type: the open-loop transfer
curve, and the outputs over which its gain is at least half its peak.

Its plan sweeps one input about the common mode, the swept source's DC
value in the fixture, which ota.bench gives the open loop's sources
(`transfer_curve`), and its extraction takes each point's difference from
it alike.
"""

from __future__ import annotations

import numpy as np

from blocks.ota.measurements.amplifier_swing_pb2 import AmplifierSwingParameters
from blocks.ota.ota_pb2 import TransferCurve
from ledare.quantity.quantity import Quantity, value_in
from ledare.sim.simulator import Dc
from ledare.spec.conditions import Condition
from ledare.spec.measurements import program
from ledare.spec.measurements.measurement_type import (
    Fixture,
    Results,
    Simulation,
)


def _common_mode(parameters: AmplifierSwingParameters, fixture: Fixture) -> float:
    """The swept source's DC value, about which it sweeps."""
    return fixture.source(parameters.source).voltage_source.value.dc


class AmplifierSwing:
    """The output as one input sweeps about the common mode, open loop."""

    parameters = AmplifierSwingParameters
    result = TransferCurve

    def plan(
        self,
        parameters: AmplifierSwingParameters,
        fixture: Fixture,
        condition: Condition,
    ) -> Simulation:
        fixture.net(parameters.output)
        common_mode = _common_mode(parameters, fixture)
        span = value_in(parameters.span, "V")
        step = value_in(parameters.step, "V")
        return Simulation(
            analyses=(
                Dc(
                    parameters.source.name,
                    common_mode - span,
                    common_mode + span,
                    step,
                ),
            )
        )

    def extract(
        self,
        parameters: AmplifierSwingParameters,
        fixture: Fixture,
        results: Results,
    ) -> TransferCurve:
        (result,) = results.sessions[0]
        difference = result.x - _common_mode(parameters, fixture)
        output = np.real(result.v(fixture.net(parameters.output)))
        gain = np.gradient(output, difference)
        amplifying = output[gain >= gain.max() / 2]
        return TransferCurve(
            difference=difference.tolist(),
            output=output.tolist(),
            high=Quantity(value=float(amplifying.max()), unit="V"),
            low=Quantity(value=float(amplifying.min()), unit="V"),
        )


if __name__ == "__main__":
    program.serve(AmplifierSwing())
