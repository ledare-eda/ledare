"""Specification of the current mirror.

What a use requires, the limits on the ratio, its spread, the output's
current and the area, are the requirements
(`requirements/<pdk>.textproto`), whose comments say where each comes
from. The input currents at which the tests measure the mirror are their
conditions, which stay here.
"""

from __future__ import annotations

import numpy as np

from ic.blocks.current_mirror.current_mirror_bench import CurrentMirrorBench
from ic.blocks.current_mirror.current_mirror_pb2 import (
    CurrentMirrorParameters,
    CurrentMirrorRequirements,
)
from ic.ledare.schematic.schematic import Block
from ic.ledare.spec.bench import BenchUse, use
from ic.ledare.spec.conditions import Condition, corners, sweep, temperatures
from ic.ledare.spec.spec import (
    BenchSamples,
    MonteCarlo,
    Spec,
    expect,
    mean,
    operating_point,
    sigma,
    spec,
)

# The input currents at which the tests measure the mirror are conditions
# of the tests, as their corners and temperatures are: the sweep is
# declared with test_ratio when the class is defined, before there are
# requirements, so the currents are constants here.

# The input current at which test_mismatch simulates the mirror, in amperes.
_TYPICAL_INPUT = 10e-6

# The lowest and highest input currents of test_ratio's sweep, in amperes.
_LOWEST_INPUT = 5e-6
_HIGHEST_INPUT = 20e-6


class CurrentMirrorSpec(
    Spec[CurrentMirrorParameters, CurrentMirrorRequirements],
    no_activity="biased at DC: a current mirror, whose DC state carries its current",
):
    def _bench(self, condition: Condition) -> CurrentMirrorBench:
        return CurrentMirrorBench(self.dut, condition)

    @operating_point(typical=True)
    def typical_input(self, condition: Condition) -> Block:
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
        expect(ratio, "current_ratio").within_relative(
            self.parameters.ratio, self.requirements.max_ratio_error
        )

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
            self.requirements.max_output_current.amperes
        )

    @spec()
    def test_area(self, condition: Condition) -> None:
        """The area of the layout that the layout generator draws."""
        expect(self.layout_size().area, "area", "m^2").at_most(
            self.requirements.max_area.square_meters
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
        target = self.parameters.ratio

        ratios = np.array(
            [
                bench.output_current(_TYPICAL_INPUT, bench.condition.vdd / 2)
                / _TYPICAL_INPUT
                for bench in samples
            ]
        )
        three_sigma = 3 * sigma(ratios) / target
        required = self.requirements
        expect(three_sigma, "ratio_3sigma").at_most(required.max_ratio_3sigma)
        expect(mean(ratios), "ratio_mean").within_relative(
            target, required.max_ratio_error
        )
