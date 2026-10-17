"""Measurements of a buffer."""

from __future__ import annotations

from dataclasses import dataclass

import numpy as np

from ic.ledare import analysis
from ic.ledare.schematic import parts
from ic.ledare.schematic.schematic import Block, testbench
from ic.ledare.sim.simulator import Result
from ic.ledare.spec.conditions import Condition

_BENCH = """
     *-pVDDn-*       *-pVINn-*
     |       |       |       |
   [vdd]   [gnd]   [in]    [gnd]

   DUT(a   y   [vdd] vss)       *-CL-*
       |   |         |          |    |
     [in] [out]    [gnd]      [out] [gnd]
"""

# The transient of a cycle of the input: it rises at 1 ns and falls at 5 ns,
# and the output has settled after each edge by the end.
_CYCLE_S = 8e-9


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

    def _cycle(self, load_farads: float) -> Result:
        """A transient over one cycle of the input, which rises at 1 ns and
        falls at 5 ns, driving a capacitive load."""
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
        return self.condition.simulator.tran(
            self._bench(vin, load_farads), 1e-12, _CYCLE_S, max_step_s=5e-12
        )

    def energy_per_cycle(self, load_farads: float) -> float:
        """The energy that a cycle of the input, a rising and a falling
        edge, takes from the supply, in joules, driving a capacitive load:
        the load's charge, and the buffer's own: the second inverter's
        gates, which the first charges, both inverters' drains, and the
        current through each inverter's two transistors while its input
        passes between their thresholds. The input's source drives the
        first inverter's gates."""
        result = self._cycle(load_farads)
        # ngspice's current of a source flows from p through it to n: the
        # supply's into the circuit is its negative.
        charge = analysis.integral(result.x, -np.real(result.i("VDD")), 0, _CYCLE_S)
        return self.condition.vdd * charge

    def delays(self, load_farads: float) -> Delays:
        """The propagation delays driving a capacitive load."""
        vdd = self.condition.vdd
        result = self._cycle(load_farads)
        t = result.x
        half = vdd / 2
        input_rise = analysis.crossing(t, result.v("in"), half, "rising")
        input_fall = analysis.crossing(t, result.v("in"), half, "falling")
        output_rise = analysis.crossing(t, result.v("out"), half, "rising")
        output_fall = analysis.crossing(t, result.v("out"), half, "falling")
        return Delays(rising=output_rise - input_rise, falling=output_fall - input_fall)
