"""Specification of the double-tail comparator, as the comparator of the
SAR ADC that the StrongARM (blocks/strongarm) is specified for.

What a use requires, what the SAR ADC states about its comparator (as
for the StrongARM: the clock, the load, the DAC that its inputs are, the
smallest input, the time to decide it and the offset) and where its chip
runs for its lifetime, how late clkb may be, and the limits on the
kickback, the offset without mismatch, the energy, the area and the
inputs' coupling, are the requirements
(`SAR_ADC` in `blocks/cdac/requirements/sar_adc.bzl`, and
`requirements/<pdk>.txtpb`), whose comments say where each comes
from.
"""

from __future__ import annotations

from blocks import process
from blocks.double_tail.double_tail_bench import Cycle, DoubleTailBench
from blocks.double_tail.double_tail_pb2 import (
    DoubleTailParameters,
    DoubleTailRequirements,
)
from ledare.quantity.quantity import Quantity, value_in
from ledare.spec.bench import BenchUse, use
from ledare.spec.conditions import (
    Condition,
    corners,
    supplies,
    sweep,
    temperatures,
)
from ledare.spec.spec import (
    Activity,
    Gradients,
    MonteCarlo,
    Samples,
    Spec,
    activity,
    each,
    every,
    expect,
    expect_true,
    gradient_sensitivity,
    mean,
    sigma,
    spec,
)

# The outputs reset to ground, and fn and fp to the supply, within this
# fraction of the supply.
_RESET_FRACTION = 0.05

# The input range, as fractions of the supply, the StrongARM's: the decision
# tests' common modes, and the activities' (see `_activity`).
_INPUT_RANGE = (0.5, 0.8)
# The same, as the tests' sweep states them: fractions, in `1`.
_COMMON_MODES = tuple(Quantity(value=v, unit="1") for v in _INPUT_RANGE)

# The large input of the activities that steer the input stage, as a
# fraction of the supply (`_large_activity`): the most that the supply
# allows at the top of the input range, twice the room above it, the
# DAC's bottom plates at 0.6 and 1.0 of the supply, where a SAR's residue
# is up to half the supply. Rounded to a micro-volt per volt, so that
# 0.8's binary fraction leaves 0.4 in the testbench's sources, not
# 0.39999999999999991.
_LARGE_INPUT = round(2 * (1 - _INPUT_RANGE[1]), 6)

# The StrongARM's conditions (every corner, -40 and 125 C, common modes of
# 0.5 and 0.8 of the supply), at 0.9, 1.0 and 1.1 of the nominal supply
# rather than only at it: the double tail is meant to work at a lower supply.
_DECISION_CONDITIONS = (
    corners()
    * temperatures(-40, 125)
    * supplies(0.9, 1.0, 1.1)
    * sweep("common_mode", *_COMMON_MODES)
)

# The Monte Carlo samples of test_offset. On sky130A the 3-sigma offset is
# 85 % of its 30 mV limit (25.6 mV, three runs of 30 samples pooled), so the
# 95 % bound that the spec holds to the limit, 1.28 times the estimate of
# 30 samples, failed it; of 176 samples, 1.10 times, it passes with a 90 %
# chance at that spread. A multiple of SKY130's session of 8.
_OFFSET_SAMPLES = 176

# The common mode at which test_offset and test_gradient measure the
# offset, as a fraction of the supply.
_OFFSET_COMMON_MODE = 0.6

# The offset that each of the gradients across the die that the specs
# assume (blocks/process.py) may cause: a tenth of the budget for the
# offset from mismatch, as the low-offset OTA's and the StrongARM's specs
# give it. A gradient's offset adds to the random offset at each place on
# the die, which test_offset still bounds by the whole budget, so that at
# worst, both gradients in their worst directions add a fifth to it. At
# 10 mV/mm and 1 %/mm, the limits are 300 um (a uV of offset per mV/mm)
# and 3 mV per %/mm, on both PDKs.
_GRADIENT_SHARE = 0.1

# The periods of the clocks that an activity's transient runs: the first
# from the initial operating point, and the second, which the
# electromigration test measures, periodic: a third period's supply
# current averaged the same within 0.004 % at every condition of gf180mcuD
# and at three of sky130A's, at both ends of the input range, but at ss
# and 0.9 of the supply on sky130A, at half of it, within 0.14 % (README.md,
# "Electromigration").
_ACTIVITY_PERIODS = 2


