"""Measurements of a voltage divider."""

from __future__ import annotations

from dataclasses import dataclass

from ic.ledare.circuit import circuit_pb2
from ic.ledare.schematic import parts
from ic.ledare.schematic.schematic import GROUND, Block, Netlist, ground
from ic.ledare.spec.conditions import Condition


@dataclass(frozen=True)
class DividerMeasurement:
    ratio: float
    # Resistance between the input and ground, in ohms.
    total_resistance: float
    # The current that the divider draws from its input, in amperes.
    current: float


class VoltageDividerBench:
    def __init__(self, dut: Block, condition: Condition) -> None:
        self.dut = dut
        self.condition = condition

    def measure(self) -> DividerMeasurement:
        vin = self.condition.vdd
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add("DUT", self.dut, vin="vin", out="out", vss=GROUND)
        netlist.add("VIN", parts.vsource(vin), p="vin", n=GROUND)
        bench = netlist.build("testbench", [ground(GROUND)])
        result = self.condition.simulator.op(bench)
        current = -result.scalar_i("VIN")
        return DividerMeasurement(
            ratio=result.scalar_v("out") / vin,
            total_resistance=vin / current,
            current=current,
        )
