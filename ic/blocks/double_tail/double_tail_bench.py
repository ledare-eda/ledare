"""Measurements of a double-tail comparator.

Each measurement is one transient simulation over several clock cycles. clk
is low (reset) for the first half of each period and high (evaluate) for
the second, and clkb is its complement, with the same edges unless it is
made late. The outputs are read just before clk falls.

The inputs are driven as a SAR ADC's capacitor DAC drives them: each input
is the top plate of a capacitor whose bottom plate is driven by a source,
and which is otherwise floating (a large resistor beside the capacitor only
sets its level at DC). The charge that the comparator kicks back into its
inputs then moves them as it would move the DAC's top plates, and the
decisions see it. A step of a source reaches its input only in part, as the
input's own capacitance (the pair's gates and the wiring) shares it with
the DAC's; so the input difference that the comparator decides on is
measured, at clk's rising edge, rather than taken from the sources.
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

    *-pVDDn-*     *-pVCLKn-*     *-pVCLKBn-*     *-pVINPn-*     *-pVINNn-*
    |       |     |        |     |         |     |        |     |        |
   [vdd]  [gnd]  [clk]   [gnd]  [clkb]   [gnd]  [dacp]  [gnd]  [dacn]  [gnd]

    *-CDP-*          *-CDN-*
    |     |          |     |
  [dacp] [inp]     [dacn] [inn]

    *-RDP-*          *-RDN-*
    |     |          |     |
  [dacp] [inp]     [dacn] [inn]

    *-CLP-*          *-CLN-*
    |     |          |     |
   [outp] [gnd]     [outn] [gnd]

    DUT([inp] [inn] [clk] [clkb] [outp] [outn] [vdd] vss)
                                                      |
                                                    [gnd]
"""

# The clock edges take this fraction of a period, as the StrongARM's
# bench's do.
_EDGE_FRACTION = 0.02

# Beside each DAC capacitor, so that the inputs have a level at DC; its time
# constant with the capacitor is many thousand clock periods.
_DAC_LEAK_OHMS = 100e6

# The latch has committed to a decision once its outputs differ by this
# fraction of the supply: from there it regenerates whatever its inputs do.
_COMMIT_FRACTION = 0.1


@dataclass(frozen=True)
class Cycle:
    # The input difference (inp - inn) during the cycle, as the DAC's
    # sources set it, in volts.
    input_difference: float
    # The difference between the comparator's inputs at clk's rising edge,
    # as measured, in volts: what it decides on.
    input_at_edge: float
    # +1 if outp ended high and outn low, -1 for the opposite, 0 if the
    # outputs had not separated by half the supply.
    decision: int
    # From clk's rising edge until the outputs differ by half the supply,
    # in seconds; infinite if they never do.
    decision_time: float
    # The higher of the two outputs at the end of the reset phase, in volts.
    reset_level: float
    # The lower of fn and fp at the end of the reset phase, in volts.
    precharge_level: float
    # The most that the comparator has moved the difference between its
    # inputs from where it was at clk's rising edge, until the latch has
    # committed (its outputs differ by a tenth of the supply), or until the
    # end of the evaluation phase if it doesn't, in volts.
    kickback: float
    # How far the difference between the inputs has moved from this
    # cycle's rising edge to the next one's, in volts: what the comparator
    # leaves on the DAC's top plates for the next decision. None where the
    # sources change the difference in between, and for the last cycle.
    residual: float | None
    # The energy that the cycle takes, in joules: the supply's charge over
    # the cycle, which resets the nodes that the decision before discharged
    # and makes this one, and the charge that the clocks' sources drive into
    # `clk` and `clkb` (where they drive it in: a driver takes that from its
    # supply, and returns it to ground), at the supply's voltage. The first
    # cycle starts from the reset operating point, so it has no reset's.
    energy: float


