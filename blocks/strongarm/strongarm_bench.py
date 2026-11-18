"""Measurements of a StrongARM comparator.

Each measurement is one transient simulation over several clock cycles. The
clock is low (reset) for the first half of each period and high (evaluate)
for the second, and clkb is its complement, with the same edges unless it is
made late; the inputs only change during reset, and the outputs are read
just before the clock falls.
"""

from __future__ import annotations

import math
from collections.abc import Sequence
from dataclasses import dataclass, replace

import numpy as np

from blocks.strongarm.measurements_pb2 import RegenerationState, ThresholdState
from ledare import analysis
from ledare.circuit import circuit_pb2
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic import parts
from ledare.schematic.schematic import GROUND, Block, Netlist, ground
from ledare.sim.simulator import IntegrationMethod, Result, Tran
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

_EDGE_FRACTION = 0.02

# The offset from the regeneration's start (`regeneration_offset`). It is
# found first from cycles at input differences _SPAN apart, which find an
# offset within _SPAN of zero: the 5 mV that the spec allows the mean
# offset over Monte Carlo samples, about the offset without mismatch, and
# the 3 mV that a gradient at the spec's limit adds. Then from cycles
# _STEP apart about that, again about what they find until it is within
# _CENTRED of their middle, _CENTRINGS times at most. The outputs'
# difference, as a fraction of the supply, at which the first cycle's to
# reach it sets the time when all are read. Read later, at a fifth of the
# supply, the NMOS figures under a gradient fell 1.1 % (gf180mcuD) and
# 3.5 % (sky130A) short of the decisions', found by bisection to 0.12 uV
# (a scratch probe), as the latch saturates; with steps of 0.3 mV, they
# were the same within 0.05 %.
_SPAN = 10e-3
_STEP = 1e-3
# The decision threshold's scans (`decision_threshold`): the fine scan's
# step, and the step of the scans that refine each end of its bracket, a
# quarter of it, each from a fine step below the end to a fine step above
# it. At the fine step alone each end stood up to a step outside the last
# negative or the first positive decision, so the half-width read up to
# 25 uV wide: the four tracks' 150 uV on sky130A after layout, its guard,
# where the ends found so give 134 uV, for 18 cycles more than the 104 of
# the two scans before them (proposals/done/diffusion_stress.md).
_FINE_STEP = 25e-6
_EDGE_STEP = 6.25e-6
_EDGE_POINTS = 2 * round(_FINE_STEP / _EDGE_STEP)
_CENTRED = 50e-6
_CENTRINGS = 3
_REGENERATION_FRACTION = 0.05


@dataclass(frozen=True)
class Cycle:
    # The input difference (inp - inn) during the cycle, in volts.
    input_difference: float
    # +1 if outp ended high and outn low, -1 for the opposite, 0 if the
    # outputs had not separated by half the supply.
    decision: int
    # From the clock's rising edge until the outputs differ by half the
    # supply, in seconds; infinite if they never do.
    decision_time: Quantity
    # The lower of the two outputs at the end of the reset phase, in volts.
    reset_level: Quantity
    # The energy that the cycle takes, in joules: the supply's charge over
    # the cycle, which resets the nodes that the decision before discharged
    # and makes this one, and the charge that the clocks' sources drive into
    # `clk` and `clkb` (where they drive it in: a driver takes that from its
    # supply, and returns it to ground), at the supply's voltage. The first
    # cycle starts from the reset operating point, so it has no reset's.
    energy: Quantity


@dataclass(frozen=True)
class OffsetBracket:
    """Resolved negative and positive decisions bounding the threshold,
    in volts. Undecided cycles inside the bracket widen it; the midpoint
    alone is not a measurement of greater precision than half_width."""

    _lower: float
    _upper: float
    undecided: int = 0

    @property
    def midpoint(self) -> Quantity:
        return Quantity(value=(self._lower + self._upper) / 2, unit="V")

    @property
    def half_width(self) -> Quantity:
        return Quantity(value=(self._upper - self._lower) / 2, unit="V")

    @property
    def lower(self) -> Quantity:
        return Quantity(value=self._lower, unit="V")

    @property
    def upper(self) -> Quantity:
        return Quantity(value=self._upper, unit="V")


