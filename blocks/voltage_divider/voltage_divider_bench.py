"""Measurements of a voltage divider.

The bench holds its fixture, its preparation and its reader apart
(decisions/specs.md, "A bench holds its fixtures, its preparations and its
readers apart, ..."): `testbench` builds the divider across the supply from
the bench's configuration, the DUT and the condition; `_prepare_measure`
names it and its operating point; and `_measure` reads its parameters and
its data alone. The supply, by which it divides, is a parameter that the
bench's configuration fixes, which `measure`, the call that a spec
declares, binds from it.
"""

from __future__ import annotations

from blocks.voltage_divider.voltage_divider_pb2 import DividerMeasurement
from ledare.circuit import circuit_pb2
from ledare.quantity.quantity import Quantity
from ledare.schematic import parts
from ledare.schematic.schematic import GROUND, Block, Netlist, ground
from ledare.sim.simulator import Op
from ledare.spec.bench import (
    Bench,
    MeasurementCall,
    MeasurementData,
    Simulation,
    measurement,
)
from ledare.spec.conditions import Condition


class VoltageDividerBench(Bench):
    def __init__(self, dut: Block, condition: Condition) -> None:
        self.dut = dut
        self.condition = condition

    def testbench(self) -> Block:
        """The divider across the supply, its output unloaded, as
        `measure` simulates it."""
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add("DUT", self.dut, vin="vin", out="out", vss=GROUND)
        netlist.add("VIN", parts.vsource(self.condition.vdd), p="vin", n=GROUND)
        return netlist.build("testbench", [ground(GROUND)])

    def _prepare_measure(self, supply: float) -> Simulation:
        """The divider's operating point across the supply; `supply` is the
        reader's alone."""
        return Simulation(
            bench=self.testbench(), condition=self.condition, analyses=(Op(),)
        )

    @measurement(prepare=_prepare_measure, result=DividerMeasurement)
    def _measure(
        self: object, data: MeasurementData, supply: float
    ) -> DividerMeasurement:
        """The ratio of the output to `supply`, the voltage across the
        divider, in volts, the condition's; the resistance across it; and
        the current that it draws from it."""
        result = data.sessions[0][0]
        current = -result.scalar_i("VIN")
        return DividerMeasurement(
            ratio=Quantity(value=result.scalar_v("out") / supply, unit="1"),
            total_resistance=Quantity(value=supply / current, unit="ohm"),
            current=Quantity(value=current, unit="A"),
        )

    def measure(self) -> MeasurementCall[VoltageDividerBench, DividerMeasurement]:
        """`_measure` across the bench's supply, the condition's, which it
        binds: the call that a spec declares."""
        return VoltageDividerBench._measure.call(supply=self.condition.vdd)
