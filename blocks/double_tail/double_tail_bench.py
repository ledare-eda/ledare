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

from blocks.double_tail.measurements_pb2 import RegenerationState
from ledare import analysis
from ledare.circuit import circuit_pb2
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic import parts
from ledare.schematic.schematic import GROUND, Block, Netlist, ground
from ledare.sim.simulator import Result, Tran
from ledare.spec.bench import (
    UNDECLARED,
    Bench,
    Done,
    MeasurementData,
    Simulation,
    Step,
    dimension,
    measurement,
)
from ledare.spec.conditions import Condition

# The clock edges take this fraction of a period, as the StrongARM's
# bench's do.
_EDGE_FRACTION = 0.02

# Beside each DAC capacitor, so that the inputs have a level at DC; its time
# constant with the capacitor is many thousand clock periods.
_DAC_LEAK_OHMS = 100e6

# The latch has committed to a decision once its outputs differ by this
# fraction of the supply: from there it regenerates whatever its inputs do.
_COMMIT_FRACTION = 0.1

# The offset from the regeneration's start (`regeneration_offset`), as the
# StrongARM's bench finds it: first from cycles whose sources' differences
# are _SPAN apart, which find an offset within about _SPAN of zero, the
# 1 mV that the spec allows without mismatch and the 3 mV that a gradient
# at its limit adds, with room to spare; then from cycles _STEP apart about
# that, again about what they find until it is within _CENTRED of their
# middle, _CENTRINGS times at most. The outputs' difference, as a fraction
# of the supply, at which the first cycle's to reach it sets the time when
# all are read, before the latch commits. Read later, at a fifth of the
# supply, the NMOS figures under a gradient fell 1.3 % (gf180mcuD) and
# 0.9 % (sky130A) short of the decisions', found by bisection to 0.12 uV
# (a scratch probe), as the latch saturates; with steps of 0.3 mV, they
# were the same within 0.3 %.
_SPAN = 10e-3
_STEP = 1e-3
_CENTRED = 50e-6
_CENTRINGS = 3
_REGENERATION_FRACTION = 0.05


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
    decision_time: Quantity
    # The higher of the two outputs at the end of the reset phase, in volts.
    reset_level: Quantity
    # The lower of fn and fp at the end of the reset phase, in volts.
    precharge_level: Quantity
    # The most that the comparator has moved the difference between its
    # inputs from where it was at clk's rising edge, until the latch has
    # committed (its outputs differ by a tenth of the supply), or until the
    # end of the evaluation phase if it doesn't, in volts.
    kickback: Quantity
    # How far the difference between the inputs has moved from this
    # cycle's rising edge to the next one's, in volts: what the comparator
    # leaves on the DAC's top plates for the next decision. None where the
    # sources change the difference in between, and for the last cycle.
    residual: Quantity | None
    # The energy that the cycle takes, in joules: the supply's charge over
    # the cycle, which resets the nodes that the decision before discharged
    # and makes this one, and the charge that the clocks' sources drive into
    # `clk` and `clkb` (where they drive it in: a driver takes that from its
    # supply, and returns it to ground), at the supply's voltage. The first
    # cycle starts from the reset operating point, so it has no reset's.
    energy: Quantity

    @property
    def residual_magnitude(self) -> Quantity | None:
        """The magnitude of the voltage left for the next decision."""
        return (
            None
            if self.residual is None
            else Quantity(value=abs(value_in(self.residual, "V")), unit="V")
        )


