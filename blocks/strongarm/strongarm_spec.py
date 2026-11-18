"""Specification of the StrongARM comparator.

What a use requires, what the SAR ADC states about its comparator (the
clock, the load, the smallest input, the time to decide it and the
offset) and where its chip runs for its lifetime, how late clkb may be,
and the limits on the energy, the area and the offset without mismatch,
are the requirements (`requirements/<pdk>.txtpb`, and `SAR_ADC` in
`blocks/cdac/requirements/sar_adc.bzl`), whose comments say where
each comes from.
"""

from __future__ import annotations

from blocks import process
from blocks.strongarm.strongarm_bench import Cycle, OffsetBracket, StrongArmBench
from blocks.strongarm.strongarm_pb2 import (
    StrongArmParameters,
    StrongArmRequirements,
)
from ledare.quantity.quantity import Quantity, value_in
from ledare.spec.bench import BenchUse, use
from ledare.spec.conditions import Condition, corners, sweep, temperatures
from ledare.spec.spec import (
    Activity,
    Gradients,
    MonteCarlo,
    Samples,
    Spec,
    activity,
    every,
    expect,
    expect_true,
    gradient_sensitivity,
    mean,
    sigma,
    spec,
)

# The most half-width of the resolved bracket in which the decision
# threshold without mismatch lies (test_systematic_offset): a bound on the
# measurement's quality, not on the circuit, whose threshold the bracket's
# ends hold to the requirements' max_systematic_offset. Near metastability
# the scan leaves cycles unresolved, which widen the bracket: SKY130
# widened it to 100 uV, and the dummy switches, which slow the latch near
# metastability, to 137.5 uV on the four tracks at ss, -40 C and half the
# supply after layout, where it was 87.5 uV without them (README.md,
# "Dummy switches"). The user raised the bound from 125 to 150 uV for
# them (2026-11-04), so that it still bounds the measurement's quality
# rather than quietly treating every scan as +/-12.5 uV. Each end of the
# bracket is found to 6.25 uV, a quarter of the fine scan's step
# (strongarm_bench.py, `_EDGE_STEP`): at the fine step alone the four
# tracks' read 150 uV after layout on sky130A once each finger had its
# diffusion's stress, where the ends found so give 134 uV.
_MAX_THRESHOLD_HALF_WIDTH = Quantity(value=150e-6, unit="V")

# The common mode at which test_offset and test_gradient measure the
# offset, as a fraction of the supply: where a capacitor DAC's top plates
# hold the inputs.
_OFFSET_COMMON_MODE = 0.5

# The offset that each of the gradients across the die that the specs
# assume (blocks/process.py) may cause: a tenth of the budget for the
# offset from mismatch, as the low-offset OTA's spec gives it. A gradient's
# offset adds to the random offset at each place on the die, which
# test_offset still bounds by the whole budget, so that at worst, both
# gradients in their worst directions add a fifth to it. At 10 mV/mm and
# 1 %/mm, the limits are 300 um (a uV of offset per mV/mm) and 3 mV per
# %/mm, on both PDKs.
_GRADIENT_SHARE = 0.1

# The input range, as fractions of the supply, from half the supply, where
# a capacitor DAC's top plates hold the inputs, to 0.8 of it, which a
# preamplifier's outputs may reach: test_decisions's common modes, and the
# activities' (see `_activity`).
_INPUT_RANGE = (0.5, 0.8)
# The same, as the tests' sweep states them: fractions, in `1`.
_COMMON_MODES = tuple(Quantity(value=v, unit="1") for v in _INPUT_RANGE)

# The large input of the activities that steer the input pair, as a
# fraction of the supply (`_large_activity`): the most that the supply
# allows at the top of the input range, twice the room above it, the inputs
# at 0.6 and 1.0 of the supply, where a SAR's residue is up to half the
# supply. Rounded to a micro-volt per volt, so that 0.8's binary fraction
# leaves 0.4 in the testbench's sources, not 0.39999999999999991.
_LARGE_INPUT = round(2 * (1 - _INPUT_RANGE[1]), 6)

# The periods of the clock that an activity's transient runs: the first
# from the initial operating point, which resets nothing, and the second,
# which the electromigration test measures, periodic: a third period's
# supply current averaged the same within 0.004 %, at both ends of the
# input range, at every condition of gf180mcuD and at three of sky130A's
# (README.md, "Electromigration").
_ACTIVITY_PERIODS = 2


