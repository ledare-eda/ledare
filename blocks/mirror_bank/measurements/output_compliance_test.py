"""OutputCompliance (output_compliance.py): an output's span within a band
of its nominal current, the curve's points up to the stop, its plan and its
refusals, on a fixture of its own, without simulating."""

from __future__ import annotations

import unittest

import numpy as np

from blocks.mirror_bank.measurements.output_compliance import (
    SWEEP_STEP_V,
    OutputCompliance,
    output_curve,
    span,
)
from blocks.mirror_bank.measurements.output_compliance_pb2 import (
    OutputComplianceParameters,
)
from ledare.circuit import circuit_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic import parts
from ledare.schematic.schematic import Block, Netlist, ground
from ledare.sim.simulator import Dc
from ledare.spec.conditions import nominal
from ledare.spec.measurements.measurement_type import Fixture, RoleError
from ledare.spec.measurements.roles_pb2 import Source

_PDK = pdk_lib.load("gf180mcuD")


def _held() -> Block:
    """Two outputs held by VOUT through their ammeters, AA and AB, each
    loaded by a resistor."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("VOUT", parts.vsource(0.0), p="vo", n="gnd")
    for name, net in (("AA", "outa"), ("AB", "outb")):
        netlist.add(name, parts.vsource(0.0), p="vo", n=net)
        netlist.add(f"R{net.upper()}", parts.resistor(1e5), a=net, b="gnd")
    return netlist.build("held", [ground("gnd")])


def _parameters(**changed: Quantity) -> OutputComplianceParameters:
    parameters = OutputComplianceParameters(
        ammeters=[Source(name="AA"), Source(name="AB")],
        weights=[Quantity(value=1, unit="1"), Quantity(value=2, unit="1")],
        swept=Source(name="VOUT"),
        stop=Quantity(value=1.8, unit="V"),
        reference=Quantity(value=5e-6, unit="A"),
        band=Quantity(value=0.025, unit="1"),
    )
    for name, value in changed.items():
        getattr(parameters, name).CopyFrom(value)
    return parameters


class SpanTest(unittest.TestCase):
    def test_the_band_is_found_about_half_the_sweep_and_interpolated(self) -> None:
        voltage = np.array([0.0, 0.5, 1.0, 1.5, 2.0])
        # Within 2.5 % of 1 from 0.5 V to 1.5 V, out at both ends.
        current = np.array([0.5, 0.98, 1.0, 1.02, 1.1])
        low, high = span(voltage, current, 1.0, 0.025)
        # Where the error, |i - 1| - 0.025, crosses 0: between 0 and 0.5 V,
        # from 0.475 to -0.005; between 1.5 and 2 V, from -0.005 to 0.075.
        self.assertAlmostEqual(low, 0.5 * 0.475 / 0.48)
        self.assertAlmostEqual(high, 1.5 + 0.5 * 0.005 / 0.08)

    def test_a_band_to_the_sweeps_ends_is_its_ends_and_outside_it_its_middle(
        self,
    ) -> None:
        voltage = np.array([0.0, 1.0, 2.0])
        self.assertEqual(
            span(voltage, np.array([1.0, 1.0, 1.0]), 1.0, 0.025), (0.0, 2.0)
        )
        self.assertEqual(
            span(voltage, np.array([1.0, 2.0, 1.0]), 1.0, 0.025), (1.0, 1.0)
        )

    def test_the_curve_keeps_its_points_up_to_the_stop(self) -> None:
        swept = np.arange(0, 6) * SWEEP_STEP_V
        currents = {"outa": np.full(6, 5e-6), "outb": np.full(6, 1e-5)}
        curve = output_curve(
            swept, currents, [("outa", 1), ("outb", 2)], 5e-6, 0.03, 0.025
        )
        self.assertEqual(len(curve.voltage), 4)
        self.assertEqual(len(curve.outputs["outb"].current), 4)
        # Within the band to the curve's last point, its high end.
        self.assertEqual(value_in(curve.outputs["outb"].high, "V"), float(swept[3]))
        # Without a band, no span.
        bare = output_curve(swept, currents, [("outa", 1)], 5e-6, 0.03, None)
        self.assertFalse(bare.outputs["outa"].HasField("low"))


class OutputComplianceTest(unittest.TestCase):
    def test_its_plan_sweeps_the_held_outputs_source_to_the_stop(self) -> None:
        (condition,) = nominal.resolve(_PDK)
        planned = OutputCompliance().plan(_parameters(), Fixture(_held()), condition)
        self.assertEqual(planned.analyses, (Dc("VOUT", 0.0, 1.8, SWEEP_STEP_V),))
        self.assertEqual(planned.drives, ())

    def test_its_roles_and_its_stop_are_refused_where_they_mean_nothing(self) -> None:
        (condition,) = nominal.resolve(_PDK)
        for parameters, error, why in (
            (
                _parameters(stop=Quantity(value=0, unit="V")),
                ValueError,
                "isn't above 0 V",
            ),
            (
                _parameters(band=Quantity(value=0, unit="1")),
                ValueError,
                "positive fraction",
            ),
        ):
            with self.subTest(why=why):
                with self.assertRaisesRegex(error, why):
                    OutputCompliance().plan(parameters, Fixture(_held()), condition)
        swept = _parameters()
        swept.swept.name = "VX"
        with self.assertRaisesRegex(RoleError, "no element 'VX'"):
            OutputCompliance().plan(swept, Fixture(_held()), condition)


if __name__ == "__main__":
    unittest.main()
