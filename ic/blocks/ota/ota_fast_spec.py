"""Specification of ota_fast: the five-transistor OTA sized for bandwidth.

The OTA is a unity-gain buffer that drives an on-chip switched-capacitor
load, such as a sampling capacitor, from the same supply current as the
base OTA (`ota_spec.py`). What counts is how fast it settles: the unity-gain
frequency of its loop, with enough phase margin that it settles without
ringing. Its gain and offset are static errors of the sampled signal, which
the system calibrates, so their limits are looser than the base OTA's. See
README.md.

What a use requires, the load and the limits on the gain, the follower's
loop's bandwidth, the offsets, the output range, the supply current and
the area, are the requirements (`requirements/ota_fast/<pdk>.textproto`),
whose comments say where each comes from. It is a block of its own, not a
variant of the base OTA, as it measures otherwise: the unity-gain
frequency and the phase margin on the follower's own loop, which the base
OTA's spec doesn't yet, and the output range over a wider span of input,
as its gain is lower.
"""

from __future__ import annotations

import numpy as np

from ic.blocks.ota.ota_bench import OtaBench
from ic.blocks.ota.ota_pb2 import OtaFastRequirements, OtaParameters
from ic.ledare.schematic.schematic import Block
from ic.ledare.spec.conditions import Condition, corners, temperatures
from ic.ledare.spec.spec import BenchSamples, MonteCarlo, Spec, expect, spec


class OtaFastSpec(Spec[OtaParameters, OtaFastRequirements]):
    def _bench(self, condition: Condition) -> OtaBench:
        return OtaBench(
            self.dut,
            condition,
            self.parameters.bias_current.amperes,
            condition.vdd / 2,
            self.requirements.load.farads,
        )

    def operating_point(self, condition: Condition) -> Block:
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
        # The follower's own loop, whose output `inn`'s capacitance loads:
        # the open-loop bench, which holds `inn`, gives 8 to 15 % more.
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
        benches=((_bench, OtaBench.transfer_curve.call(span=0.2, step=0.00025)),),
    )
    def test_output_swing(self, condition: Condition, bench: OtaBench) -> None:
        """The output range over which the open-loop gain is at least half
        its peak."""
        # Four times the base OTA's span of 50 mV, as the gain is about a
        # quarter of its gain: the output must still reach where the gain
        # falls to half. Steps of 0.25 mV are 9 to 15 mV of output.
        curve = bench.transfer_curve(span=200e-3, step=0.25e-3)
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
        expect(3 * float(np.std(offsets, ddof=1)), "offset_3sigma", "V").at_most(
            required.max_offset_3sigma.volts
        )
        expect(abs(float(np.mean(offsets))), "offset_mean", "V").at_most(
            required.max_systematic_offset.volts
        )
