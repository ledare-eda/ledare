# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""AmplifierSwing, the OTA's own measurement type: the open-loop transfer
curve, and the outputs over which its gain is at least half its peak.

Its plan sweeps one input about the common mode, the swept source's DC
value in the fixture, which ota.bench gives the open loop's sources
(`transfer_curve`), and its extraction takes each point's difference from
it alike. It shows the gain against the output, which it judges, with its
half-peak line and the range's ends (`show`), of the same curve (`_curve`).
"""

from __future__ import annotations

import numpy as np
import numpy.typing as npt

from blocks.ota.measurements.amplifier_swing_pb2 import AmplifierSwingParameters
from blocks.ota.ota_pb2 import TransferCurve
from ledare.quantity.quantity import Quantity, value_in
from ledare.sim.simulator import Dc
from ledare.spec.conditions import Condition
from ledare.spec.measurements import figure as shown
from ledare.spec.measurements import program
from ledare.spec.measurements.measurement_type import (
    Fixture,
    Results,
    Simulation,
)


def _common_mode(parameters: AmplifierSwingParameters, fixture: Fixture) -> float:
    """The swept source's DC value, about which it sweeps."""
    return fixture.source(parameters.source).voltage_source.value.dc


def _curve(
    parameters: AmplifierSwingParameters, fixture: Fixture, results: Results
) -> tuple[npt.NDArray[np.float64], npt.NDArray[np.float64], npt.NDArray[np.float64]]:
    """The input differences, the output and the open-loop gain at each,
    the output's slope against the difference."""
    (result,) = results.sessions[0]
    difference = result.x - _common_mode(parameters, fixture)
    output = np.real(result.v(fixture.net(parameters.output)))
    return difference, output, np.gradient(output, difference)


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
        difference, output, gain = _curve(parameters, fixture, results)
        amplifying = output[gain >= gain.max() / 2]
        return TransferCurve(
            difference=difference.tolist(),
            output=output.tolist(),
            high=Quantity(value=float(amplifying.max()), unit="V"),
            low=Quantity(value=float(amplifying.min()), unit="V"),
        )

    def show(
        self,
        parameters: AmplifierSwingParameters,
        fixture: Fixture,
        results: Results,
        result: TransferCurve,
    ) -> shown.Figure:
        """The open-loop gain against the output, the line at half its peak,
        above which it amplifies, and that range's ends, `low` and `high`,
        each on its retained sample, at that sample's gain."""
        _, output, gain = _curve(parameters, fixture, results)
        half = float(gain.max()) / 2

        def on_sample(value: float) -> float:
            return float(gain[int(np.argmin(np.abs(output - value)))])

        return shown.figure(
            [
                shown.panel(
                    shown.axis("output", "V"),
                    shown.axis("open-loop gain", "V/V"),
                    [shown.curve("gain", output, gain)],
                    markers=[
                        shown.marker(
                            result.low.value, on_sample(result.low.value), "low", "low"
                        ),
                        shown.marker(
                            result.high.value,
                            on_sample(result.high.value),
                            "high",
                            "high",
                        ),
                    ],
                    references=[shown.reference("y", half, "half the peak gain")],
                )
            ],
            "The output range is where the open-loop gain stays at least half its "
            "peak; low and high are its ends.",
            [shown.place("low", 0, "x"), shown.place("high", 0, "x")],
        )


if __name__ == "__main__":
    program.serve(AmplifierSwing())
