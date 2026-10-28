"""Measurements of a voltage divider."""

from __future__ import annotations

from dataclasses import dataclass

from ic.ledare.circuit import circuit_pb2
from ic.ledare.schematic import parts
from ic.ledare.schematic.schematic import GROUND, Block, Netlist, ground
from ic.ledare.sim.simulator import Op
from ic.ledare.spec.bench import Bench, MeasurementData, Simulation, measurement
from ic.ledare.spec.conditions import Condition


@dataclass(frozen=True)
class DividerMeasurement:
    ratio: float
    # Resistance between the input and ground, in ohms.
    total_resistance: float
    # The current that the divider draws from its input, in amperes.
    current: float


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

    @measurement(prepare=_prepare_measure)
    def measure(self, data: MeasurementData) -> DividerMeasurement:
        vin = self.condition.vdd
        result = data.sessions[0][0]
        current = -result.scalar_i("VIN")
        return DividerMeasurement(
            ratio=result.scalar_v("out") / vin,
            total_resistance=vin / current,
            current=current,
        )
