# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""InputCapacitance, the RC low-pass's own measurement type: the capacitance
that a circuit's input presents to what drives it, from the current into
it at one frequency far below its poles.

There the input's admittance, its current per volt, is the capacitance's
alone, j 2 pi f C, so that its imaginary part over 2 pi f is C: of the RC
low-pass, the capacitor's, with the wiring's, through the resistor, which
is what a driver charges every time that it moves the input. One user
(proposals/done/measurements.md, "Custom types").
"""

from __future__ import annotations

import numpy as np

from blocks.rc_lowpass.measurements.input_capacitance_pb2 import (
    InputCapacitanceParameters,
    InputCapacitanceResult,
)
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


def _magnitude(parameters: InputCapacitanceParameters, fixture: Fixture) -> float:
    """The AC magnitude of the source that drives the input; raises
    RoleError where it has none, or a phase."""
    value = fixture.source(parameters.source).voltage_source.value
    if value.ac_magnitude == 0 or value.ac_phase_degrees != 0:
        raise RoleError(
            f"the role source: the fixture's {parameters.source.name} drives no "
            "AC analysis of phase 0"
        )
    return value.ac_magnitude


class InputCapacitance:
    """The imaginary part of the current into a fixture's input, per volt
    of its source's AC magnitude, over 2 pi f, at one frequency f."""

    parameters = InputCapacitanceParameters
    result = InputCapacitanceResult

    def plan(
        self,
        parameters: InputCapacitanceParameters,
        fixture: Fixture,
        condition: Condition,
    ) -> Simulation:
        _magnitude(parameters, fixture)
        frequency_hz = value_in(parameters.frequency, "Hz")
        if not frequency_hz > 0:
            raise ValueError(f"an AC analysis at {frequency_hz:g} Hz")
        return Simulation(analyses=(Ac(frequency_hz, frequency_hz, 1),))

    def extract(
        self,
        parameters: InputCapacitanceParameters,
        fixture: Fixture,
        results: Results,
    ) -> InputCapacitanceResult:
        (ac,) = results.sessions[0]
        # ngspice's current of a source flows from p through it to n: the
        # current into the input is its negative.
        current = -complex(np.asarray(ac.i(parameters.source.name))[0])
        susceptance = current.imag / _magnitude(parameters, fixture)
        frequency_hz = value_in(parameters.frequency, "Hz")
        return InputCapacitanceResult(
            capacitance=Quantity(
                value=susceptance / (2 * np.pi * frequency_hz), unit="F"
            )
        )


if __name__ == "__main__":
    program.serve(InputCapacitance())
