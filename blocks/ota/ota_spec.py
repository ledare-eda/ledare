"""Specification of the five-transistor OTA.

What a use requires, the load and the limits on the gain, the bandwidth,
the offsets, the output range, the supply current and the area, are the
requirements (`requirements/<pdk>.txtpb`), whose comments say where
each comes from.
"""

from __future__ import annotations

from blocks.ota.ota_bench import OtaBench
from blocks.ota.ota_pb2 import Loop, OtaParameters, OtaRequirements, TransferCurve
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic.schematic import Block
from ledare.spec.bench import BenchUse, use
from ledare.spec.conditions import Condition, corners, temperatures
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


class OtaSpec(
    Spec[OtaParameters, OtaRequirements],
    no_activity=(
        "biased at DC: an amplifier whose supply current is its bias, which "
        "its DC state carries"
    ),
    no_steering=(
        "a follower: its inputs are balanced but while it slews, both ways in "
        "turn, which on average puts its balanced current through each side, "
        "and no use states how often it slews"
    ),
):
    def _bench(self, condition: Condition) -> OtaBench:
        return OtaBench(
            self.dut,
            condition,
            value_in(self.parameters.bias_current, "A"),
            condition.vdd / 2,
            value_in(self.requirements.load, "F"),
        )

    @operating_point(typical=True)
    def follower(self, condition: Condition) -> Block:
        """The follower of half the supply that test_operating_point measures:
        where the symmetry test compares the drops in the wiring of the
        pair and the load."""
        return self._bench(condition).follower_testbench()

    @spec(
        corners() * temperatures(-40, 27, 125),
        dc_gain=(_bench, OtaBench.dc_gain.call()),
        loop=(_bench, OtaBench.loop.call()),
    )
    def test_frequency_response(
        self, condition: Condition, dc_gain: Quantity, loop: Loop
    ) -> None:
        """Open-loop gain, and the unity-gain frequency and phase margin of
        the loop, driving the load, as a follower of half the supply."""
        required = self.requirements
        # The gain, measured in V/V, is held to the requirement in dB, which
        # its report records.
        expect(dc_gain, "dc_gain").at_least(required.min_dc_gain)
        # The follower's own loop, as in use, whose output `inn`'s
        # capacitance loads, which the open-loop bench leaves out, as it
        # holds `inn`: the loop's unity-gain frequency is 2.4 to 7.0 % below
        # the bench's at the OTA's sizes, and 7.8 to 11.3 % below at
        # ota_fast's before layout.
        expect(loop.unity_gain_frequency, "unity_gain_frequency").at_least(
            required.min_unity_gain_frequency
        )
        expect(loop.phase_margin, "phase_margin").at_least(required.min_phase_margin)

    @spec(
        corners() * temperatures(-40, 27, 125),
        supply_current=(_bench, OtaBench.supply_current.call()),
        offset=(_bench, OtaBench.offset.call()),
    )
    def test_operating_point(
        self, condition: Condition, supply_current: Quantity, offset: Quantity
    ) -> None:
        """The supply current, and the offset without mismatch."""
        required = self.requirements
        bias = value_in(self.parameters.bias_current, "A")
        expected = Quantity(value=bias * (1 + self.parameters.tail_ratio), unit="A")
        expect(supply_current, "supply_current").within_relative(expected, 0.2)
        expect(supply_current, "supply_current_budget").at_most(
            required.max_supply_current
        )
        # The target in the tolerance's unit, as `within` holds them in one.
        expect(offset, "systematic_offset").within(
            Quantity(value=0, unit=required.max_systematic_offset.unit),
            required.max_systematic_offset,
        )

    def _swing_bench(self, condition: Condition) -> BenchUse[OtaBench]:
        """The bench's open-loop transfer curve about its common mode, half
        the supply."""
        # The input sweeps 200 mV either way, so that the output reaches
        # where the gain falls to half at the lowest gains that the OTA is
        # sized for, ota_fast's about 30 dB, in steps of 0.1 mV, 3 to 36 mV
        # of output at 30 to 51 dB.
        bench = self._bench(condition)
        return use(bench, bench.transfer_curve(span=0.2, step=0.0001))

    @spec(corners() * temperatures(-40, 27, 125), curve=_swing_bench)
    def test_output_swing(self, condition: Condition, curve: TransferCurve) -> None:
        """The output range over which the open-loop gain is at least half
        its peak."""
        vdd = condition.vdd
        required = self.requirements
        high = value_in(required.min_output_high_per_supply, "1")
        low = value_in(required.max_output_low_per_supply, "1")
        expect(curve.high, "output_high").at_least(Quantity(value=high * vdd, unit="V"))
        expect(curve.low, "output_low").at_most(Quantity(value=low * vdd, unit="V"))

    @spec()
    def test_area(self, condition: Condition) -> None:
        """The area of the layout that the layout generator draws."""
        expect(self.layout_size().area, "area").at_most(self.requirements.max_area)

    @spec(offsets=MonteCarlo((_bench, OtaBench.offset.call()), 50))
    def test_offset(self, condition: Condition, offsets: Samples[Quantity]) -> None:
        """Input-referred offset from device mismatch, over Monte Carlo
        samples at the nominal condition."""
        required = self.requirements
        expect(3 * sigma(offsets), "offset_3sigma").at_most(required.max_offset_3sigma)
        expect(abs(mean(offsets)), "offset_mean").at_most(
            required.max_systematic_offset
        )