class DoubleTailBench:
    def __init__(
        self,
        dut: Block,
        condition: Condition,
        clock_period_s: float,
        dac_farads: float,
        load_farads: float = 5e-15,
        clkb_delay_s: float = 0.0,
    ) -> None:
        self.dut = dut
        self.condition = condition
        self.period = clock_period_s
        self.dac = dac_farads
        self.load = load_farads
        # How much later than clk's edges clkb's are.
        self.clkb_delay = clkb_delay_s

    def _simulate(
        self, differences: Sequence[float], common_mode: float
    ) -> tuple[Result, list[float]]:
        """Runs one cycle per input difference. Returns the result and the
        times of clk's rising edges."""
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

        def clock(initial: float, pulsed: float, delay: float) -> parts.IdealPart:
            return parts.vsource(
                initial,
                transient=parts.pulse(
                    initial,
                    pulsed,
                    delay_s=period / 2 + delay,
                    rise_s=edge,
                    fall_s=edge,
                    width_s=period / 2 - edge,
                    period_s=period,
                ),
            )

        bench = testbench(
            _BENCH,
            {
                "DUT": self.dut,
                "VDD": parts.vsource(vdd),
                "VCLK": clock(0, vdd, 0.0),
                "VCLKB": clock(vdd, 0, self.clkb_delay),
                "VINP": parts.vsource(
                    positive[0], transient=list(zip(times, positive))
                ),
                "VINN": parts.vsource(
                    negative[0], transient=list(zip(times, negative))
                ),
                "CDP": parts.capacitor(self.dac),
                "CDN": parts.capacitor(self.dac),
                "RDP": parts.resistor(_DAC_LEAK_OHMS),
                "RDN": parts.resistor(_DAC_LEAK_OHMS),
                "CLP": parts.capacitor(self.load),
                "CLN": parts.capacitor(self.load),
            },
        )
        stop = period * len(differences)
        result = self.condition.simulator.tran(
            bench,
            period / 400,
            stop,
            max_step_s=period / 400,
            probes=["DUT.fn", "DUT.fp"],
        )
        return result, rising

    def cycles(self, differences: Sequence[float], common_mode: float) -> list[Cycle]:
        """Decisions for a sequence of input differences, one per cycle."""
        result, rising = self._simulate(differences, common_mode)
        vdd = self.condition.vdd
        t = result.x
        outp = np.real(result.v("outp"))
        outn = np.real(result.v("outn"))
        fn = np.real(result.v("fn", inside=["DUT"]))
        fp = np.real(result.v("fp", inside=["DUT"]))
        inputs = np.real(result.v("inp")) - np.real(result.v("inn"))
        separation = np.abs(outp - outn)
        at_edges = [analysis.value_at(t, inputs, start) for start in rising]
        # ngspice's current of a source flows from p through it to n: the
        # supply's and the clocks' into the circuit are their negatives.
        drawn = -np.real(result.i("VDD")) + sum(
            np.maximum(-np.real(result.i(clock)), 0.0) for clock in ("VCLK", "VCLKB")
        )
        cycles: list[Cycle] = []
        for k, (difference, start) in enumerate(zip(differences, rising)):
            end = start + self.period / 2 * (1 - 2 * _EDGE_FRACTION)
            window = (t >= start) & (t <= end)
            final = analysis.value_at(t, outp - outn, end)
            decision = 0 if abs(final) < vdd / 2 else (1 if final > 0 else -1)
            edge_middle = start + self.period * _EDGE_FRACTION / 2
            try:
                crossed = analysis.crossing(
                    t[window], separation[window], vdd / 2, "rising"
                )
                decision_time = crossed - edge_middle
            except ValueError:
                decision_time = float("inf")
            try:
                committed = analysis.crossing(
                    t[window], separation[window], _COMMIT_FRACTION * vdd, "rising"
                )
            except ValueError:
                committed = end
            before = (t >= start) & (t <= committed)
            kickback = max(
                float(np.max(np.abs(inputs[before] - at_edges[k]), initial=0.0)),
                abs(analysis.value_at(t, inputs, committed) - at_edges[k]),
            )
            held = k + 1 < len(differences) and differences[k + 1] == difference
            reset_end = start - self.period * _EDGE_FRACTION
            cycle_start = start - self.period / 2
            cycle_end = cycle_start + self.period
            cycles.append(
                Cycle(
                    input_difference=difference,
                    input_at_edge=at_edges[k],
                    decision=decision,
                    decision_time=decision_time,
                    reset_level=max(
                        analysis.value_at(t, outp, reset_end),
                        analysis.value_at(t, outn, reset_end),
                    ),
                    precharge_level=min(
                        analysis.value_at(t, fn, reset_end),
                        analysis.value_at(t, fp, reset_end),
                    ),
                    kickback=kickback,
                    residual=at_edges[k + 1] - at_edges[k] if held else None,
                    energy=vdd * analysis.integral(t, drawn, cycle_start, cycle_end),
                )
            )
        return cycles

    def offset(self, common_mode: float, span: float, steps: int) -> float:
        """The input-referred offset: the difference between the inputs at
        clk's rising edge (as measured) at which the decisions change from -1
        to +1, found by stepping the sources' difference from -span to +span
        over `steps` cycles. Accurate to about span / steps."""
        differences = [float(d) for d in np.linspace(-span, span, steps)]
        cycles = self.cycles(differences, common_mode)
        # Undecided (metastable) cycles near the threshold are skipped: the
        # offset lies between the last -1 and the first +1 after it.
        last_negative: Cycle | None = None
        for cycle in cycles:
            if cycle.decision < 0:
                last_negative = cycle
            elif cycle.decision > 0 and last_negative is not None:
                return (last_negative.input_at_edge + cycle.input_at_edge) / 2
        decisions = [c.decision for c in cycles]
        raise ValueError(
            f"the decisions never change from -1 to +1 within +-{span} V: {decisions}"
        )
