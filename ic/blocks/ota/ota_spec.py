"""Specification of the five-transistor OTA.

What a use requires, the load and the limits on the gain, the bandwidth,
the offsets, the output range, the supply current and the area, are the
requirements (`requirements/<pdk>.txtpb`), whose comments say where
each comes from.
"""

from __future__ import annotations

from ic.blocks.ota.ota_bench import OtaBench
from ic.blocks.ota.ota_pb2 import Loop, OtaParameters, OtaRequirements, TransferCurve
from ic.ledare.schematic.schematic import Block
from ic.ledare.spec.conditions import Condition, corners, temperatures
from ic.ledare.spec.spec import (
    MonteCarlo,
    Samples,
    Spec,
    expect,
    mean,
    operating_point,
    sigma,
    spec,
)
from ic.ledare.units_pb2 import Current, Voltage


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
            self.parameters.bias_current.amperes,
            condition.vdd / 2,
            self.requirements.load.farads,
        )

    @operating_point(typical=True)
    def follower(self, condition: Condition) -> Block:
        """The follower of half the supply that test_operating_point measures:
        where the symmetry test compares the drops in the wiring of the
        pair and the load."""
        return self._bench(condition).follower_testbench()

    @spec(
        corners() * temperatures(-40, 27, 125),
        dc_gain_db=(_bench, OtaBench.dc_gain_db.call()),
        loop=(_bench, OtaBench.loop.call()),
    )
    def test_frequency_response(
        self, condition: Condition, dc_gain_db: float, loop: Loop
    ) -> None:
        """Open-loop gain, and the unity-gain frequency and phase margin of
        the loop, driving the load, as a follower of half the supply."""
        required = self.requirements
        expect(dc_gain_db, "dc_gain", "dB").at_least(required.min_dc_gain_db)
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
        self, condition: Condition, supply_current: Current, offset: Voltage
    ) -> None:
        """The supply current, and the offset without mismatch."""
        required = self.requirements
        bias = self.parameters.bias_current.amperes
        expected = Current(amperes=bias * (1 + self.parameters.tail_ratio))
        expect(supply_current, "supply_current").within_relative(expected, 0.2)
        expect(supply_current, "supply_current_budget").at_most(
            required.max_supply_current
        )
        expect(offset, "systematic_offset").within(
            Voltage(volts=0), required.max_systematic_offset
        )

    @spec(
        corners() * temperatures(-40, 27, 125),
        curve=(_bench, OtaBench.transfer_curve.call(span=0.2, step=0.0001)),
    )
    def test_output_swing(self, condition: Condition, curve: TransferCurve) -> None:
        """The output range over which the open-loop gain is at least half
        its peak."""
        # The input sweeps 200 mV either way, so that the output reaches
        # where the gain falls to half at the lowest gains that the OTA is
        # sized for, ota_fast's about 30 dB, in steps of 0.1 mV, 3 to 36 mV
        # of output at 30 to 51 dB.
        vdd = condition.vdd
        required = self.requirements
        expect(curve.high, "output_high").at_least(
            Voltage(volts=required.min_output_high_per_supply * vdd)
        )
        expect(curve.low, "output_low").at_most(
            Voltage(volts=required.max_output_low_per_supply * vdd)
        )

    @spec()
    def test_area(self, condition: Condition) -> None:
        """The area of the layout that the layout generator draws."""
        expect(self.layout_size().area, "area", "m^2").at_most(
            self.requirements.max_area
        )

    @spec(offsets=MonteCarlo((_bench, OtaBench.offset.call()), 50))
    def test_offset(self, condition: Condition, offsets: Samples[Voltage]) -> None:
        """Input-referred offset from device mismatch, over Monte Carlo
        samples at the nominal condition."""
        required = self.requirements
        volts = [offset.volts for offset in offsets]
        expect(3 * sigma(volts), "offset_3sigma", "V").at_most(
            required.max_offset_3sigma
        )
        expect(abs(mean(volts)), "offset_mean", "V").at_most(
            required.max_systematic_offset
        )
