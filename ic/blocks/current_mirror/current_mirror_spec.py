"""Specification of the current mirror."""

from __future__ import annotations

from ic.blocks.current_mirror.current_mirror_bench import CurrentMirrorBench
from ic.blocks.current_mirror.current_mirror_pb2 import CurrentMirrorParams
from ic.ledare.spec.conditions import Condition, corners, sweep, temperatures
from ic.ledare.spec.spec import Spec, expect, spec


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