def _edge_scans(bracket: OffsetBracket) -> tuple[list[float], list[float]]:
    """The inputs of the scans that refine `bracket`'s ends, a fine
    scan's, increasing at _EDGE_STEP: from a fine step below its lower end
    to the last before the fine scan's next input above it, and from the
    first after the fine scan's input below its upper end to a fine step
    above it."""
    lower = [
        value_in(bracket.lower, "V") - _FINE_STEP + k * _EDGE_STEP
        for k in range(_EDGE_POINTS)
    ]
    upper = [
        value_in(bracket.upper, "V") + _FINE_STEP - k * _EDGE_STEP
        for k in range(_EDGE_POINTS)
    ][::-1]
    return lower, upper


def _ordered(cycles: Sequence[Cycle]) -> bool:
    """Whether no negative decision follows a positive one in the
    increasing scan `cycles`."""
    positive = False
    for cycle in cycles:
        if cycle.decision == 1:
            positive = True
        elif cycle.decision == -1 and positive:
            return False
    return True


def _refined_bracket(
    fine: OffsetBracket, lower: Sequence[Cycle], upper: Sequence[Cycle]
) -> OffsetBracket:
    """`fine`, a fine scan's bracket, its lower end raised to the last
    negative decision of `lower`, the scan about it, and its upper end
    lowered to the first positive decision of `upper`, the scan about it
    (`_edge_scans`). A scan whose decisions contradict each other or the
    fine scan's, a negative after a positive, a positive at or below the
    fine lower end, or a negative at or above its upper end, refines
    nothing; and where the two scans' decisions together contradict each
    other, a negative at or above a positive, neither does. No input of
    the fine scan stands between an end and its refinement, so the
    undecided cycles inside are the fine scan's."""
    valid_lower = _ordered(lower) and not any(
        c.decision == 1 and c.input_difference <= value_in(fine.lower, "V")
        for c in lower
    )
    valid_upper = _ordered(upper) and not any(
        c.decision == -1 and c.input_difference >= value_in(fine.upper, "V")
        for c in upper
    )
    scans = [s for s, valid in ((lower, valid_lower), (upper, valid_upper)) if valid]
    negatives = [value_in(fine.lower, "V")] + [
        c.input_difference for s in scans for c in s if c.decision == -1
    ]
    positives = [value_in(fine.upper, "V")] + [
        c.input_difference for s in scans for c in s if c.decision == 1
    ]
    if max(negatives) >= min(positives):
        return fine
    low = max(
        [value_in(fine.lower, "V")]
        + [c.input_difference for c in lower if valid_lower and c.decision == -1]
    )
    high = min(
        [value_in(fine.upper, "V")]
        + [c.input_difference for c in upper if valid_upper and c.decision == 1]
    )
    return OffsetBracket(low, high, fine.undecided)


def _decision_bracket(cycles: Sequence[Cycle]) -> OffsetBracket:
    """Finds the last negative and first positive in an increasing scan.
    Rejects missing transitions, invalid decisions and nonmonotonic scans
    instead of returning a reassuring midpoint from an ambiguous result."""
    lower: float | None = None
    upper: float | None = None
    previous = float("-inf")
    for cycle in cycles:
        difference = cycle.input_difference
        if not math.isfinite(difference) or difference <= previous:
            raise ValueError(
                "threshold scan inputs must be finite and strictly increasing"
            )
        previous = difference
        if cycle.decision == -1:
            if upper is not None:
                raise ValueError(
                    "nonmonotonic threshold scan: a negative decision follows a positive one"
                )
            lower = difference
        elif cycle.decision == 1:
            if upper is None:
                upper = difference
        elif cycle.decision != 0:
            raise ValueError(f"invalid threshold decision {cycle.decision}")
    if lower is None or upper is None or lower >= upper:
        raise ValueError(
            "threshold scan has no resolved negative-to-positive transition"
        )
    undecided = sum(
        cycle.decision == 0 and lower < cycle.input_difference < upper
        for cycle in cycles
    )
    return OffsetBracket(lower, upper, undecided)


