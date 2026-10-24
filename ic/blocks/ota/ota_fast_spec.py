"""Specification of ota_fast: the five-transistor OTA sized for bandwidth.

The OTA is a unity-gain buffer that drives an on-chip switched-capacitor
load, such as a sampling capacitor, from the same supply current as the
base OTA (`ota_spec.py`). What counts is how fast it settles: the unity-gain
frequency of its loop, with enough phase margin that it settles without
ringing. Its gain and offset are static errors of the sampled signal, which
the system calibrates, so their limits are looser than the base OTA's. See
README.md.
"""

from __future__ import annotations

import numpy as np

from ic.blocks.ota.ota_bench import OtaBench
from ic.blocks.ota.ota_pb2 import OtaParameters
from ic.ledare.parameters_pb2 import NoRequirements
from ic.ledare.schematic.schematic import Block
from ic.ledare.spec.conditions import Condition, corners, temperatures
from ic.ledare.spec.spec import BenchSamples, MonteCarlo, Spec, expect, spec

# The load, in farads: an on-chip sampling capacitor of 100 fF, whose kT/C
# noise is 0.2 mV rms, rather than the base OTA's 1 pF. At 1 pF the
# output's wiring, about 5 fF, is half a percent of the load, so the
# layout couldn't show what it costs.
_LOAD_FARADS = 100e-15

# The supply current the OTA may draw, in amperes: the base OTA's 30 uA,
# within the 10 % by which its tail and bias currents vary.
_MAX_SUPPLY_CURRENT = 33e-6

# A follower with gain A has a gain error of 1 / (1 + A): 3 % at 30 dB,
# where the base OTA's 40 and 45 dB are 1 % and 0.6 %.
_MIN_DC_GAIN_DB = 30.0
# Of the follower's own loop. How fast it must settle depends on the
# sampling period and accuracy of a system the spec doesn't model, so the
# limit is what the sizes reached after layout at the worst condition when
# it was set, 204.7 MHz on gf180mcuD and 231.5 MHz on sky130A, less 5 % (to
# the MHz below): a change of the layout or the sizes that costs more
# bandwidth than that fails (see README.md).
_MIN_UNITY_GAIN_HZ = {"sky130A": 219e6, "gf180mcuD": 194e6}
# A follower with 60 degrees settles with 9 % overshoot at most.
_MIN_PHASE_MARGIN_DEG = 60.0
# The base OTA's offset limits, three times as loose: short, small devices
# match worse, and the follower's offset without mismatch, from the OTA's
# finite gain, is larger.
_MAX_OFFSET_3SIGMA = 30e-3
_MAX_SYSTEMATIC_OFFSET = 15e-3

# No use gives the OTA room. The limit is its cell's area when the limit
# was set, 16.21 x 11.37 um on sky130A and 21.62 x 13.18 um on gf180mcuD,
# with a quarter more: a search pays for the area that it adds, and a
# change of the layout that makes the cell a little larger passes.
_MAX_AREA_M2 = {"sky130A": 1.25 * 184e-12, "gf180mcuD": 1.25 * 285e-12}


class OtaFastSpec(Spec[OtaParameters, NoRequirements]):
    def _bench(self, condition: Condition) -> OtaBench:
        return OtaBench(
            self.dut,
            condition,
            self.parameters.bias_current.amperes,
            condition.vdd / 2,
            _LOAD_FARADS,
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
        expect(bench.follower().dc_gain_db, "dc_gain", "dB").at_least(_MIN_DC_GAIN_DB)
        # The follower's own loop, whose output `inn`'s capacitance loads:
        # the open-loop bench, which holds `inn`, gives 8 to 15 % more.
        loop = bench.loop()
        expect(loop.unity_gain_hz, "unity_gain_frequency", "Hz").at_least(
            _MIN_UNITY_GAIN_HZ[self.pdk.name]
        )
        expect(loop.phase_margin_deg, "phase_margin", "deg").at_least(
            _MIN_PHASE_MARGIN_DEG
        )

    @spec(
        corners() * temperatures(-40, 27, 125),
        benches=((_bench, OtaBench.follower.call()),),
    )
    def test_operating_point(self, condition: Condition, bench: OtaBench) -> None:
        """The supply current, and the offset without mismatch."""
        follower = bench.follower()
        bias = self.parameters.bias_current.amperes
        expected = bias * (1 + self.parameters.tail_ratio)
        expect(follower.supply_current, "supply_current", "A").within_relative(
            expected, 0.2
        )
        expect(follower.supply_current, "supply_current_budget", "A").at_most(
            _MAX_SUPPLY_CURRENT
        )
        expect(follower.offset, "systematic_offset", "V").within(
            0, _MAX_SYSTEMATIC_OFFSET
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
        expect(curve.high, "output_high", "V").at_least(0.7 * vdd)
        expect(curve.low, "output_low", "V").at_most(0.4 * vdd)

    @spec()
    def test_area(self, condition: Condition) -> None:
        """The area of the layout that the layout generator draws."""
        expect(self.layout_size().area, "area", "m^2").at_most(
            _MAX_AREA_M2[self.pdk.name]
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
        expect(3 * float(np.std(offsets, ddof=1)), "offset_3sigma", "V").at_most(
            _MAX_OFFSET_3SIGMA
        )
        expect(abs(float(np.mean(offsets))), "offset_mean", "V").at_most(
            _MAX_SYSTEMATIC_OFFSET
        )
