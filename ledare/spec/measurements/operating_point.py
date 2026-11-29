# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""OperatingPoint: the generic type, a fixture's DC state as named node
voltages and source currents, which a bench's expressions combine into its
figures, a drop, a ratio, a total current or an offset's drift
(proposals/done/measurements.md, "Granularity").

A current is the source's current into the circuit, out of its p terminal,
ngspice's negated, as the OTA's `supply_current` reads its supply's
(blocks/ota/ota.bench). A net inside the block under test is a probe, which
the simulation saves, and whose voltage it gives by its path inside its
instance, `tail` of `DUT.tail` (`ProbedNet.name`), beside the fixture's
nets' (`_names`).
"""

from __future__ import annotations

from ledare.quantity.quantity import Quantity
from ledare.sim.simulator import Op
from ledare.spec.conditions import Condition
from ledare.spec.measurements import program
from ledare.spec.measurements.measurement_type import (
    Fixture,
    Results,
    RoleError,
    Simulation,
)
from ledare.spec.measurements.operating_point_pb2 import (
    OperatingPointParameters,
    OperatingPointResult,
)


def _names(parameters: OperatingPointParameters, fixture: Fixture) -> list[str]:
    """The names by which the result gives the voltages: each net's, and
    each probe's path inside its instance; raises RoleError for two of one
    name, whose voltages one key can't hold."""
    names = [fixture.net(net) for net in parameters.voltages]
    names += [fixture.probe(probe).name for probe in parameters.probes]
    for name in names:
        if names.count(name) > 1:
            raise RoleError(
                f"the voltages of two nets of the name {name!r}, which the result "
                "gives by their names: read one, or each in an instance of its own"
            )
    return names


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
        _names(parameters, fixture)
        return Simulation(
            analyses=(Op(),),
            probes=tuple(probe.name for probe in parameters.probes),
        )

    def extract(
        self,
        parameters: OperatingPointParameters,
        fixture: Fixture,
        results: Results,
    ) -> OperatingPointResult:
        (op,) = results.sessions[0]
        found = OperatingPointResult()
        _names(parameters, fixture)
        for net in parameters.voltages:
            name = fixture.net(net)
            found.voltages[name].CopyFrom(Quantity(value=op.scalar_v(name), unit="V"))
        for probe in parameters.probes:
            probed = fixture.probe(probe)
            found.voltages[probed.name].CopyFrom(
                Quantity(value=op.scalar_v(probed.net, inside=probed.inside), unit="V")
            )
        for source in parameters.currents:
            fixture.source(source)
            # ngspice's current flows from p through the source to n.
            found.currents[source.name].CopyFrom(
                Quantity(value=-op.scalar_i(source.name), unit="A")
            )
        return found


if __name__ == "__main__":
    program.serve(OperatingPoint())
