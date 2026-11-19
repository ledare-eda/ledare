"""OpenLoopResponse: an amplifier's gain from an AC analysis, its DC gain,
its unity-gain frequency and its phase margin.

The gain is the output's voltage per volt of the AC source's magnitude, or
of a fixture that closes the loop, `closed`, T / (1 - T) of that response
T. Its extraction is the OTA's `dc_gain` and `loop` readers'
(blocks/ota/ota_bench.py), whose `_unity_gain` is `unity_gain` here: the
folded cascode's and the Miller OTA's `open_loop` find the same figures by
the same lines, and are its next users (proposals/measurements.md,
"Inventory").
"""

from __future__ import annotations

import numpy as np
import numpy.typing as npt

from ledare import analysis
from ledare.quantity.quantity import Quantity, value_in
from ledare.sim.simulator import Ac
from ledare.spec.conditions import Condition
from ledare.spec.measurements import program
from ledare.spec.measurements.measurement_type import (
    Fixture,
    Results,
    RoleError,
    Simulation,
)
from ledare.spec.measurements.open_loop_response_pb2 import (
    OpenLoopResponseParameters,
    OpenLoopResponseResult,
)


def unity_gain(
    frequency: npt.NDArray[np.float64], gain: npt.NDArray[np.complex128]
) -> tuple[float, float]:
    """Where an open-loop gain falls to 1, in hertz, and the phase margin
    there: 180 degrees plus its phase, in degrees. Raises ValueError where
    it doesn't fall to 1."""
    unity_gain_hz = 10 ** analysis.crossing(
        np.log10(frequency), analysis.db(gain), 0.0, "falling"
    )
    phase_deg = np.degrees(np.unwrap(np.angle(gain)))
    phase_at_unity = float(
        np.interp(np.log10(unity_gain_hz), np.log10(frequency), phase_deg)
    )
    return unity_gain_hz, 180.0 + phase_at_unity


class OpenLoopResponse:
    """The gain from a fixture's AC source to its output: at the lowest
    frequency, where it falls to 1, and the phase margin there."""

    parameters = OpenLoopResponseParameters
    result = OpenLoopResponseResult

    def plan(
        self,
        parameters: OpenLoopResponseParameters,
        fixture: Fixture,
        condition: Condition,
    ) -> Simulation:
        fixture.net(parameters.output)
        _magnitude(parameters, fixture)
        start = value_in(parameters.start, "Hz")
        stop = value_in(parameters.stop, "Hz")
        if not 0 < start < stop:
            raise ValueError(f"an AC analysis from {start:g} Hz to {stop:g} Hz")
        if parameters.per_decade < 1:
            raise ValueError(
                f"an AC analysis of {parameters.per_decade} points a decade"
            )
        return Simulation(analyses=(Ac(start, stop, parameters.per_decade),))

    def extract(
        self,
        parameters: OpenLoopResponseParameters,
        fixture: Fixture,
        results: Results,
    ) -> OpenLoopResponseResult:
        (ac,) = results.sessions[0]
        response = np.asarray(ac.v(fixture.net(parameters.output))) / _magnitude(
            parameters, fixture
        )
        gain = response / (1 - response) if parameters.closed else response
        found = OpenLoopResponseResult(
            dc_gain=Quantity(value=float(np.abs(gain)[0]), unit="V/V")
        )
        try:
            unity_gain_hz, phase_margin_deg = unity_gain(ac.x, gain)
        except ValueError:
            # A gain that doesn't fall to 1 has neither figure, which an
            # expectation that reads one records as its error.
            return found
        found.unity_gain_frequency.CopyFrom(Quantity(value=unity_gain_hz, unit="Hz"))
        found.phase_margin.CopyFrom(Quantity(value=phase_margin_deg, unit="deg"))
        return found


def _magnitude(parameters: OpenLoopResponseParameters, fixture: Fixture) -> float:
    """The AC magnitude of the source that drives the analysis; raises
    RoleError where it has none, or a phase."""
    value = fixture.source(parameters.source).voltage_source.value
    if value.ac_magnitude == 0 or value.ac_phase_degrees != 0:
        raise RoleError(
            f"the role source: the fixture's {parameters.source.name} drives no "
            "AC analysis of phase 0"
        )
    return value.ac_magnitude


if __name__ == "__main__":
    program.serve(OpenLoopResponse())