class DoubleTailSpec(
    Spec[DoubleTailParameters, DoubleTailRequirements],
    no_operating_point=(
        "a clocked comparator: no DC state carries its current, which comes "
        "from its activity"
    ),
):
    @spec()
    def test_coupling(self, condition: Condition) -> None:
        """Aggressor wiring's charge into each input's differential signal,
        weighted by swing before the latch commits: each output moves half
        the 0.1 VDD differential swing, the integrating nodes half of
        45 mV, and clocks the supply. The weights keep the coupling's
        regression comparison (README.md, "Coupling regression")."""
        swings = {
            "outp": condition.vdd * 0.05,
            "outn": condition.vdd * 0.05,
            "fn": 0.0225,
            "fp": 0.0225,
            "clk": condition.vdd,
            "clkb": condition.vdd,
        }
        charges = {
            net: Quantity(
                value=sum(
                    abs(c) * swings[aggressor]
                    for aggressor, c in self.coupling(net).items()
                ),
                unit="C",
            )
            for net in ("inp", "inn")
        }
        expect(each(charges), "{}_coupling").at_most(
            self.requirements.max_input_coupling
        )

    def _bench(
        self, condition: Condition, clkb_delay_s: float = 0.0
    ) -> DoubleTailBench:
        required = self.requirements
        return DoubleTailBench(
            self.dut,
            condition,
            value_in(required.clock_period, "s"),
            value_in(required.dac_capacitance, "F"),
            load_farads=value_in(required.load, "F"),
            clkb_delay_s=clkb_delay_s,
        )

    def _inputs(self, *signs: int) -> list[float]:
        """The smallest input, with each of `signs` in turn."""
        smallest = value_in(self.requirements.smallest_input, "V")
        return [sign * smallest for sign in signs]

    def _decisions_bench(self, condition: Condition) -> BenchUse[DoubleTailBench]:
        common_mode = value_in(condition["common_mode"], "1") * condition.vdd
        sequence = self._inputs(1, -1, -1, 1, 1)
        return use(
            self._bench(condition), DoubleTailBench.cycles.call(sequence, common_mode)
        )

    @spec(_DECISION_CONDITIONS, cycles=_decisions_bench)
    def test_decisions(self, condition: Condition, cycles: list[Cycle]) -> None:
        """Small inputs of either sign are resolved within the time limit,
        moving the inputs little, and the outputs and the input stage reset
        in between. Each sign follows each sign once, and the residual is
        measured where an input repeats. And the energy that a decision
        takes."""
        required = self.requirements
        expect_true(
            every(c.decision == (1 if c.input_difference > 0 else -1) for c in cycles),
            "correct_decisions",
        )
        expect(
            every(Quantity(value=c.decision_time, unit="s") for c in cycles),
            "decision_time",
        ).at_most(required.max_decision_time)
        kickback = Quantity(
            value=value_in(required.smallest_input, "V")
            * value_in(required.max_kickback_per_smallest_input, "1"),
            unit="V",
        )
        expect(
            every(Quantity(value=c.kickback, unit="V") for c in cycles), "kickback"
        ).at_most(kickback)
        residuals = {
            n: Quantity(value=abs(c.residual), unit="V")
            for n, c in enumerate(cycles)
            if c.residual is not None
        }
        expect(every(residuals), "residual").at_most(kickback)
        # The first cycle starts from the initial operating point.
        vdd = condition.vdd
        expect(
            every(
                [Quantity(value=c.reset_level, unit="V") for c in cycles[1:]], start=1
            ),
            "reset_level",
        ).at_most(Quantity(value=_RESET_FRACTION * vdd, unit="V"))
        expect(
            every(
                [Quantity(value=c.precharge_level, unit="V") for c in cycles[1:]],
                start=1,
            ),
            "precharge_level",
        ).at_least(Quantity(value=(1 - _RESET_FRACTION) * vdd, unit="V"))
        # Each decision pulls an output up from ground, where the reset left
        # it, its load's C V from the supply, and the comparator's own nodes
        # besides: so a decision takes more than the load's C V^2, a floor
        # that checks the measurement's sign (a window that misses a phase
        # can still clear it: the load's is less than a tenth of a
        # decision's energy).
        energies = every(
            [Quantity(value=c.energy, unit="J") for c in cycles[1:]], start=1
        )
        load_cv2 = value_in(required.load, "F") * vdd**2
        expect(energies, "energy").at_least(Quantity(value=load_cv2, unit="J"))
        expect(energies, "energy_budget").at_most(required.max_energy)

    def _activity(
        self, condition: Condition, sign: int, common_mode: float
    ) -> Activity:
        """Clocked without pause at its use's clock, deciding the smallest
        input, of `sign`, every cycle, at `common_mode` of the supply, its
        inputs on the DAC's top plates: the heaviest activity that its use
        sustains, a run of the same decision, as a conversion near a full
        scale makes, in which each decision charges the same output and
        discharges the same side of the input stage, which each reset
        restores. Its supply current is the larger at 0.8 of the supply on
        gf180mcuD, by a ninth, and at half of it on sky130A, by a fifth
        (README.md, "Electromigration"), so both ends of the input range
        are declared, and each sign, as the layout isn't symmetric."""
        bench = self._bench(condition)
        inputs = self._inputs(*[sign] * _ACTIVITY_PERIODS)
        return Activity(
            bench.testbench(inputs, common_mode * condition.vdd),
            bench.transient(_ACTIVITY_PERIODS),
            bench.period,
        )

    @activity
    def positive_at_half_supply(self, condition: Condition) -> Activity:
        return self._activity(condition, 1, _INPUT_RANGE[0])

    @activity
    def negative_at_half_supply(self, condition: Condition) -> Activity:
        return self._activity(condition, -1, _INPUT_RANGE[0])

    @activity
    def positive_at_0_8_of_supply(self, condition: Condition) -> Activity:
        return self._activity(condition, 1, _INPUT_RANGE[1])

    @activity
    def negative_at_0_8_of_supply(self, condition: Condition) -> Activity:
        return self._activity(condition, -1, _INPUT_RANGE[1])

    def _large_activity(self, condition: Condition, sign: int) -> Activity:
        """Clocked without pause at its use's clock, deciding a large input
        of `sign` every cycle, as a SAR's first decisions of a conversion
        near a full scale do: the DAC's bottom plates `_LARGE_INPUT` of the
        supply apart at the top of the input range, 0.6 and 1.0 of it. The
        smallest input's runs steer the latch, but hardly the input stage,
        whose sides discharge nearly alike until the latch regenerates; a
        large one sends the first tail through one side from the clock's
        edge, which on gf180mcuD raises the integrating nodes' wires, fp's
        and fn's, from 0.17 of their limit to 0.22. This end bounds the
        other: at half the supply, half of it apart, every wire carried no
        more than at this end or in the smallest input's runs (README.md,
        "Electromigration")."""
        bench = self._bench(condition)
        inputs = [sign * _LARGE_INPUT * condition.vdd] * _ACTIVITY_PERIODS
        return Activity(
            bench.testbench(inputs, _INPUT_RANGE[1] * condition.vdd),
            bench.transient(_ACTIVITY_PERIODS),
            bench.period,
        )

    @activity(steered="inp")
    def large_positive_at_0_8_of_supply(self, condition: Condition) -> Activity:
        return self._large_activity(condition, 1)

    @activity(steered="inn")
    def large_negative_at_0_8_of_supply(self, condition: Condition) -> Activity:
        return self._large_activity(condition, -1)

    @spec()
    def test_area(self, condition: Condition) -> None:
        """The width and area of the layout that the layout generator
        draws."""
        size = self.layout_size()
        expect(Quantity(value=size.width, unit="m"), "width").at_most(
            self.requirements.max_width
        )
        expect(Quantity(value=size.area, unit="m^2"), "area").at_most(
            self.requirements.max_area
        )

    def _late_clkb_bench(self, condition: Condition) -> BenchUse[DoubleTailBench]:
        required = self.requirements
        common_mode = value_in(condition["common_mode"], "1") * condition.vdd
        delay = value_in(required.clkb_delay_period_fraction, "1") * value_in(
            required.clock_period, "s"
        )
        sequence = self._inputs(1, -1, 1, -1)
        return use(
            self._bench(condition, delay),
            DoubleTailBench.cycles.call(sequence, common_mode),
        )

    @spec(_DECISION_CONDITIONS, cycles=_late_clkb_bench)
    def test_late_clkb(self, condition: Condition, cycles: list[Cycle]) -> None:
        """With clkb as late as the clock generator may make it, inputs of
        either sign in turn are still decided correctly. (The decisions take
        longer, where the margin is smallest by more than clkb is late; the
        time limit is for the clocks' nominal timing.)"""
        expect_true(
            every(c.decision == (1 if c.input_difference > 0 else -1) for c in cycles),
            "correct_decisions_late_clkb",
        )

    def _systematic_offset_bench(
        self, condition: Condition
    ) -> BenchUse[DoubleTailBench]:
        common_mode = value_in(condition["common_mode"], "1") * condition.vdd
        return use(
            self._bench(condition),
            DoubleTailBench.offset.call(common_mode, span=0.006, steps=60),
        )

    @spec(sweep("common_mode", *_COMMON_MODES), offset=_systematic_offset_bench)
    def test_systematic_offset(self, condition: Condition, offset: float) -> None:
        """Without mismatch, the offset that the layout's asymmetry gives
        (the schematic is symmetric)."""
        expect(Quantity(value=offset, unit="V"), "systematic_offset").within(
            Quantity(value=0, unit=self.requirements.max_systematic_offset.unit),
            self.requirements.max_systematic_offset,
        )

    def _offset_bench(self, condition: Condition) -> BenchUse[DoubleTailBench]:
        return use(
            self._bench(condition),
            DoubleTailBench.offset.call(
                _OFFSET_COMMON_MODE * condition.vdd, span=0.06, steps=60
            ),
        )

    @spec(offsets=MonteCarlo(_offset_bench, samples=_OFFSET_SAMPLES))
    def test_offset(self, condition: Condition, offsets: Samples[float]) -> None:
        """Input-referred offset from device mismatch, over Monte Carlo
        samples at the nominal condition and a common mode of 0.6 of the
        supply, where the StrongARM's spec measured it when these sizes were
        chosen; it now measures it at half the supply (see README.md). The
        StrongARM's limits bound the difference between the inputs at clk's
        rising edge, as the bench measures it: the inputs' own capacitance
        takes a share of each of the DAC's steps."""
        volts = [Quantity(value=offset, unit="V") for offset in offsets]
        expect(3 * sigma(volts), "offset_3sigma").at_most(
            self.requirements.max_offset_3sigma
        )
        expect(abs(mean(volts)), "offset_mean").at_most(
            self.requirements.max_mean_offset
        )

    def _gradient_bench(self, condition: Condition) -> BenchUse[DoubleTailBench]:
        return use(
            self._bench(condition),
            DoubleTailBench.regeneration_offset.call(
                _OFFSET_COMMON_MODE * condition.vdd
            ),
        )

    @spec(offsets=Gradients(_gradient_bench))
    def test_gradient(self, condition: Condition, offsets: Samples[float]) -> None:
        """Offset per unit of a linear gradient across the die, of threshold
        and of current factor, worst over its direction, NMOS and PMOS each
        with its own (see `per_gradient`), at the common mode of test_offset:
        what a cross-coupled quad of the input pair cancels, which Monte
        Carlo mismatch doesn't model. The offset is the inputs' difference
        at clk's rising edge, found from the regeneration's start, which
        resolves what a step search over decisions can't, within about
        10 mV of zero, past the 1 mV that test_systematic_offset allows
        and the 3 mV that a gradient at the limit adds; further, it is an
        error rather than a figure (`regeneration_offset`). After layout,
        the plain pair gives 6.9 um and 9.6 uV per %/mm on gf180mcuD, 4.1
        um and 1.2 uV per %/mm on sky130A, a fortieth of the limits or
        less; the quad that the rows engine's layout drew, since removed,
        cancelled the pair's part of the threshold's figure but not the
        latch's and the switches' (1.3 to 1.5 um on gf180mcuD, 0.23 to 0.26
        um on sky130A), and of the current factor's nothing on gf180mcuD
        (11.5 to 12.4 uV per %/mm) and little on sky130A (see README.md,
        "Gradients" and "Plain pair or quad")."""
        gradient = gradient_sensitivity(
            [Quantity(value=offset, unit="V") for offset in offsets]
        )
        budget = _GRADIENT_SHARE * value_in(self.requirements.max_offset_3sigma, "V")
        # The threshold's sensitivity is in V/(V/m), a length, which the
        # limit states in m; the current factor's in V/(%/mm).
        expect(gradient.threshold.worst, "offset_per_threshold_gradient").at_most(
            Quantity(
                value=budget / process.THRESHOLD_GRADIENT_V_PER_M[self.pdk.name],
                unit="m",
            )
        )
        expect(
            gradient.current_factor.worst, "offset_per_current_factor_gradient"
        ).at_most(
            Quantity(
                value=budget
                / process.CURRENT_FACTOR_GRADIENT_PERCENT_PER_MM[self.pdk.name],
                unit="V/(%/mm)",
            )
        )