class StrongArmBench(Bench):
    def __init__(
        self,
        dut: Block,
        condition: Condition,
        clock_period_s: float,
        load_farads: float,
        *,
        max_step_s: float | None = None,
        method: IntegrationMethod = "trapezoidal",
        clkb_delay_s: float = 0.0,
    ) -> None:
        self.dut = dut
        self.condition = condition
        self.period = clock_period_s
        self.load = load_farads
        self.max_step = clock_period_s / 400 if max_step_s is None else max_step_s
        if not math.isfinite(self.max_step) or self.max_step <= 0:
            raise ValueError("max_step_s must be finite and positive")
        self.method = method
        # How much later than clk's edges clkb's are.
        self.clkb_delay = clkb_delay_s

    def _prepare_cycles(
        self, differences: Sequence[float], common_mode: float
    ) -> Simulation:
        return Simulation(
            bench=self.testbench(differences, common_mode),
            condition=self.condition,
            analyses=(self.transient(len(differences)),),
        )

    def transient(self, cycles: int) -> Tran:
        """The transient over `cycles` periods of the clock, as every
        measurement simulates its testbench."""
        return Tran(
            self.max_step,
            self.period * cycles,
            max_step_s=self.max_step,
            method=self.method,
        )

    def testbench(self, differences: Sequence[float], common_mode: float) -> Block:
        """The comparator clocked without pause, its inputs at `common_mode`
        apart by each of `differences` in turn, a cycle each, changed while
        the clock is low, its outputs loaded."""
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

        netlist.add("VCLK", clock(0, vdd, 0.0), p="clk", n=GROUND)
        netlist.add("VCLKB", clock(vdd, 0, self.clkb_delay), p="clkb", n=GROUND)
        netlist.add(
            "VINP",
            parts.vsource(positive[0], transient=list(zip(times, positive))),
            p="inp",
            n=GROUND,
        )
        netlist.add(
            "VINN",
            parts.vsource(negative[0], transient=list(zip(times, negative))),
            p="inn",
            n=GROUND,
        )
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
        return self._cycles(result, rising, differences)

    def _cycles(
        self, result: Result, rising: Sequence[float], differences: Sequence[float]
    ) -> list[Cycle]:
        """Read the ordinary decision/energy windows from one simulation."""
        vdd = self.condition.vdd
        t = result.x
        outp = np.real(result.v("outp"))
        outn = np.real(result.v("outn"))
        separation = np.abs(outp - outn)
        # ngspice's current of a source flows from p through it to n: the
        # supply's and the clock's into the circuit are their negatives.
        supply = -np.real(result.i("VDD"))
        clock = sum(
            np.maximum(-np.real(result.i(source)), 0.0) for source in ("VCLK", "VCLKB")
        )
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
                Cycle(
                    difference,
                    decision,
                    Quantity(value=decision_time, unit="s"),
                    Quantity(value=reset_level, unit="V"),
                    Quantity(value=energy, unit="J"),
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
        """The input-referred offset: the input difference at which the
        decisions change from -1 to +1, found by stepping the difference from
        -span to +span over `steps` cycles. Accurate to span / steps."""
        differences = [float(d) for d in np.linspace(-span, span, steps)]
        decisions = [
            c.decision
            for c in type(self).cycles.read(self, data, differences, common_mode)
        ]
        # Undecided (metastable) cycles near the threshold are skipped: the
        # offset lies between the last -1 and the first +1 after it.
        last_negative: int | None = None
        for k, decision in enumerate(decisions):
            if decision < 0:
                last_negative = k
            elif decision > 0 and last_negative is not None:
                return Quantity(
                    value=(differences[last_negative] + differences[k]) / 2, unit="V"
                )
        raise ValueError(
            f"the decisions never change from -1 to +1 within +-{span} V: {decisions}"
        )

    def _start_threshold(self, common_mode: float) -> Step:
        coarse = [float(v) for v in np.linspace(-10e-3, 10e-3, 41)]
        return Step(
            simulations=(self._prepare_cycles([coarse[-1], *coarse], common_mode),),
            state=ThresholdState(differences=coarse),
        )

    def _advance_threshold(
        self, data: MeasurementData, common_mode: float
    ) -> Step | Done:
        state = data.state_as(ThresholdState)
        if state.edges:
            return Done(state=self._refined(data, state, common_mode))
        differences = list(state.differences)
        cycles = type(self).cycles.read(
            self, data, [differences[-1], *differences], common_mode
        )[1:]
        found = _decision_bracket(cycles)
        if state.fine:
            lower, upper = _edge_scans(found)
            return Step(
                simulations=(
                    self._prepare_cycles([lower[-1], *lower], common_mode),
                    self._prepare_cycles([upper[-1], *upper], common_mode),
                ),
                state=ThresholdState(
                    fine=True,
                    edges=True,
                    lower=value_in(found.lower, "V"),
                    upper=value_in(found.upper, "V"),
                    undecided=found.undecided,
                ),
            )
        half = max(0.75e-3, value_in(found.half_width, "V") + _FINE_STEP)
        steps = math.ceil(2 * half / _FINE_STEP)
        fine = [
            float(v)
            for v in np.linspace(
                value_in(found.midpoint, "V") - half,
                value_in(found.midpoint, "V") + half,
                steps + 1,
            )
        ]
        return Step(
            simulations=(self._prepare_cycles([fine[-1], *fine], common_mode),),
            state=ThresholdState(differences=fine, fine=True),
        )

    def _refined(
        self, data: MeasurementData, state: ThresholdState, common_mode: float
    ) -> ThresholdState:
        """The fine scan's bracket in `state`, refined by the scans about
        its ends (`_refined_bracket`)."""
        fine = OffsetBracket(state.lower, state.upper, state.undecided)
        lower, upper = (
            type(self).cycles.read(
                self, replace(data, sessions=(session,)), [s[-1], *s], common_mode
            )[1:]
            for session, s in zip(data.sessions, _edge_scans(fine), strict=True)
        )
        found = _refined_bracket(fine, lower, upper)
        return ThresholdState(
            lower=value_in(found.lower, "V"),
            upper=value_in(found.upper, "V"),
            undecided=found.undecided,
        )

    @measurement(
        prepare=_start_threshold,
        advance=_advance_threshold,
        max_stages=3,
        result=UNDECLARED,
    )
    def decision_threshold(
        self, data: MeasurementData, common_mode: float
    ) -> OffsetBracket:
        """Decision-based threshold, without extrapolating regeneration.

        A 41-point scan over +/-10 mV locates the transition, then a scan
        at steps of at most 25 uV over +/-0.75 mV about it refines the
        bracket, and a scan at 6.25 uV about each of the bracket's ends,
        from a fine step below it to a fine step above, refines that end
        (`_EDGE_STEP`, `_refined`). A wider coarse bracket widens the fine
        scan too. Each scan discards a warm-up cycle at its highest input,
        so the first measured cycle also follows a full reset. All use the
        ordinary clock period, output load and decision window of
        `cycles`.
        """
        state = data.state_as(ThresholdState)
        return OffsetBracket(state.lower, state.upper, state.undecided)

    def _regeneration_step(
        self, common_mode: float, middle: float, step: float, refinements: int
    ) -> Step:
        differences = [middle + step, middle - step, middle, middle + step]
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
        found = self._regeneration(data, common_mode, state.centre_v, state.step_v)
        middle = state.centre_v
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
        to its step. Three cycles at input differences of -10, 0 and
        10 mV find it within 10 mV of zero; then three cycles a millivolt
        apart about it, and again about what they find until it is within
        50 uV of their middle (see `_regeneration`). Under the threshold
        and current-factor gradients of `per_gradient` along x, and with a
        source of 5 mV at an input's gate, the decisions change within a
        microvolt of it (strongarm_bench_test.py); bisection over them put
        its figures within 0.2 % and 0.05 uV per %/mm of theirs. It is no
        Monte Carlo sample's offset: the latch's own mismatch acts later
        than it reads, and the decisions of four samples tried, two on each
        PDK, changed 6 to 108 uV from it. Raises ValueError if the offset
        is more than 10 mV from zero."""
        return Quantity(value=data.state_as(RegenerationState).offset_v, unit="V")

    def _regeneration(
        self, data: MeasurementData, common_mode: float, middle: float, step: float
    ) -> float:
        """The offset from the regeneration's start, from three cycles at
        input differences of `middle` less `step`, `middle` and `middle`
        plus `step`, after one at the last's, which starts from the initial
        operating point rather than from a cycle's reset: the outputs'
        difference in each at one time after the clock's rising edge, when
        the first one's to do so has reached a twentieth of the supply,
        through which a line crosses zero at the offset (see
        `analysis.regeneration_offset`). Raises ValueError if the offset is
        further than `step` from `middle`."""
        differences = [middle + step, middle - step, middle, middle + step]
        result, rising = type(self)._simulate.read(self, data, differences, common_mode)
        outputs = np.real(result.v("outp")) - np.real(result.v("outn"))
        return analysis.regeneration_offset(
            result.x,
            outputs,
            rising[1:],
            differences[1:],
            _REGENERATION_FRACTION * self.condition.vdd,
            self.period / 2,
        )
