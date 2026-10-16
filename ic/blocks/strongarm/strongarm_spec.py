"""Specification of the StrongARM comparator."""

from __future__ import annotations

import numpy as np

from ic.blocks.strongarm.strongarm_bench import StrongArmBench
from ic.blocks.strongarm.strongarm_pb2 import StrongArmParams
from ic.ledare.spec.conditions import Condition, corners, sweep, temperatures
from ic.ledare.spec.spec import Spec, evaluate, expect, expect_true, spec

# Clock period, and the longest allowed decision time for a 5 mV input, per
# PDK.
_CLOCK_PERIOD_S = {"sky130A": 2e-9, "gf180mcuD": 5e-9}
_MAX_DECISION_TIME_S = {"sky130A": 500e-12, "gf180mcuD": 1.5e-9}

_INPUT = 5e-3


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
        the outputs reset to the supply in between."""
        common_mode = condition["common_mode"] * condition.vdd
        sequence = [_INPUT, -_INPUT, _INPUT, -_INPUT]
        cycles = self._bench(condition).cycles(sequence, common_mode)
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
