# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""OutputRatios (output_ratios.py): its arithmetic of a bank's operating
point, its plan and its refusals, on a fixture of its own, without
simulating."""

from __future__ import annotations

import unittest

from blocks.mirror_bank.measurements.output_ratios import (
    OutputRatios,
    operating_point,
    outputs,
)
from blocks.mirror_bank.measurements.output_ratios_pb2 import OutputRatiosParameters
from ledare.circuit import circuit_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic import parts
from ledare.schematic.schematic import Block, Netlist, ground
from ledare.sim.simulator import Op
from ledare.spec.conditions import nominal
from ledare.spec.measurements.measurement_type import Fixture, RoleError
from ledare.spec.measurements.roles_pb2 import Net, Source

_PDK = pdk_lib.load("gf180mcuD")


def _held(nets: tuple[str, ...] = ("outa", "outb")) -> Block:
    """Outputs held by VOUT through their ammeters, AA and AB, on `nets`,
    each loaded by a resistor, and ibias fed by IBIAS into a resistor."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("IBIAS", parts.isource(5e-6), p="gnd", n="ibias")
    netlist.add("RBIAS", parts.resistor(1e5), a="ibias", b="gnd")
    netlist.add("VOUT", parts.vsource(1.0), p="vo", n="gnd")
    for name, net in zip(("AA", "AB"), nets, strict=True):
        netlist.add(name, parts.vsource(0.0), p="vo", n=net)
    for net in dict.fromkeys(nets):
        netlist.add(f"R{net.upper()}", parts.resistor(1e5), a=net, b="gnd")
    return netlist.build("held", [ground("gnd")])


def _parameters(*weights: float) -> OutputRatiosParameters:
    return OutputRatiosParameters(
        ammeters=[Source(name="AA"), Source(name="AB")],
        weights=[Quantity(value=w, unit="1") for w in weights],
        input=Net(name="ibias"),
        reference=Quantity(value=5e-6, unit="A"),
    )


class OperatingPointTest(unittest.TestCase):
    def test_each_ratio_is_to_the_reference_and_to_its_weight(self) -> None:
        found = operating_point(
            {"outa": 5.1e-6, "outb": 9.8e-6}, [("outa", 1.0), ("outb", 2.0)], 0.9, 5e-6
        )
        self.assertEqual(
            found.ratios["outa"], Quantity(value=5.1e-6 / 5e-6, unit="A/A")
        )
        self.assertEqual(
            found.normalized_ratios["outb"],
            Quantity(value=9.8e-6 / (2.0 * 5e-6), unit="1"),
        )
        self.assertEqual(found.weights["outb"], Quantity(value=2.0, unit="A/A"))
        self.assertEqual(found.input_voltage, Quantity(value=0.9, unit="V"))
        # The reference's current and every output's, as Python's sum adds
        # them.
        self.assertEqual(
            found.total_current,
            Quantity(value=5e-6 + sum([5.1e-6, 9.8e-6]), unit="A"),
        )
        self.assertEqual(found.currents["outa"], Quantity(value=5.1e-6, unit="A"))


class OutputRatiosTest(unittest.TestCase):
    def test_its_plan_is_one_operating_point_of_its_outputs(self) -> None:
        (condition,) = nominal.resolve(_PDK)
        planned = OutputRatios().plan(_parameters(1, 2), Fixture(_held()), condition)
        self.assertEqual(planned.analyses, (Op(),))
        # Each output by its ammeter's net, with its weight.
        found = outputs(
            _parameters(1, 2).ammeters, _parameters(1, 2).weights, Fixture(_held())
        )
        self.assertEqual(found, [("outa", "AA", 1.0), ("outb", "AB", 2.0)])
        self.assertEqual(value_in(_parameters(1, 2).weights[1], "1"), 2.0)

    def test_its_roles_and_weights_are_refused_where_they_mean_nothing(self) -> None:
        (condition,) = nominal.resolve(_PDK)
        for parameters, testbench, error, why in (
            (_parameters(1), _held(), ValueError, "2 ammeters and 1 weights"),
            (
                _parameters(1, 1.5),
                _held(),
                ValueError,
                "outb's weight is a whole number",
            ),
            (_parameters(1, 0), _held(), ValueError, "not 0"),
            (
                _parameters(1, 1),
                _held(("outa", "outa")),
                RoleError,
                "AB is on outa, as an earlier ammeter is",
            ),
        ):
            with self.subTest(why=why):
                with self.assertRaisesRegex(error, why):
                    OutputRatios().plan(parameters, Fixture(testbench), condition)
        missing = _parameters(1, 1)
        missing.input.name = "bias"
        with self.assertRaisesRegex(RoleError, "no net 'bias'"):
            OutputRatios().plan(missing, Fixture(_held()), condition)


if __name__ == "__main__":
    unittest.main()
