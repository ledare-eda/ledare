"""Specification of the current mirror."""

from __future__ import annotations

import numpy as np

from ic.blocks.current_mirror.current_mirror_bench import CurrentMirrorBench
from ic.blocks.current_mirror.current_mirror_pb2 import CurrentMirrorParams
from ic.ledare.spec.conditions import Condition, corners, sweep, temperatures
from ic.ledare.spec.spec import Spec, evaluate, expect, spec


class CurrentMirrorSpec(Spec):
    @spec(corners() * temperatures(-40, 27, 125) * sweep("iin", 5e-6, 20e-6))
    def test_ratio(self, condition: Condition) -> None:
        assert isinstance(self.params, CurrentMirrorParams)
        input_current = condition["iin"]
        output = CurrentMirrorBench(self.dut, condition).output_current(
            input_current, condition.vdd / 2
        )
        ratio = output / input_current
        expect(ratio, "current_ratio").within_relative(self.params.ratio or 1, 0.1)

    @spec()
    def test_mismatch(self, condition: Condition) -> None:
        """The spread of the current ratio from device mismatch, over Monte
        Carlo samples at the nominal condition."""
        assert isinstance(self.params, CurrentMirrorParams)
        input_current = 10e-6
        target = self.params.ratio or 1

        def ratio(sample: Condition) -> float:
            bench = CurrentMirrorBench(self.dut, sample)
            output = bench.output_current(input_current, sample.vdd / 2)
            return output / input_current

        ratios = np.array(evaluate(ratio, condition.monte_carlo(40)))
        three_sigma = 3 * float(np.std(ratios, ddof=1)) / target
        expect(three_sigma, "ratio_3sigma").at_most(0.15)
        expect(float(np.mean(ratios)), "ratio_mean").within_relative(target, 0.1)
