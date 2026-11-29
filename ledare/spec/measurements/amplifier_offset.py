# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""AmplifierOffset: the input-referred offset of an amplifier in a fixture
whose feedback holds one of its inputs, from an operating point alone.

It reads v(inp) - v(held), as the OTA's `offset` reads v(inp) - v(out)
(blocks/ota/ota.bench), and plans the operating point alone, so that a
test of Monte Carlo samples or gradients that reads it simulates nothing
else (decisions/specs.md, "A test of Monte Carlo samples or gradients
reads a measurement that simulates only what the test reads").
"""

from __future__ import annotations

from ledare.quantity.quantity import Quantity
from ledare.sim.simulator import Op
from ledare.spec.conditions import Condition
from ledare.spec.measurements import program
from ledare.spec.measurements.amplifier_offset_pb2 import (
    AmplifierOffsetParameters,
    AmplifierOffsetResult,
)
from ledare.spec.measurements.measurement_type import (
    Fixture,
    Results,
    Simulation,
)


class AmplifierOffset:
    """The offset of an amplifier: v(inp) - v(held) at its fixture's
    operating point."""

    parameters = AmplifierOffsetParameters
    result = AmplifierOffsetResult

    def plan(
        self,
        parameters: AmplifierOffsetParameters,
        fixture: Fixture,
        condition: Condition,
    ) -> Simulation:
        return Simulation(analyses=(Op(),))

    def extract(
        self,
        parameters: AmplifierOffsetParameters,
        fixture: Fixture,
        results: Results,
    ) -> AmplifierOffsetResult:
        (op,) = results.sessions[0]
        inp, held = fixture.net(parameters.inp), fixture.net(parameters.held)
        return AmplifierOffsetResult(
            offset=Quantity(value=op.scalar_v(inp) - op.scalar_v(held), unit="V")
        )


if __name__ == "__main__":
    program.serve(AmplifierOffset())
