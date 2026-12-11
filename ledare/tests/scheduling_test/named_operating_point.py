# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""NamedOperatingPoint: a fixture of a type that names its simulations
(proposals/done/looks.md, step 10), the library's operating point of a
fixture's nets and sources, its one simulation named "biased". It plans
what the library's type plans, of its parameters' message, and a name is in
no deck and no request, so a look's pool of its own that plans it plans the
session that the block's check plans for its operating point
(ledare/tests/look_test, `own`). It reads the fixture's nets' voltages and
the sources' currents, and no probe's."""

from __future__ import annotations

from ledare.quantity.quantity import Quantity
from ledare.spec.measurements import program
from ledare.spec.measurements.library.operating_point_pb2 import (
    OperatingPointParameters,
    OperatingPointResult,
)
from ledare.spec.measurements.measurement_type import (
    Fixture,
    Op,
    Results,
    RoleError,
    Simulation,
)


class NamedOperatingPoint:
    """A fixture's operating point, named "biased": the voltages of the
    nets, and the currents of the sources, that its parameters name."""

    parameters = OperatingPointParameters
    result = OperatingPointResult

    def plan(
        self,
        parameters: OperatingPointParameters,
        fixture: Fixture,
    ) -> Simulation:
        if parameters.probes:
            raise RoleError(
                "a fixture's type reads no probe: read a net of the fixture's"
            )
        for net in parameters.voltages:
            fixture.net(net)
        for source in parameters.currents:
            fixture.source(source)
        return Simulation(analyses=(Op(),), name="biased")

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
    program.serve(NamedOperatingPoint())
