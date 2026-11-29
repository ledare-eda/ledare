# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A type's roles are its parameters' fields of the roles' messages, and a
fixture gives what a role binds only of the role's kind."""

from __future__ import annotations

import unittest

from ledare.circuit import circuit_pb2
from ledare.schematic import parts
from ledare.schematic.schematic import Block, Netlist, ground
from ledare.spec.measurements.amplifier_offset_pb2 import AmplifierOffsetParameters
from ledare.spec.measurements.differential_low_pass_response_pb2 import (
    DifferentialLowPassResponseParameters,
)
from ledare.spec.measurements.input_recovery_pb2 import InputRecoveryParameters
from ledare.spec.measurements.logic_transfer_pb2 import LogicTransferParameters
from ledare.spec.measurements.loop_gain_pb2 import LoopGainParameters
from ledare.spec.measurements.low_pass_response_pb2 import LowPassResponseParameters
from ledare.spec.measurements.measurement_type import (
    Fixture,
    Role,
    RoleError,
    bound_roles,
    roles,
)
from ledare.spec.measurements.open_loop_response_pb2 import (
    OpenLoopResponseParameters,
)
from ledare.spec.measurements.operating_point_pb2 import OperatingPointParameters
from ledare.spec.measurements.propagation_delay_pb2 import (
    PropagationDelayParameters,
)
from ledare.spec.measurements.roles_pb2 import Net, Probe, Source
from ledare.spec.measurements.swept_offset_pb2 import SweptOffsetParameters


def _fixture() -> Fixture:
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("VIN", parts.vsource(1.0, ac=1.0), p="inp", n="gnd")
    netlist.add("IB", parts.isource(1e-6), p="inp", n="out")
    netlist.add("R1", parts.resistor(1e3), a="out", b="gnd")
    testbench: Block = netlist.build("fixture", [ground("gnd")])
    return Fixture(testbench)


class RolesTest(unittest.TestCase):
    def test_the_roles_are_the_fields_of_the_roles_messages(self) -> None:
        self.assertEqual(Role.NET.value, "ledare.Net")
        self.assertEqual(Role.SOURCE.value, "ledare.Source")
        self.assertEqual(Role.PROBE.value, "ledare.Probe")
        for parameters in (
            OpenLoopResponseParameters,
            LoopGainParameters,
            LowPassResponseParameters,
        ):
            self.assertEqual(
                roles(parameters),
                {"output": (Role.NET, False), "source": (Role.SOURCE, False)},
            )
        self.assertEqual(
            roles(OperatingPointParameters),
            {
                "voltages": (Role.NET, True),
                "currents": (Role.SOURCE, True),
                "probes": (Role.PROBE, True),
            },
        )
        pair = {
            "positive_output": (Role.NET, False),
            "negative_output": (Role.NET, False),
        }
        self.assertEqual(
            roles(DifferentialLowPassResponseParameters),
            pair
            | {
                "positive_source": (Role.SOURCE, False),
                "negative_source": (Role.SOURCE, False),
            },
        )
        self.assertEqual(
            roles(SweptOffsetParameters), {"source": (Role.SOURCE, False)} | pair
        )
        self.assertEqual(
            roles(LogicTransferParameters),
            {"source": (Role.SOURCE, False), "output": (Role.NET, False)},
        )
        self.assertEqual(
            roles(PropagationDelayParameters),
            {"input": (Role.NET, False), "output": (Role.NET, False)},
        )
        self.assertEqual(
            roles(InputRecoveryParameters),
            {
                "positive_source": (Role.SOURCE, False),
                "negative_source": (Role.SOURCE, False),
            }
            | pair
            | {"nodes": (Role.NET, True), "probes": (Role.PROBE, True)},
        )

    def test_a_role_binds_what_the_fixture_has_of_its_kind(self) -> None:
        fixture = _fixture()
        self.assertEqual(fixture.net(Net(name="out")), "out")
        self.assertEqual(fixture.source(Source(name="VIN")).name, "VIN")
        with self.assertRaisesRegex(RoleError, "has no net 'mid'"):
            fixture.net(Net(name="mid"))
        with self.assertRaisesRegex(RoleError, "has no element 'VDD'"):
            fixture.source(Source(name="VDD"))
        with self.assertRaisesRegex(RoleError, "IB is a current_source, not a voltage"):
            fixture.source(Source(name="IB"))
        # A probe's instance is one of the testbench's; the net inside it
        # the simulation saves.
        with self.assertRaisesRegex(RoleError, "no instance 'DUT'"):
            fixture.probe(Probe(name="DUT.mid"))
        with self.assertRaisesRegex(RoleError, "isn't a path of an instance"):
            fixture.probe(Probe(name="mid"))

    def test_every_role_is_bound(self) -> None:
        fixture = _fixture()
        self.assertEqual(
            bound_roles(
                OperatingPointParameters(
                    voltages=[Net(name="inp"), Net(name="out")],
                    currents=[Source(name="VIN")],
                ),
                fixture,
            ),
            {"voltages": ("inp", "out"), "currents": ("VIN",), "probes": ()},
        )
        # A repeated role may bind nothing; a singular one must bind.
        self.assertEqual(
            bound_roles(OperatingPointParameters(), fixture),
            {"voltages": (), "currents": (), "probes": ()},
        )
        with self.assertRaisesRegex(RoleError, "the role held is unbound"):
            bound_roles(AmplifierOffsetParameters(inp=Net(name="inp")), fixture)
        with self.assertRaisesRegex(RoleError, "the role currents: .* R1 is a"):
            bound_roles(OperatingPointParameters(currents=[Source(name="R1")]), fixture)


if __name__ == "__main__":
    unittest.main()
