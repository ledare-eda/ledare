"""Specification of the five-transistor OTA.

What a use requires, the load and the limits on the gain, the bandwidth,
the offsets, the output range, the supply current and the area, are the
requirements (`requirements/<pdk>.textproto`), whose comments say where
each comes from.
"""

from __future__ import annotations

import numpy as np

from ic.blocks.ota.ota_bench import OtaBench
from ic.blocks.ota.ota_pb2 import OtaParameters, OtaRequirements
from ic.ledare.schematic.schematic import Block
from ic.ledare.spec.conditions import Condition, corners, temperatures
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
        benches=((_bench, OtaBench.follower.call(), OtaBench.loop.call()),),
    )
    def test_frequency_response(self, condition: Condition, bench: OtaBench) -> None:
        """Open-loop gain, and the unity-gain frequency and phase margin of
        the loop, driving the load, as a follower of half the supply."""
        required = self.requirements
        expect(bench.follower().dc_gain_db, "dc_gain", "dB").at_least(
            required.min_dc_gain_db
        )
        # The follower's own loop, as in use, whose output `inn`'s
        # capacitance loads, which the open-loop bench leaves out, as it
        # holds `inn`: the loop's unity-gain frequency is 2.4 to 7.0 % below
        # the bench's at the OTA's sizes, and 7.8 to 11.3 % below at
        # ota_fast's before layout.
        loop = bench.loop()
        expect(loop.unity_gain_hz, "unity_gain_frequency", "Hz").at_least(
            required.min_unity_gain_frequency.hertz
        )
        expect(loop.phase_margin_deg, "phase_margin", "deg").at_least(
            required.min_phase_margin.degrees
        )

    @spec(
        corners() * temperatures(-40, 27, 125),
        benches=((_bench, OtaBench.follower.call()),),
    )
    def test_operating_point(self, condition: Condition, bench: OtaBench) -> None:
        """The supply current, and the offset without mismatch."""
        follower = bench.follower()
        required = self.requirements
        bias = self.parameters.bias_current.amperes
        expected = bias * (1 + self.parameters.tail_ratio)
        expect(follower.supply_current, "supply_current", "A").within_relative(
            expected, 0.2
        )
        expect(follower.supply_current, "supply_current_budget", "A").at_most(
            required.max_supply_current.amperes
        )
        expect(follower.offset, "systematic_offset", "V").within(
            0, required.max_systematic_offset.volts
        )

    @spec(
        corners() * temperatures(-40, 27, 125),
        benches=((_bench, OtaBench.transfer_curve.call(span=0.2, step=0.0001)),),
    )
    def test_output_swing(self, condition: Condition, bench: OtaBench) -> None:
        """The output range over which the open-loop gain is at least half
        its peak."""
        # The input sweeps 200 mV either way, so that the output reaches
        # where the gain falls to half at the lowest gains that the OTA is
        # sized for, ota_fast's about 30 dB, in steps of 0.1 mV, 3 to 36 mV
        # of output at 30 to 51 dB.
        curve = bench.transfer_curve(span=0.2, step=0.0001)
        vdd = condition.vdd
        required = self.requirements
        expect(curve.high, "output_high", "V").at_least(
            required.min_output_high_per_supply * vdd
        )
        expect(curve.low, "output_low", "V").at_most(
            required.max_output_low_per_supply * vdd
        )

    @spec()
    def test_area(self, condition: Condition) -> None:
        """The area of the layout that the layout generator draws."""
        expect(self.layout_size().area, "area", "m^2").at_most(
            self.requirements.max_area.square_meters
        )

    def measure_offset(self, condition: Condition, bench: OtaBench) -> float:
        return bench.follower().offset

    @spec(benches=(MonteCarlo((_bench, OtaBench.follower.call()), 50),))
    def test_offset(self, condition: Condition, values: BenchSamples[OtaBench]) -> None:
        """Input-referred offset from device mismatch, over Monte Carlo
        samples at the nominal condition."""

        offsets = np.array(
            [self.measure_offset(bench.condition, bench) for bench in values]
        )
        required = self.requirements
        expect(3 * sigma(offsets), "offset_3sigma", "V").at_most(
            required.max_offset_3sigma.volts
        )
        expect(abs(mean(offsets)), "offset_mean", "V").at_most(
            required.max_systematic_offset.volts
        )