class DoubleTailBench(Bench):
    def __init__(
        self,
        dut: Block,
        condition: Condition,
        clock_period_s: float,
        dac_farads: float,
        load_farads: float,
        clkb_delay_s: float = 0.0,
    ) -> None:
        self.dut = dut
        self.condition = condition
        self.period = clock_period_s
        self.dac = dac_farads
        self.load = load_farads
        # How much later than clk's edges clkb's are.
        self.clkb_delay = clkb_delay_s

    def _prepare_cycles(
        self, differences: Sequence[float], common_mode: float
    ) -> Simulation:
        return Simulation(
            bench=self.testbench(differences, common_mode),
            condition=self.condition,
            analyses=(self.transient(len(differences)),),
            probes=["DUT.fn", "DUT.fp"],
        )

    def transient(self, cycles: int) -> Tran:
        """The transient over `cycles` periods of the clocks, as every
        measurement simulates its testbench."""
        return Tran(
            self.period / 400, self.period * cycles, max_step_s=self.period / 400
        )

    def testbench(self, differences: Sequence[float], common_mode: float) -> Block:
        """The comparator clocked without pause, its inputs the top plates
        of the DAC's capacitors, whose bottom plates are at `common_mode`
        apart by each of `differences` in turn, a cycle each, changed while
        clk is low, its outputs loaded."""
        vdd = self.condition.vdd
        period = self.period
        edge = period * _EDGE_FRACTION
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

        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add(
            "DUT",
            self.dut,
            inp="inp",
            inn="inn",
            clk="clk",
            clkb="clkb",
            outp="outp",
            outn="outn",
            vdd="vdd",
            vss=GROUND,
        )
        netlist.add("VDD", parts.vsource(vdd), p="vdd", n=GROUND)
        netlist.add("VCLK", clock(0, vdd, 0.0), p="clk", n=GROUND)
        netlist.add("VCLKB", clock(vdd, 0, self.clkb_delay), p="clkb", n=GROUND)
        netlist.add(
            "VINP",
            parts.vsource(positive[0], transient=list(zip(times, positive))),
            p="dacp",
            n=GROUND,
        )
        netlist.add(
            "VINN",
            parts.vsource(negative[0], transient=list(zip(times, negative))),
            p="dacn",
            n=GROUND,
        )
        netlist.add("CDP", parts.capacitor(self.dac), a="dacp", b="inp")
        netlist.add("CDN", parts.capacitor(self.dac), a="dacn", b="inn")
        netlist.add("RDP", parts.resistor(_DAC_LEAK_OHMS), a="dacp", b="inp")
        netlist.add("RDN", parts.resistor(_DAC_LEAK_OHMS), a="dacn", b="inn")
        netlist.add("CLP", parts.capacitor(self.load), a="outp", b=GROUND)
        netlist.add("CLN", parts.capacitor(self.load), a="outn", b=GROUND)
        return netlist.build("testbench", [ground(GROUND)])

    @measurement(prepare=_prepare_cycles, result=UNDECLARED)
    def _simulate(
        self, data: MeasurementData, differences: Sequence[float], common_mode: float
    ) -> tuple[Result, list[float]]:
        rising = [self.period / 2 + k * self.period for k in range(len(differences))]
        return data.sessions[0][0], rising

    @measurement(prepare=_prepare_cycles, result=UNDECLARED)
    def cycles(
        self, data: MeasurementData, differences: Sequence[float], common_mode: float
    ) -> list[Cycle]:
        """Decisions for a sequence of input differences, one per cycle."""
        result, rising = type(self)._simulate.read(self, data, differences, common_mode)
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
                    decision_time=Quantity(value=decision_time, unit="s"),
                    reset_level=Quantity(
                        value=max(
                            analysis.value_at(t, outp, reset_end),
                            analysis.value_at(t, outn, reset_end),
                        ),
                        unit="V",
                    ),
                    precharge_level=Quantity(
                        value=min(
                            analysis.value_at(t, fn, reset_end),
                            analysis.value_at(t, fp, reset_end),
                        ),
                        unit="V",
                    ),
                    kickback=Quantity(value=kickback, unit="V"),
                    residual=Quantity(value=at_edges[k + 1] - at_edges[k], unit="V")
                    if held
                    else None,
                    energy=Quantity(
                        value=vdd * analysis.integral(t, drawn, cycle_start, cycle_end),
                        unit="J",
                    ),
                )
            )
        return cycles

    def _prepare_offset(
        self, common_mode: float, span: float, steps: int
    ) -> Simulation:
        differences = [float(d) for d in np.linspace(-span, span, steps)]
        return self._prepare_cycles(differences, common_mode)

    @measurement(prepare=_prepare_offset, result=dimension("V"))
    def offset(
        self, data: MeasurementData, common_mode: float, span: float, steps: int
    ) -> Quantity:
        """The input-referred offset: the difference between the inputs at
        clk's rising edge (as measured) at which the decisions change from -1
        to +1, found by stepping the sources' difference from -span to +span
        over `steps` cycles. Accurate to about span / steps."""
        differences = [float(d) for d in np.linspace(-span, span, steps)]
        cycles = type(self).cycles.read(self, data, differences, common_mode)
        # Undecided (metastable) cycles near the threshold are skipped: the
        # offset lies between the last -1 and the first +1 after it.
        last_negative: Cycle | None = None
        for cycle in cycles:
            if cycle.decision < 0:
                last_negative = cycle
            elif cycle.decision > 0 and last_negative is not None:
                return Quantity(
                    value=(last_negative.input_at_edge + cycle.input_at_edge) / 2,
                    unit="V",
                )
        decisions = [c.decision for c in cycles]
        raise ValueError(
            f"the decisions never change from -1 to +1 within +-{span} V: {decisions}"
        )

    def _regeneration_step(
        self, common_mode: float, middle: float, step: float, refinements: int
    ) -> Step:
        differences = [middle, middle - step, middle, middle + step]
        return Step(
            simulations=(self._prepare_cycles(differences, common_mode),),
            state=RegenerationState(
                centre_v=middle, step_v=step, refinements=refinements
            ),
        )

    def _start_regeneration(self, common_mode: float) -> Step:
        return self._regeneration_step(common_mode, 0.0, _SPAN, 0)

    def _advance_regeneration(
        self, data: MeasurementData, common_mode: float
    ) -> Step | Done:
        state = data.state_as(RegenerationState)
        found, middle = self._regeneration(
            data, common_mode, state.centre_v, state.step_v
        )
        if state.refinements == _CENTRINGS or (
            state.refinements > 0 and abs(found - middle) <= _CENTRED
        ):
            return Done(state=RegenerationState(offset_v=found))
        return self._regeneration_step(common_mode, found, _STEP, state.refinements + 1)

    @measurement(
        prepare=_start_regeneration,
        advance=_advance_regeneration,
        max_stages=1 + _CENTRINGS,
        result=dimension("V"),
    )
    def regeneration_offset(
        self, data: MeasurementData, common_mode: float
    ) -> Quantity:
        """The input-referred offset from where the latch's regeneration
        starts, for what a small change, such as a gradient across the die,
        does to the offset without mismatch, which `offset` resolves only
        to its step: in the inputs' difference at clk's rising edge, as
        measured. Three cycles at the sources' differences of -10, 0 and
        10 mV find it within about 10 mV of zero; then three cycles a
        millivolt apart about it, and again about what they find until it
        is within 50 uV of their middle (see `_regeneration`). Under the
        threshold and current-factor gradients of `per_gradient` along x,
        and with a source of 5 mV at an input's gate, the decisions change
        within a microvolt of it (double_tail_bench_test.py); bisection
        over them put its figures within 0.3 % and 0.08 uV per %/mm of
        theirs. It is no Monte Carlo sample's offset: the latches' own
        mismatch acts later than it reads, and the decisions of four
        samples tried, two on each PDK, changed 5 to 124 uV from it. Raises
        ValueError if the offset is more than about 10 mV from zero."""
        return Quantity(value=data.state_as(RegenerationState).offset_v, unit="V")

    def _regeneration(
        self, data: MeasurementData, common_mode: float, middle: float, step: float
    ) -> tuple[float, float]:
        """The offset from the regeneration's start, from three cycles at
        the sources' differences of `middle` less `step`, `middle` and
        `middle` plus `step`, after one at `middle`, which starts from the
        initial operating point, where the DAC's top plates are at the
        sources: so the inputs' differences at clk's rising edge are about
        `middle` and the DAC's share of a step either side of it. The
        outputs' difference in each at one time after clk's rising edge,
        when the first one's to do so has reached a twentieth of the
        supply, against the inputs' difference at the edge, is a line that
        crosses zero at the offset (see `analysis.regeneration_offset`).
        Returns the offset, and the middle cycle's inputs' difference at
        the edge. Raises ValueError if the offset is outside the cycles'
        inputs' differences."""
        differences = [middle, middle - step, middle, middle + step]
        result, rising = type(self)._simulate.read(self, data, differences, common_mode)
        t = result.x
        inputs = np.real(result.v("inp")) - np.real(result.v("inn"))
        outputs = np.real(result.v("outp")) - np.real(result.v("outn"))
        at_edges = [analysis.value_at(t, inputs, start) for start in rising[1:]]
        offset = analysis.regeneration_offset(
            t,
            outputs,
            rising[1:],
            at_edges,
            _REGENERATION_FRACTION * self.condition.vdd,
            self.period / 2,
        )
        return offset, at_edges[1]
