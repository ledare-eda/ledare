"""Specification of the inverter."""

from __future__ import annotations

from ic.blocks.inverter.inverter_bench import InverterBench
from ic.blocks.inverter.inverter_pb2 import InverterParams
from ic.ledare.spec.conditions import Condition, corners, supplies, temperatures
from ic.ledare.spec.spec import Spec, expect, spec

# Longest allowed delay driving 10 fF, per PDK.
_MAX_DELAY_S = {"sky130A": 100e-12, "gf180mcuD": 400e-12}


class InverterSpec(Spec[InverterParams]):
    @spec(corners() * temperatures(-40, 125) * supplies(0.9, 1.1))
    def test_static_levels(self, condition: Condition) -> None:
        curve = InverterBench(self.dut, condition).transfer_curve()
        vdd = condition.vdd
        expect(curve.high, "output_high", "V").at_least(0.95 * vdd)
        expect(curve.low, "output_low", "V").at_most(0.05 * vdd)
        expect(curve.threshold, "switching_threshold", "V").between(
            0.35 * vdd, 0.65 * vdd
        )
        expect(curve.gain, "peak_gain").at_least(5)

    @spec(corners())
    def test_delay(self, condition: Condition) -> None:
        delay = InverterBench(self.dut, condition).propagation_delay(10e-15)
        expect(delay, "delay_10ff", "s").at_most(_MAX_DELAY_S[self.pdk.name])
