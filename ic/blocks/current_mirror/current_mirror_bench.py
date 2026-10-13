"""Measurements of a current mirror."""

from __future__ import annotations

from ic.ledare.schematic import parts
from ic.ledare.schematic.schematic import Block, testbench
from ic.ledare.spec.conditions import Condition

_BENCH = """
     *-pVDDn-*    *-pIINn-*      *-pVOUTn-*
     |       |    |       |      |        |
   [vdd]   [gnd] [vdd]   [iin] [iout]   [gnd]

   DUT(iin   iout   vss)
       |      |      |
     [iin]  [iout] [gnd]
"""


class CurrentMirrorBench:
    def __init__(self, dut: Block, condition: Condition) -> None:
        self.dut = dut
        self.condition = condition

    def output_current(self, input_current: float, output_voltage: float) -> float:
        """The current the mirror sinks at its output, in amperes, with
        `input_current` into its input and the output held at
        `output_voltage`."""
        bench = testbench(
            _BENCH,
            {
                "DUT": self.dut,
                "VDD": parts.vsource(self.condition.vdd),
                "IIN": parts.isource(input_current),
                "VOUT": parts.vsource(output_voltage),
            },
        )
        result = self.condition.simulator.op(bench)
        # The source's current flows from p through it to n; the mirror draws
        # current out of p.
        return -result.scalar_i("VOUT")
