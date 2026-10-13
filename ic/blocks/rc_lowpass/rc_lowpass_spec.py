"""Specification of the RC low-pass filter."""

from __future__ import annotations

from ic.blocks.rc_lowpass.rc_lowpass_bench import RcLowpassBench
from ic.blocks.rc_lowpass.rc_lowpass_pb2 import RcLowpassParams
from ic.ledare.spec.conditions import Condition, corners, temperatures
from ic.ledare.spec.spec import Spec, expect, spec


class RcLowpassSpec(Spec):
    @spec(corners() * temperatures(-40, 27, 125))
    def test_cutoff(self, condition: Condition) -> None:
        assert isinstance(self.params, RcLowpassParams)
        target = self.params.target_cutoff.hertz
        bench = RcLowpassBench(self.dut, condition)
        cutoff = bench.cutoff_frequency(target / 100, target * 100)
        expect(cutoff, "cutoff", "Hz").within_relative(target, 0.15)
        gain = bench.passband_gain_db(target / 100)
        expect(gain, "passband_gain", "dB").within(0, 0.05)
