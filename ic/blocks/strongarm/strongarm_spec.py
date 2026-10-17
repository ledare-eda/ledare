"""Specification of the StrongARM comparator."""

from __future__ import annotations

import numpy as np

from ic.blocks.cdac.sar_adc import COLUMN_WIDTH_M
from ic.blocks.strongarm.strongarm_bench import StrongArmBench
from ic.blocks.strongarm.strongarm_pb2 import StrongArmParams
from ic.ledare.spec.conditions import Condition, corners, sweep, temperatures
from ic.ledare.spec.spec import Spec, evaluate, expect, expect_true, spec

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
# top edge, in its column, so it is no wider than the column
# (ic/blocks/cdac/sar_adc.py: 37.575 um on sky130A, 57.58 um on gf180mcuD),
# which the array's spec holds the array to at least. No floorplan gives
# the comparator more room than that. The limit on its area is its cell's
# area when the limit was set, 9.89 x 15.65 um on sky130A and 13.46 x
# 19.10 um on gf180mcuD, with a quarter more: a search pays for the area
# that it adds, and a change of the rows engine that makes cells a little
# larger passes.
_MAX_AREA_M2 = {"sky130A": 1.25 * 155e-12, "gf180mcuD": 1.25 * 257e-12}


class StrongArmSpec(Spec[StrongArmParams]):
    def _bench(self, condition: Condition) -> StrongArmBench:
        return StrongArmBench(self.dut, condition, _CLOCK_PERIOD_S[self.pdk.name])

    # The input range is half the supply, where a capacitor DAC's top plates
    # hold the inputs, to 0.8 of it, which a preamplifier's outputs may reach.
    # The supply is held at its nominal value: at 0.9 of it, sky130A decides
    # too slowly, before and after layout (see README.md).
    @spec(corners() * temperatures(-40, 125) * sweep("common_mode", 0.5, 0.8))
    def test_decisions(self, condition: Condition) -> None:
        """Small inputs of either sign are resolved within the time limit, and
        the outputs reset to the supply in between; and the energy that a
        decision takes."""
        common_mode = condition["common_mode"] * condition.vdd
        sequence = [_INPUT, -_INPUT, _INPUT, -_INPUT]
        bench = self._bench(condition)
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
    def test_area(self, condition: Condition) -> None:
        """The width and area of the layout that the layout generator
        draws."""
        size = self.layout_size()
        expect(size.width, "width", "m").at_most(COLUMN_WIDTH_M[self.pdk.name])
        expect(size.area, "area", "m^2").at_most(_MAX_AREA_M2[self.pdk.name])

    @spec()
    def test_offset(self, condition: Condition) -> None:
        """Input-referred offset from device mismatch, over Monte Carlo
        samples at the nominal condition and a common mode of half the
        supply, where the comparator decides on a capacitor DAC's top plates.
        The offset grows with the common mode, beyond the limit at 0.8 of
        the supply; a preamplifier, which alone drives the inputs that high,
        divides it by its gain (see README.md)."""
        common_mode = 0.5 * condition.vdd

        def offset(sample: Condition) -> float:
            return self._bench(sample).offset(common_mode, span=60e-3, steps=60)

        offsets = np.array(evaluate(offset, condition.monte_carlo(30)))
        expect(3 * float(np.std(offsets, ddof=1)), "offset_3sigma", "V").at_most(30e-3)
        expect(abs(float(np.mean(offsets))), "offset_mean", "V").at_most(5e-3)
