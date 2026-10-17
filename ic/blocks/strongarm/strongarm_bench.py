"""Measurements of a StrongARM comparator.

Each measurement is one transient simulation over several clock cycles. The
clock is low (reset) for the first half of each period and high (evaluate)
for the second; the inputs only change during reset, and the outputs are read
just before the clock falls.
"""

from __future__ import annotations

from collections.abc import Sequence
from dataclasses import dataclass

import numpy as np

from ic.ledare import analysis
from ic.ledare.schematic import parts
from ic.ledare.schematic.schematic import Block, testbench
from ic.ledare.sim.simulator import Result
from ic.ledare.spec.conditions import Condition

_BENCH = """

    *-pVDDn-*        *-pVCLKn-*        *-pVINPn-*        *-pVINNn-*
    |       |        |        |        |        |        |        |
   [vdd]   [gnd]    [clk]    [gnd]    [inp]    [gnd]    [inn]    [gnd]

    *-CLP-*          *-CLN-*
    |     |          |     |
   [outp] [gnd]     [outn] [gnd]

    DUT([inp] [inn] [clk] [outp] [outn] [vdd] vss)
                                               |
                                             [gnd]
"""

_EDGE_FRACTION = 0.02


@dataclass(frozen=True)
class Cycle:
    # The input difference (inp - inn) during the cycle, in volts.
    input_difference: float
    # +1 if outp ended high and outn low, -1 for the opposite, 0 if the
    # outputs had not separated by half the supply.
    decision: int
    # From the clock's rising edge until the outputs differ by half the
    # supply, in seconds; infinite if they never do.
    decision_time: float
    # The lower of the two outputs at the end of the reset phase, in volts.
    reset_level: float
    # The energy that the cycle takes, in joules: the supply's charge over
    # the cycle, which resets the nodes that the decision before discharged
    # and makes this one, and the charge that the clock's source drives
    # into `clk` (where it drives it in: a driver takes that from its
    # supply, and returns it to ground), at the supply's voltage. The first
    # cycle starts from the reset operating point, so it has no reset's.
    energy: float


class StrongArmBench:
    def __init__(
        self,
        dut: Block,
        condition: Condition,
        clock_period_s: float,
        load_farads: float = 5e-15,
    ) -> None:
        self.dut = dut
        self.condition = condition
        self.period = clock_period_s
        self.load = load_farads

    def _simulate(
        self, differences: Sequence[float], common_mode: float
    ) -> tuple[Result, list[float]]:
        """Runs one cycle per input difference. Returns the result and the
        times of the clock's rising edges."""
        vdd = self.condition.vdd
        period = self.period
        edge = period * _EDGE_FRACTION
        rising = [period / 2 + k * period for k in range(len(differences))]
        # Change the inputs a quarter period into each reset phase.
        times = [0.0]
        positive = [common_mode + differences[0] / 2]
        negative = [common_mode - differences[0] / 2]
        for k in range(1, len(differences)):
            change = k * period + period / 4
            times += [change, change + edge]
            positive += [positive[-1], common_mode + differences[k] / 2]
            negative += [negative[-1], common_mode - differences[k] / 2]
        bench = testbench(
            _BENCH,
            {
                "DUT": self.dut,
                "VDD": parts.vsource(vdd),
                "VCLK": parts.vsource(
                    0,
                    transient=parts.pulse(
                        0,
                        vdd,
                        delay_s=period / 2,
                        rise_s=edge,
                        fall_s=edge,
                        width_s=period / 2 - edge,
                        period_s=period,
                    ),
                ),
                "VINP": parts.vsource(
                    positive[0], transient=list(zip(times, positive))
                ),
                "VINN": parts.vsource(
                    negative[0], transient=list(zip(times, negative))
                ),
                "CLP": parts.capacitor(self.load),
                "CLN": parts.capacitor(self.load),
            },
        )
        stop = period * len(differences)
        result = self.condition.simulator.tran(
            bench, period / 400, stop, max_step_s=period / 400
        )
        return result, rising

    def cycles(self, differences: Sequence[float], common_mode: float) -> list[Cycle]:
        """Decisions for a sequence of input differences, one per cycle."""
        result, rising = self._simulate(differences, common_mode)
        vdd = self.condition.vdd
        t = result.x
        outp = np.real(result.v("outp"))
        outn = np.real(result.v("outn"))
        separation = np.abs(outp - outn)
        # ngspice's current of a source flows from p through it to n: the
        # supply's and the clock's into the circuit are their negatives.
        supply = -np.real(result.i("VDD"))
        clock = np.maximum(-np.real(result.i("VCLK")), 0.0)
        cycles: list[Cycle] = []
        for difference, start in zip(differences, rising):
            end = start + self.period / 2 * (1 - 2 * _EDGE_FRACTION)
            window = (t >= start) & (t <= end)
            final = analysis.value_at(t, outp - outn, end)
            decision = 0 if abs(final) < vdd / 2 else (1 if final > 0 else -1)
            try:
                crossed = analysis.crossing(
                    t[window], separation[window], vdd / 2, "rising"
                )
                decision_time = crossed - (start + self.period * _EDGE_FRACTION / 2)
            except ValueError:
                decision_time = float("inf")
            reset_end = start - self.period * _EDGE_FRACTION
            reset_level = min(
                analysis.value_at(t, outp, reset_end),
                analysis.value_at(t, outn, reset_end),
            )
            cycle_start = start - self.period / 2
            cycle_end = cycle_start + self.period
            energy = vdd * (
                analysis.integral(t, supply, cycle_start, cycle_end)
                + analysis.integral(t, clock, cycle_start, cycle_end)
            )
            cycles.append(
                Cycle(difference, decision, decision_time, reset_level, energy)
            )
        return cycles

    def offset(self, common_mode: float, span: float, steps: int) -> float:
        """The input-referred offset: the input difference at which the
        decisions change from -1 to +1, found by stepping the difference from
        -span to +span over `steps` cycles. Accurate to span / steps."""
        differences = [float(d) for d in np.linspace(-span, span, steps)]
        decisions = [c.decision for c in self.cycles(differences, common_mode)]
        # Undecided (metastable) cycles near the threshold are skipped: the
        # offset lies between the last -1 and the first +1 after it.
        last_negative: int | None = None
        for k, decision in enumerate(decisions):
            if decision < 0:
                last_negative = k
            elif decision > 0 and last_negative is not None:
                return (differences[last_negative] + differences[k]) / 2
        raise ValueError(
            f"the decisions never change from -1 to +1 within +-{span} V: {decisions}"
        )
