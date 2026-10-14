"""Measurements of a buffer."""

from __future__ import annotations

from dataclasses import dataclass

import numpy as np

from ic.ledare import analysis
from ic.ledare.schematic import parts
from ic.ledare.schematic.schematic import Block, testbench
from ic.ledare.spec.conditions import Condition

_BENCH = """
     *-pVDDn-*       *-pVINn-*
     |       |       |       |
   [vdd]   [gnd]   [in]    [gnd]

   DUT(a   y   vdd   vss)       *-aCLb-*
       |   |    |     |         |      |
     [in] [out] [vdd] [gnd]   [out]  [gnd]
"""


@dataclass(frozen=True)
class TransferCurve:
    # Output voltage with the input at ground and at the supply.
    low: float
    high: float
    # The input voltage at which the output crosses half the supply.
    threshold: float
    # The largest small-signal gain.
    gain: float


@dataclass(frozen=True)
class Delays:
    # From the input crossing half the supply to the output crossing it, in
    # seconds, for a rising and a falling output.
    rising: float
    falling: float


class BufferBench:
    def __init__(self, dut: Block, condition: Condition) -> None:
        self.dut = dut
        self.condition = condition

    def _bench(self, vin: parts.IdealPart, load_farads: float) -> Block:
        return testbench(
            _BENCH,
            {
                "DUT": self.dut,
                "VDD": parts.vsource(self.condition.vdd),
                "VIN": vin,
                "CL": parts.capacitor(load_farads),
            },
        )

    def transfer_curve(self) -> TransferCurve:
        vdd = self.condition.vdd
        bench = self._bench(parts.vsource(0), 0)
        result = self.condition.simulator.dc(bench, "VIN", 0, vdd, vdd / 400)
        vin = result.x
        vout = np.real(result.v("out"))
        return TransferCurve(
            low=float(vout[0]),
            high=float(vout[-1]),
            threshold=analysis.crossing(vin, vout, vdd / 2, "rising"),
            gain=float(np.max(np.gradient(vout, vin))),
        )

    def delays(self, load_farads: float) -> Delays:
        """The propagation delays driving a capacitive load."""
        vdd = self.condition.vdd
        edge = 20e-12
        vin = parts.vsource(
            0,
            transient=parts.pulse(
                0,
                vdd,
                delay_s=1e-9,
                rise_s=edge,
                fall_s=edge,
                width_s=4e-9,
                period_s=10e-9,
            ),
        )
        result = self.condition.simulator.tran(
            self._bench(vin, load_farads), 1e-12, 8e-9, max_step_s=5e-12
        )
        t = result.x
        half = vdd / 2
        input_rise = analysis.crossing(t, result.v("in"), half, "rising")
        input_fall = analysis.crossing(t, result.v("in"), half, "falling")
        output_rise = analysis.crossing(t, result.v("out"), half, "rising")
        output_fall = analysis.crossing(t, result.v("out"), half, "falling")
        return Delays(rising=output_rise - input_rise, falling=output_fall - input_fall)
