"""Specification of the StrongARM comparator."""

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
    BenchSamples,
    Gradients,
    MonteCarlo,
    Spec,
    expect,
    expect_true,
    gradient_sensitivity,
    spec,
)

# Clock period, and the longest allowed decision time for a 5 mV input, per
# PDK.
_CLOCK_PERIOD_S = {"sky130A": 2e-9, "gf180mcuD": 5e-9}
_MAX_DECISION_TIME_S = {"sky130A": 500e-12, "gf180mcuD": 1.5e-9}

_INPUT = 5e-3

# The energy that a decision may take from the supply and the clock's
# driver, in joules. The converter's READMEs give its clock, but no budget
# for its power. The limit is the most that a decision took when the limit
# was set, over the decision test's conditions, after layout, 0.403 pJ on
# sky130A (at sf, 125 C and a common mode of 0.8 of the supply) and
# 1.51 pJ on gf180mcuD (at ff, 125 C, 0.8), with a quarter more: a variant
# that decides sooner or with less offset from larger devices pays for
# their charge.
_MAX_ENERGY_J = {"sky130A": 1.25 * 0.403e-12, "gf180mcuD": 1.25 * 1.51e-12}

# In a SAR ADC, the capacitor array below the comparator joins its inputs
# at the cell's bottom edge, and the SAR logic above it joins its outputs
# at the top (see README.md, "Pins"): the comparator stands on the array's
# top edge, in its column, so it is no wider than the column (its
# requirements' max_width, from ic/blocks/cdac/requirements/sar_adc.bzl: 37.575
# um on sky130A, 57.58 um on gf180mcuD), which the array's spec holds the array
# to at least. No floorplan gives the comparator more room than that. The
# limit on its area is its cell's area when the limit was set, 9.89 x
# 15.65 um on sky130A and 13.46 x 19.10 um on gf180mcuD, with a quarter
# more: a search pays for the area that it adds, and a change of the rows
# engine that makes cells a little larger passes.
_MAX_AREA_M2 = {"sky130A": 1.25 * 155e-12, "gf180mcuD": 1.25 * 257e-12}

# The offset from mismatch, at 3 sigma, and the mean over the samples: an
# offset shifts every code of the ADC alike, and 30 mV is about half an LSB
# on sky130A (see README.md, "Spec").
_MAX_OFFSET_3SIGMA = 30e-3
_MAX_MEAN_OFFSET = 5e-3

# The experiment's largest bracket magnitude was 1.05 mV. A 1.5 mV
# regression guard leaves headroom, without claiming an application
# budget; the ADC's allocation, and the preamplifier's gain at high
# common mode, still need to justify a final limit. Near metastability
# SKY130 widened the half-bracket to 100 uV; 125 uV bounds measurement
# quality rather than quietly treating every scan as +/-12.5 uV.
_MAX_SYSTEMATIC_OFFSET_V = 1.5e-3
_MAX_THRESHOLD_HALF_WIDTH_V = 125e-6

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

# The clock's wiring coupling into each output, alike for both, so that it
# moves no offset (the clock is its own image) but kicks both outputs at
# every edge, as the clock swings the supply against them in reset and as
# they regenerate: a charge of this capacitance times the supply. A ceiling
# on it, a regression limit as the double tail's coupling ceilings are and
# not an allocation of a decision's time or energy, states that the
# picture keeps the clock from the outputs (strongarm_layout.TECHNIQUES):
# halfway between the adopted layout's coupling and the picture's without
# the clock kept from the outputs, 508.8 and 534.5 aF on gf180mcuD and 621.7
# and 726.7 aF on sky130A (README.md, "The clock kept from the outputs"),
# rounded down to 10 aF. The adopted layout may drift by 11 and 48 aF, 2.2
# and 7.8 %, before it fails. The four-track picture, which keeps the
# clock from the outputs too, fails it on gf180mcuD, at 542 aF.
_MAX_CLOCK_COUPLING_F = {"gf180mcuD": 520e-18, "sky130A": 670e-18}


class StrongArmSpec(Spec[StrongArmParameters, StrongArmRequirements]):
    def _bench(self, condition: Condition) -> StrongArmBench:
        return StrongArmBench(self.dut, condition, _CLOCK_PERIOD_S[self.pdk.name])

    # The input range is half the supply, where a capacitor DAC's top plates
    # hold the inputs, to 0.8 of it, which a preamplifier's outputs may reach.
    # The supply is held at its nominal value: at 0.9 of it, sky130A decides
    # too slowly, before and after layout (see README.md).
    def _decisions_bench(self, condition: Condition) -> BenchUse[StrongArmBench]:
        common_mode = condition["common_mode"] * condition.vdd
        sequence = [_INPUT, -_INPUT, _INPUT, -_INPUT]
        return use(
            self._bench(condition), StrongArmBench.cycles.call(sequence, common_mode)
        )

    @spec(
        corners() * temperatures(-40, 125) * sweep("common_mode", 0.5, 0.8),
        benches=(_decisions_bench,),
    )
    def test_decisions(self, condition: Condition, bench: StrongArmBench) -> None:
        """Small inputs of either sign are resolved within the time limit, and
        the outputs reset to the supply in between; and the energy that a
        decision takes."""
        common_mode = condition["common_mode"] * condition.vdd
        sequence = [_INPUT, -_INPUT, _INPUT, -_INPUT]
        cycles = bench.cycles(sequence, common_mode)
        expect_true(
            all(c.decision == (1 if c.input_difference > 0 else -1) for c in cycles),
            "correct_decisions",
        )
        expect(max(c.decision_time for c in cycles), "decision_time", "s").at_most(
            _MAX_DECISION_TIME_S[self.pdk.name]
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
        expect(max(energies), "energy_budget", "J").at_most(
            _MAX_ENERGY_J[self.pdk.name]
        )

    @spec()
    def test_coupling(self, condition: Condition) -> None:
        """The clock's wiring coupling into each output, alone rather than
        against the other's, which it moves alike."""
        for net in ("outp", "outn"):
            clock = self.coupling(net, difference=False)["clk"]
            expect(clock, f"{net}_clock_coupling", "F").at_most(
                _MAX_CLOCK_COUPLING_F[self.pdk.name]
            )

    @spec()
    def test_area(self, condition: Condition) -> None:
        """The width and area of the layout that the layout generator
        draws."""
        size = self.layout_size()
        expect(size.width, "width", "m").at_most(
            units.length_m(self.requirements.max_width)
        )
        expect(size.area, "area", "m^2").at_most(_MAX_AREA_M2[self.pdk.name])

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
        corners() * temperatures(-40, 27, 125) * sweep("common_mode", 0.5, 0.8),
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
        expect(bracket.lower, "threshold_lower", "V").at_least(
            -_MAX_SYSTEMATIC_OFFSET_V
        )
        expect(bracket.upper, "threshold_upper", "V").at_most(_MAX_SYSTEMATIC_OFFSET_V)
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
        expect(3 * float(np.std(offsets, ddof=1)), "offset_3sigma", "V").at_most(
            _MAX_OFFSET_3SIGMA
        )
        expect(abs(float(np.mean(offsets))), "offset_mean", "V").at_most(
            _MAX_MEAN_OFFSET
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
        less; the quad that the parameters offer, on sky130A only, 0.09 to
        0.10 um and 0.24 to 0.26 uV per %/mm, in twice the area (see
        README.md, "Gradients" and "Plain pair or quad")."""
        gradient = gradient_sensitivity(
            [self.measure_gradient(bench.condition, bench) for bench in values]
        )
        budget = _GRADIENT_SHARE * _MAX_OFFSET_3SIGMA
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
