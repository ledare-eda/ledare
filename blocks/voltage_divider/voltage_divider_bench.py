"""Measurements of a voltage divider."""

from __future__ import annotations

from blocks.voltage_divider.voltage_divider_pb2 import DividerMeasurement
from ledare.circuit import circuit_pb2
from ledare.quantity.quantity import Quantity
from ledare.schematic import parts
from ledare.schematic.schematic import GROUND, Block, Netlist, ground
from ledare.sim.simulator import Op
from ledare.spec.bench import Bench, MeasurementData, Simulation, measurement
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

    def _prepare_measure(self) -> Simulation:
        return Simulation(
            bench=self.testbench(), condition=self.condition, analyses=(Op(),)
        )

    @measurement(prepare=_prepare_measure, result=DividerMeasurement)
    def measure(self, data: MeasurementData) -> DividerMeasurement:
        vin = self.condition.vdd
        result = data.sessions[0][0]
        current = -result.scalar_i("VIN")
        return DividerMeasurement(
            ratio=Quantity(value=result.scalar_v("out") / vin, unit="1"),
            total_resistance=Quantity(value=vin / current, unit="ohm"),
            current=Quantity(value=current, unit="A"),
        )