class StrongArmSpec(
    Spec[StrongArmParameters, StrongArmRequirements],
    no_operating_point=(
        "a clocked comparator: no DC state carries its current, which comes "
        "from its activity"
    ),
):
    def _bench(self, condition: Condition, clkb_delay_s: float = 0.0) -> StrongArmBench:
        return StrongArmBench(
            self.dut,
            condition,
            value_in(self.requirements.clock_period, "s"),
            load_farads=value_in(self.requirements.load, "F"),
            clkb_delay_s=clkb_delay_s,
        )

    def _sequence(self) -> list[float]:
        """The smallest input, alternately positive and negative."""
        smallest = value_in(self.requirements.smallest_input, "V")
        return [smallest, -smallest, smallest, -smallest]

    # The input range is half the supply, where a capacitor DAC's top plates
    # hold the inputs, to 0.8 of it, which a preamplifier's outputs may reach.
    # The supply is held at its nominal value: at 0.9 of it, sky130A decides
    # too slowly, before and after layout (see README.md).
    def _decisions_bench(self, condition: Condition) -> BenchUse[StrongArmBench]:
        common_mode = value_in(condition["common_mode"], "1") * condition.vdd
        return use(
            self._bench(condition),
            StrongArmBench.cycles.call(self._sequence(), common_mode),
        )

    @spec(
        corners() * temperatures(-40, 125) * sweep("common_mode", *_COMMON_MODES),
        cycles=_decisions_bench,
    )
    def test_decisions(self, condition: Condition, cycles: list[Cycle]) -> None:
        """Small inputs of either sign are resolved within the time limit, and
        the outputs reset to the supply in between; and the energy that a
        decision takes."""
        required = self.requirements
        expect_true(
            every(c.decision == (1 if c.input_difference > 0 else -1) for c in cycles),
            "correct_decisions",
        )
        expect(
            every(Quantity(value=c.decision_time, unit="s") for c in cycles),
            "decision_time",
        ).at_most(required.max_decision_time)
        # The first cycle starts from the initial operating point.
        expect(
            every(
                [Quantity(value=c.reset_level, unit="V") for c in cycles[1:]], start=1
            ),
            "reset_level",
        ).at_least(Quantity(value=0.95 * condition.vdd, unit="V"))
        # Each cycle after the first recharges the output that the decision
        # before pulled to ground, its load's C V from the supply, and the
        # comparator's own nodes besides: so a decision takes more than the
        # load's C V^2, a floor that checks the measurement's sign (a
        # window that misses a phase can still clear it: the load's is less
        # than a tenth of a decision's energy).
        energies = every(
            [Quantity(value=c.energy, unit="J") for c in cycles[1:]], start=1
        )
        load_cv2 = value_in(required.load, "F") * condition.vdd**2
        expect(energies, "energy").at_least(Quantity(value=load_cv2, unit="J"))
        expect(energies, "energy_budget").at_most(required.max_energy)

    def _activity(
        self, condition: Condition, sign: int, common_mode: float
    ) -> Activity:
        """Clocked without pause at its use's clock, deciding the smallest
        input, of `sign`, every cycle, at `common_mode` of the supply: the
        heaviest activity that its use sustains, a run of the same
        decision, as a conversion near a full scale makes, in which each
        decision discharges the same side's nodes and output, which each
        reset charges again from the supply. Its supply current is the
        larger at 0.8 of the supply, by a third to a half (README.md,
        "Electromigration"), but each end of the input range is declared,
        and each sign, as the layout isn't symmetric."""
        bench = self._bench(condition)
        smallest = value_in(self.requirements.smallest_input, "V")
        inputs = [sign * smallest] * _ACTIVITY_PERIODS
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
        near a full scale do: the inputs `_LARGE_INPUT` of the supply apart
        at the top of the input range, 0.6 and 1.0 of it. The smallest
        input's runs steer the latch, but hardly the input pair, whose
        sides discharge nearly alike until the latch regenerates; a large
        one sends the tail through one side from the clock's edge, faster,
        which on sky130A raises the RMS of the tail's wires, from 0.21 of
        their limit to 0.30. This end bounds the other: at half the supply,
        the inputs half of it apart, every wire carried no more than at
        this end or in the smallest input's runs (README.md,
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

    def _late_clkb_bench(self, condition: Condition) -> BenchUse[StrongArmBench]:
        required = self.requirements
        delay = value_in(required.clkb_delay_period_fraction, "1") * value_in(
            required.clock_period, "s"
        )
        common_mode = value_in(condition["common_mode"], "1") * condition.vdd
        return use(
            self._bench(condition, delay),
            StrongArmBench.cycles.call(self._sequence(), common_mode),
        )

    @spec(
        corners() * temperatures(-40, 125) * sweep("common_mode", *_COMMON_MODES),
        cycles=_late_clkb_bench,
    )
    def test_late_clkb(self, condition: Condition, cycles: list[Cycle]) -> None:
        """With clkb as late as the clock generator may make it, at both of
        its edges, small inputs of either sign in turn are still decided
        correctly. (The time limit is for the clocks' nominal timing.)"""
        expect_true(
            every(c.decision == (1 if c.input_difference > 0 else -1) for c in cycles),
            "correct_decisions_late_clkb",
        )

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

    def _systematic_offset_bench(
        self, condition: Condition
    ) -> BenchUse[StrongArmBench]:
        return use(
            self._bench(condition),
            StrongArmBench.decision_threshold.call(
                value_in(condition["common_mode"], "1") * condition.vdd
            ),
        )

    @spec(
        corners() * temperatures(-40, 27, 125) * sweep("common_mode", *_COMMON_MODES),
        bracket=_systematic_offset_bench,
    )
    def test_systematic_offset(
        self, condition: Condition, bracket: OffsetBracket
    ) -> None:
        """The deterministic decision threshold, with no Monte Carlo
        mismatch or gradient, over process, temperature and common mode.
        The full resolved bracket must lie within the regression guard;
        unresolved cycles widen it and may fail the precision guard.
        """
        limit = self.requirements.max_systematic_offset
        expect(Quantity(value=bracket.lower, unit="V"), "threshold_lower").at_least(
            Quantity(value=-value_in(limit, "V"), unit="V")
        )
        expect(Quantity(value=bracket.upper, unit="V"), "threshold_upper").at_most(
            limit
        )
        expect(
            Quantity(value=bracket.half_width, unit="V"), "threshold_half_width"
        ).at_most(_MAX_THRESHOLD_HALF_WIDTH)

    def _offset_bench(self, condition: Condition) -> BenchUse[StrongArmBench]:
        return use(
            self._bench(condition),
            StrongArmBench.offset.call(
                _OFFSET_COMMON_MODE * condition.vdd, span=0.06, steps=60
            ),
        )

    @spec(offsets=MonteCarlo(_offset_bench, samples=30))
    def test_offset(self, condition: Condition, offsets: Samples[float]) -> None:
        """Input-referred offset from device mismatch, over Monte Carlo
        samples at the nominal condition and a common mode of half the
        supply, where the comparator decides on a capacitor DAC's top plates.
        The offset grows with the common mode, beyond the limit at 0.8 of
        the supply; a preamplifier, which alone drives the inputs that high,
        divides it by its gain (see README.md)."""
        volts = [Quantity(value=offset, unit="V") for offset in offsets]
        expect(3 * sigma(volts), "offset_3sigma").at_most(
            self.requirements.max_offset_3sigma
        )
        expect(abs(mean(volts)), "offset_mean").at_most(
            self.requirements.max_mean_offset
        )

    def _gradient_bench(self, condition: Condition) -> BenchUse[StrongArmBench]:
        return use(
            self._bench(condition),
            StrongArmBench.regeneration_offset.call(
                _OFFSET_COMMON_MODE * condition.vdd
            ),
        )

    @spec(offsets=Gradients(_gradient_bench))
    def test_gradient(self, condition: Condition, offsets: Samples[float]) -> None:
        """Offset per unit of a linear gradient across the die, of threshold
        and of current factor, worst over its direction, NMOS and PMOS each
        with its own (see `per_gradient`), at a common mode of half the
        supply, as test_offset: what a cross-coupled quad of the input pair
        cancels, which Monte Carlo mismatch doesn't model. The offset is
        found from the regeneration's start, which resolves what a step
        search over decisions can't, within 10 mV of zero, past the 5 mV
        that test_offset allows the mean offset and the 3 mV that a
        gradient at the limit adds; further, it is an error rather than a
        figure (`regeneration_offset`). After layout, the plain pair of the
        parameter files gives 6.3 um and 10 uV per %/mm on gf180mcuD,
        4.7 um and 2.1 uV per %/mm on sky130A, a fortieth of the limits or
        less; the quad that the parameters offered for the rows-engine
        layout, on sky130A only, 0.09 to 0.10 um and 0.24 to 0.26 uV per
        %/mm, in twice the area (see README.md, "Gradients" and "Plain pair
        or quad")."""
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
