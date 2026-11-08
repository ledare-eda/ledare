"""Specification of the StrongARM comparator.

What a use requires, what the SAR ADC states about its comparator (the
clock, the load, the smallest input, the time to decide it and the
offset) and where its chip runs for its lifetime, how late clkb may be,
and the limits on the energy, the area and the offset without mismatch,
are the requirements (`requirements/<pdk>.txtpb`, and `SAR_ADC` in
`ic/blocks/cdac/requirements/sar_adc.bzl`), whose comments say where
each comes from.
"""

from __future__ import annotations

import numpy as np

from ic.blocks import process
from ic.blocks.strongarm.strongarm_bench import StrongArmBench
from ic.blocks.strongarm.strongarm_pb2 import (
    StrongArmParameters,
    StrongArmRequirements,
)
from ic.ledare import units
from ic.ledare.spec.bench import BenchUse, use
from ic.ledare.spec.conditions import Condition, corners, sweep, temperatures
from ic.ledare.spec.spec import (
    Activity,
    BenchSamples,
    Gradients,
    MonteCarlo,
    Spec,
    activity,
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
_MAX_THRESHOLD_HALF_WIDTH_V = 150e-6

# The common mode at which test_offset and test_gradient measure the
# offset, as a fraction of the supply: where a capacitor DAC's top plates
# hold the inputs.
_OFFSET_COMMON_MODE = 0.5

# The offset that each of the gradients across the die that the specs
# assume (ic/blocks/process.py) may cause: a tenth of the budget for the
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
            self.requirements.clock_period.seconds,
            load_farads=self.requirements.load.farads,
            clkb_delay_s=clkb_delay_s,
        )

    def _sequence(self) -> list[float]:
        """The smallest input, alternately positive and negative."""
        smallest = self.requirements.smallest_input.volts
        return [smallest, -smallest, smallest, -smallest]

    # The input range is half the supply, where a capacitor DAC's top plates
    # hold the inputs, to 0.8 of it, which a preamplifier's outputs may reach.
    # The supply is held at its nominal value: at 0.9 of it, sky130A decides
    # too slowly, before and after layout (see README.md).
    def _decisions_bench(self, condition: Condition) -> BenchUse[StrongArmBench]:
        common_mode = condition["common_mode"] * condition.vdd
        return use(
            self._bench(condition),
            StrongArmBench.cycles.call(self._sequence(), common_mode),
        )

    @spec(
        corners() * temperatures(-40, 125) * sweep("common_mode", *_INPUT_RANGE),
        benches=(_decisions_bench,),
    )
    def test_decisions(self, condition: Condition, bench: StrongArmBench) -> None:
        """Small inputs of either sign are resolved within the time limit, and
        the outputs reset to the supply in between; and the energy that a
        decision takes."""
        required = self.requirements
        common_mode = condition["common_mode"] * condition.vdd
        cycles = bench.cycles(self._sequence(), common_mode)
        expect_true(
            all(c.decision == (1 if c.input_difference > 0 else -1) for c in cycles),
            "correct_decisions",
        )
        expect(max(c.decision_time for c in cycles), "decision_time", "s").at_most(
            required.max_decision_time.seconds
        )
        # The first cycle starts from the initial operating point.
        expect(min(c.reset_level for c in cycles[1:]), "reset_level", "V").at_least(
            0.95 * condition.vdd
        )
        # Each cycle after the first recharges the output that the decision
        # before pulled to ground, its load's C V from the supply, and the
        # comparator's own nodes besides: so a decision takes more than the
        # load's C V^2, a floor that checks the measurement's sign (a
        # window that misses a phase can still clear it: the load's is less
        # than a tenth of a decision's energy).
        energies = [c.energy for c in cycles[1:]]
        expect(min(energies), "energy", "J").at_least(bench.load * condition.vdd**2)
        expect(max(energies), "energy_budget", "J").at_most(required.max_energy.joules)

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
        inputs = [sign * self.requirements.smallest_input.volts] * _ACTIVITY_PERIODS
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
        delay = required.clkb_delay_period_fraction * required.clock_period.seconds
        common_mode = condition["common_mode"] * condition.vdd
        return use(
            self._bench(condition, delay),
            StrongArmBench.cycles.call(self._sequence(), common_mode),
        )

    @spec(
        corners() * temperatures(-40, 125) * sweep("common_mode", *_INPUT_RANGE),
        benches=(_late_clkb_bench,),
    )
    def test_late_clkb(self, condition: Condition, bench: StrongArmBench) -> None:
        """With clkb as late as the clock generator may make it, at both of
        its edges, small inputs of either sign in turn are still decided
        correctly. (The time limit is for the clocks' nominal timing.)"""
        common_mode = condition["common_mode"] * condition.vdd
        cycles = bench.cycles(self._sequence(), common_mode)
        expect_true(
            all(c.decision == (1 if c.input_difference > 0 else -1) for c in cycles),
            "correct_decisions_late_clkb",
        )

    @spec()
    def test_area(self, condition: Condition) -> None:
        """The width and area of the layout that the layout generator
        draws."""
        size = self.layout_size()
        expect(size.width, "width", "m").at_most(
            units.length_m(self.requirements.max_width)
        )
        expect(size.area, "area", "m^2").at_most(
            self.requirements.max_area.square_meters
        )

    def _systematic_offset_bench(
        self, condition: Condition
    ) -> BenchUse[StrongArmBench]:
        return use(
            self._bench(condition),
            StrongArmBench.decision_threshold.call(
                condition["common_mode"] * condition.vdd
            ),
        )

    @spec(
        corners() * temperatures(-40, 27, 125) * sweep("common_mode", *_INPUT_RANGE),
        benches=(_systematic_offset_bench,),
    )
    def test_systematic_offset(
        self, condition: Condition, bench: StrongArmBench
    ) -> None:
        """The deterministic decision threshold, with no Monte Carlo
        mismatch or gradient, over process, temperature and common mode.
        The full resolved bracket must lie within the regression guard;
        unresolved cycles widen it and may fail the precision guard.
        """
        bracket = bench.decision_threshold(condition["common_mode"] * condition.vdd)
        limit = self.requirements.max_systematic_offset.volts
        expect(bracket.lower, "threshold_lower", "V").at_least(-limit)
        expect(bracket.upper, "threshold_upper", "V").at_most(limit)
        expect(bracket.half_width, "threshold_half_width", "V").at_most(
            _MAX_THRESHOLD_HALF_WIDTH_V
        )

    def _offset_bench(self, condition: Condition) -> BenchUse[StrongArmBench]:
        return use(
            self._bench(condition),
            StrongArmBench.offset.call(
                _OFFSET_COMMON_MODE * condition.vdd, span=0.06, steps=60
            ),
        )

    @spec(benches=(MonteCarlo(_offset_bench, samples=30),))
    def test_offset(
        self, condition: Condition, samples: BenchSamples[StrongArmBench]
    ) -> None:
        """Input-referred offset from device mismatch, over Monte Carlo
        samples at the nominal condition and a common mode of half the
        supply, where the comparator decides on a capacitor DAC's top plates.
        The offset grows with the common mode, beyond the limit at 0.8 of
        the supply; a preamplifier, which alone drives the inputs that high,
        divides it by its gain (see README.md)."""

        offsets = np.array(
            [
                bench.offset(
                    _OFFSET_COMMON_MODE * bench.condition.vdd, span=0.06, steps=60
                )
                for bench in samples
            ]
        )
        expect(3 * sigma(offsets), "offset_3sigma", "V").at_most(
            self.requirements.max_offset_3sigma.volts
        )
        expect(abs(mean(offsets)), "offset_mean", "V").at_most(
            self.requirements.max_mean_offset.volts
        )

    def _gradient_bench(self, condition: Condition) -> BenchUse[StrongArmBench]:
        return use(
            self._bench(condition),
            StrongArmBench.regeneration_offset.call(
                _OFFSET_COMMON_MODE * condition.vdd
            ),
        )

    def measure_gradient(self, condition: Condition, bench: StrongArmBench) -> float:
        return bench.regeneration_offset(_OFFSET_COMMON_MODE * condition.vdd)

    @spec(benches=(Gradients(_gradient_bench),))
    def test_gradient(
        self, condition: Condition, values: BenchSamples[StrongArmBench]
    ) -> None:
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
            [self.measure_gradient(bench.condition, bench) for bench in values]
        )
        budget = _GRADIENT_SHARE * self.requirements.max_offset_3sigma.volts
        expect(gradient.threshold.worst, "offset_per_threshold_gradient", "m").at_most(
            budget / process.THRESHOLD_GRADIENT_V_PER_M[self.pdk.name]
        )
        expect(
            gradient.current_factor.worst,
            "offset_per_current_factor_gradient",
            "V/(%/mm)",
        ).at_most(
            budget / process.CURRENT_FACTOR_GRADIENT_PERCENT_PER_MM[self.pdk.name]
        )
