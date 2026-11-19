"""OperatingPoint: the generic type, a fixture's DC state as named node
voltages and source currents, which a bench's expressions combine into its
figures, a drop, a ratio, a total current or an offset's drift
(proposals/measurements.md, "Granularity").

A current is the source's current into the circuit, out of its p terminal,
ngspice's negated, as the OTA's `supply_current` reads its supply's
(blocks/ota/ota.bench).
"""

from __future__ import annotations

from ledare.quantity.quantity import Quantity
from ledare.sim.simulator import Op
from ledare.spec.conditions import Condition
from ledare.spec.measurements import program
from ledare.spec.measurements.measurement_type import (
    Fixture,
    Results,
    Simulation,
)
from ledare.spec.measurements.operating_point_pb2 import (
    OperatingPointParameters,
    OperatingPointResult,
)


class OperatingPoint:
    """A fixture's operating point: the voltages of the nets, and the
    currents of the sources, that its parameters name."""

    parameters = OperatingPointParameters
    result = OperatingPointResult

    def plan(
        self,
        parameters: OperatingPointParameters,
        fixture: Fixture,
        condition: Condition,
    ) -> Simulation:
        return Simulation(analyses=(Op(),))

    def extract(
        self,
        parameters: OperatingPointParameters,
        fixture: Fixture,
        results: Results,
    ) -> OperatingPointResult:
        (op,) = results.sessions[0]
        found = OperatingPointResult()
        for net in parameters.voltages:
            name = fixture.net(net)
            found.voltages[name].CopyFrom(Quantity(value=op.scalar_v(name), unit="V"))
        for source in parameters.currents:
            fixture.source(source)
            # ngspice's current flows from p through the source to n.
            found.currents[source.name].CopyFrom(
                Quantity(value=-op.scalar_i(source.name), unit="A")
            )
        return found


if __name__ == "__main__":
    program.serve(OperatingPoint())
