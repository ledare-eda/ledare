"""Specification of the current mirror."""

from __future__ import annotations

import numpy as np

from ic.blocks.current_mirror.current_mirror_bench import CurrentMirrorBench
from ic.blocks.current_mirror.current_mirror_pb2 import CurrentMirrorParams
from ic.ledare.schematic.schematic import Block
from ic.ledare.spec.bench import BenchUse, use
from ic.ledare.spec.conditions import Condition, corners, sweep, temperatures
from ic.ledare.spec.spec import BenchSamples, MonteCarlo, Spec, expect, spec

# The input current at which test_mismatch simulates the mirror, in amperes.
_TYPICAL_INPUT = 10e-6

# The lowest and highest input currents of test_ratio's sweep, in amperes.
_LOWEST_INPUT = 5e-6
_HIGHEST_INPUT = 20e-6

# The mirror has no supply: what it costs is its output's current, `ratio`
# times its input's, which the output's load draws from its supply. No use
# gives it a budget. The limit is the most that the output sank at the
# highest input when the limit was set, over corners and temperatures,
# before and after layout, 40.6 uA on sky130A and 40.9 uA on gf180mcuD,
# with a quarter more: a variant with a larger ratio, whose ratio spreads
# less relative to its target, pays for its current.
_MAX_OUTPUT_CURRENT = {"sky130A": 1.25 * 40.6e-6, "gf180mcuD": 1.25 * 40.9e-6}

# No use gives the mirror room. The limit is its cell's area when the
# limit was set, 8.18 x 4.48 um on sky130A and 9.94 x 5.27 um on
# gf180mcuD, with a quarter more: a search pays for the area that it adds,
# and a change of the rows engine that makes cells a little larger passes.
_MAX_AREA_M2 = {"sky130A": 1.25 * 36.6e-12, "gf180mcuD": 1.25 * 52.4e-12}


class CurrentMirrorSpec(Spec[CurrentMirrorParams]):
    def _bench(self, condition: Condition) -> CurrentMirrorBench:
        return CurrentMirrorBench(self.dut, condition)

    def operating_point(self, condition: Condition) -> Block:
        """10 uA in and the output at half the supply, as test_mismatch
        simulates the mirror: where the symmetry test compares the drops
        in M1's and M2's wiring."""
        bench = CurrentMirrorBench(self.dut, condition)
        return bench.testbench(_TYPICAL_INPUT, condition.vdd / 2)

    def _ratio_bench(self, condition: Condition) -> BenchUse[CurrentMirrorBench]:
        input_current = condition["iin"]
        return use(
            self._bench(condition),
            CurrentMirrorBench.output_current.call(input_current, condition.vdd / 2),
        )

    @spec(
        corners()
        * temperatures(-40, 27, 125)
        * sweep("iin", _LOWEST_INPUT, _HIGHEST_INPUT),
        benches=(_ratio_bench,),
    )
    def test_ratio(self, condition: Condition, bench: CurrentMirrorBench) -> None:
        input_current = condition["iin"]
        output = bench.output_current(input_current, condition.vdd / 2)
        ratio = output / input_current
        expect(ratio, "current_ratio").within_relative(self.params.ratio, 0.1)

    def _current_bench(self, condition: Condition) -> BenchUse[CurrentMirrorBench]:
        return use(
            self._bench(condition),
            CurrentMirrorBench.output_current.call(_HIGHEST_INPUT, condition.vdd / 2),
        )

    @spec(corners() * temperatures(-40, 27, 125), benches=(_current_bench,))
    def test_current(self, condition: Condition, bench: CurrentMirrorBench) -> None:
        """The output's current at the highest input of test_ratio, with the
        output at half the supply."""
        output = bench.output_current(_HIGHEST_INPUT, condition.vdd / 2)
        expect(output, "current_budget", "A").at_most(
            _MAX_OUTPUT_CURRENT[self.pdk.name]
        )

    @spec()
    def test_area(self, condition: Condition) -> None:
        """The area of the layout that the layout generator draws."""
        expect(self.layout_size().area, "area", "m^2").at_most(
            _MAX_AREA_M2[self.pdk.name]
        )

    def _mismatch_bench(self, condition: Condition) -> BenchUse[CurrentMirrorBench]:
        return use(
            self._bench(condition),
            CurrentMirrorBench.output_current.call(_TYPICAL_INPUT, condition.vdd / 2),
        )

    @spec(benches=(MonteCarlo(_mismatch_bench, samples=40),))
    def test_mismatch(
        self, condition: Condition, samples: BenchSamples[CurrentMirrorBench]
    ) -> None:
        """The spread of the current ratio from device mismatch, over Monte
        Carlo samples at the nominal condition."""
        target = self.params.ratio

        ratios = np.array(
            [
                bench.output_current(_TYPICAL_INPUT, bench.condition.vdd / 2)
                / _TYPICAL_INPUT
                for bench in samples
            ]
        )
        three_sigma = 3 * float(np.std(ratios, ddof=1)) / target
        expect(three_sigma, "ratio_3sigma").at_most(0.15)
        expect(float(np.mean(ratios)), "ratio_mean").within_relative(target, 0.1)
