"""Specification of the buffer."""

from __future__ import annotations

from ic.blocks.buffer.buffer_bench import BufferBench
from ic.blocks.buffer.buffer_pb2 import BufferParams
from ic.ledare.spec.conditions import Condition, corners, supplies, temperatures
from ic.ledare.spec.spec import Spec, expect, spec

_LOAD_F = 100e-15
# Longest allowed delay driving the load, rising or falling, per PDK.
_MAX_DELAY_S = {"sky130A": 400e-12, "gf180mcuD": 500e-12}


class BufferSpec(Spec[BufferParams]):
    @spec(corners() * temperatures(-40, 125) * supplies(0.9, 1.1))
    def test_static_levels(self, condition: Condition) -> None:
        curve = BufferBench(self.dut, condition).transfer_curve()
        vdd = condition.vdd
        expect(curve.low, "output_low", "V").at_most(0.05 * vdd)
        expect(curve.high, "output_high", "V").at_least(0.95 * vdd)
        expect(curve.threshold, "switching_threshold", "V").between(
            0.35 * vdd, 0.65 * vdd
        )
        expect(curve.gain, "peak_gain").at_least(20)

    @spec(corners())
    def test_delay(self, condition: Condition) -> None:
        delays = BufferBench(self.dut, condition).delays(_LOAD_F)
        limit = _MAX_DELAY_S[self.pdk.name]
        expect(delays.rising, "rising_delay_100ff", "s").at_most(limit)
        expect(delays.falling, "falling_delay_100ff", "s").at_most(limit)
