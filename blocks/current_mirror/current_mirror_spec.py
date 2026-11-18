"""Specification of the current mirror.

What a use requires, the limits on the ratio, its spread, the output's
current and the area, are the requirements
(`requirements/<pdk>.txtpb`), whose comments say where each comes
from. The input currents at which the tests measure the mirror are their
conditions, which stay here.
"""

from __future__ import annotations

from blocks.current_mirror.current_mirror_bench import CurrentMirrorBench
from blocks.current_mirror.current_mirror_pb2 import (
    CurrentMirrorParameters,
    CurrentMirrorRequirements,
)
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic.schematic import Block
from ledare.spec.bench import BenchUse, use
from ledare.spec.conditions import Condition, corners, sweep, temperatures
from ledare.spec.spec import (
    MonteCarlo,
    Samples,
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
        input_current = value_in(condition["iin"], "A")
        return use(
            self._bench(condition),
            CurrentMirrorBench.output_current.call(input_current, condition.vdd / 2),
        )

    @spec(
        corners()
        * temperatures(-40, 27, 125)
        * sweep(
            "iin",
            Quantity(value=_LOWEST_INPUT, unit="A"),
            Quantity(value=_HIGHEST_INPUT, unit="A"),
        ),
        output=_ratio_bench,
    )
    def test_ratio(self, condition: Condition, output: float) -> None:
        ratio = output / value_in(condition["iin"], "A")
        # A transfer of current, in A/A (proposals/done/units.md, "Levels").
        expect(Quantity(value=ratio, unit="A/A"), "current_ratio").within_relative(
            Quantity(value=self.parameters.ratio, unit="A/A"),
            value_in(self.requirements.max_ratio_error, "1"),
        )

    def _current_bench(self, condition: Condition) -> BenchUse[CurrentMirrorBench]:
        return use(
            self._bench(condition),
            CurrentMirrorBench.output_current.call(_HIGHEST_INPUT, condition.vdd / 2),
        )

    @spec(corners() * temperatures(-40, 27, 125), output=_current_bench)
    def test_current(self, condition: Condition, output: float) -> None:
        """The output's current at the highest input of test_ratio, with the
        output at half the supply."""
        expect(Quantity(value=output, unit="A"), "current_budget").at_most(
            self.requirements.max_output_current
        )

    @spec()
    def test_area(self, condition: Condition) -> None:
        """The area of the layout that the layout generator draws."""
        area = Quantity(value=self.layout_size().area, unit="m^2")
        expect(area, "area").at_most(self.requirements.max_area)

    def _mismatch_bench(self, condition: Condition) -> BenchUse[CurrentMirrorBench]:
        return use(
            self._bench(condition),
            CurrentMirrorBench.output_current.call(_TYPICAL_INPUT, condition.vdd / 2),
        )

    @spec(outputs=MonteCarlo(_mismatch_bench, samples=40))
    def test_mismatch(self, condition: Condition, outputs: Samples[float]) -> None:
        """The spread of the current ratio from device mismatch, over Monte
        Carlo samples at the nominal condition."""
        target = Quantity(value=self.parameters.ratio, unit="A/A")
        ratios = [
            Quantity(value=output / _TYPICAL_INPUT, unit="A/A") for output in outputs
        ]
        # The spread as a fraction of the target ratio.
        three_sigma = (3 * sigma(ratios) / target).stated("1")
        required = self.requirements
        expect(three_sigma, "ratio_3sigma").at_most(required.max_ratio_3sigma)
        expect(mean(ratios), "ratio_mean").within_relative(
            target, value_in(required.max_ratio_error, "1")
        )
