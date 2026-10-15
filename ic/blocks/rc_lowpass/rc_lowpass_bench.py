"""Measurements of an RC low-pass filter."""

from __future__ import annotations

import numpy as np

from ic.ledare import analysis
from ic.ledare.schematic import parts
from ic.ledare.schematic.schematic import Block, testbench
from ic.ledare.spec.conditions import Condition

_BENCH = """
     *-pVINn-*
     |       |
   [in]    [gnd]

   DUT([in] [out] vss)
                   |
                 [gnd]
"""


class RcLowpassBench:
    def __init__(self, dut: Block, condition: Condition) -> None:
        self.dut = dut
        self.condition = condition

    def frequency_response(
        self, start_hz: float, stop_hz: float
    ) -> tuple[np.ndarray, np.ndarray]:
        """Frequencies and the complex response from in to out."""
        bench = testbench(_BENCH, {"DUT": self.dut, "VIN": parts.vsource(0, ac=1)})
        result = self.condition.simulator.ac(bench, start_hz, stop_hz, 50)
        return result.x, np.asarray(result.v("out"))

    def cutoff_frequency(self, start_hz: float, stop_hz: float) -> float:
        frequency, response = self.frequency_response(start_hz, stop_hz)
        return analysis.cutoff_frequency(frequency, response)

    def passband_gain_db(self, frequency_hz: float) -> float:
        frequency, response = self.frequency_response(frequency_hz, frequency_hz * 10)
        return float(analysis.db(response)[0])
