"""Measurements of a voltage divider."""

from __future__ import annotations

from dataclasses import dataclass

from ic.ledare.schematic import parts
from ic.ledare.schematic.schematic import Block, testbench
from ic.ledare.spec.conditions import Condition

_BENCH = """
     *-pVINn-*
     |       |
   [vin]   [gnd]

   DUT([vin] [out] vss)
                    |
                  [gnd]
"""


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
        bench = testbench(_BENCH, {"DUT": self.dut, "VIN": parts.vsource(vin)})
        result = self.condition.simulator.op(bench)
        current = -result.scalar_i("VIN")
        return DividerMeasurement(
            ratio=result.scalar_v("out") / vin,
            total_resistance=vin / current,
            current=current,
        )
