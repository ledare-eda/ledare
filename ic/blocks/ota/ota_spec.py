"""Specification of the five-transistor OTA."""

from __future__ import annotations

import numpy as np

from ic.blocks.ota.ota_bench import OtaBench
from ic.blocks.ota.ota_pb2 import OtaParameters
from ic.ledare.schematic.schematic import Block
from ic.ledare.spec.conditions import Condition, corners, temperatures
from ic.ledare.spec.spec import BenchSamples, MonteCarlo, Spec, expect, spec

# The load the OTA drives, in farads.
_LOAD_FARADS = 1e-12

# Limits per PDK.
_MIN_DC_GAIN_DB = {"sky130A": 40.0, "gf180mcuD": 45.0}
_MIN_UNITY_GAIN_HZ = {"sky130A": 10e6, "gf180mcuD": 10e6}
_MIN_PHASE_MARGIN_DEG = 60.0
_MAX_OFFSET_3SIGMA = {"sky130A": 10e-3, "gf180mcuD": 10e-3}
# Without mismatch: the follower's offset from the OTA's finite gain.
_MAX_SYSTEMATIC_OFFSET = 5e-3
# The supply current the OTA may draw, in amperes: its 30 uA (10 uA of
# bias, and twice that in the tail), within the 10 % by which its tail and
# bias currents vary, as ota_fast and ota_low_offset are held to. The
# supply current's check against the parameters' bias says that the tail
# is a current source; this limit is what the OTA may cost, which sizes
# that raise the bias would otherwise pass.
_MAX_SUPPLY_CURRENT = 33e-6

# No use gives the OTA room. The limit is its cell's area when the limit
# was set, 27.97 x 11.87 um on sky130A and 31.46 x 13.68 um on gf180mcuD,
# with a quarter more: a search pays for the area that it adds, and a
# change of the layout that makes the cell a little larger passes.
_MAX_AREA_M2 = {"sky130A": 1.25 * 332e-12, "gf180mcuD": 1.25 * 430e-12}


class OtaSpec(Spec[OtaParameters]):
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
        benches=((_bench, OtaBench.follower.call()),),
    )
    def test_frequency_response(self, condition: Condition, bench: OtaBench) -> None:
        """Open-loop gain, unity-gain frequency and phase margin, driving
        the load, as a follower of half the supply."""
        follower = bench.follower()
        pdk = self.pdk.name
        expect(follower.dc_gain_db, "dc_gain", "dB").at_least(_MIN_DC_GAIN_DB[pdk])
        expect(follower.unity_gain_hz, "unity_gain_frequency", "Hz").at_least(
            _MIN_UNITY_GAIN_HZ[pdk]
        )
        expect(follower.phase_margin_deg, "phase_margin", "deg").at_least(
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
        benches=((_bench, OtaBench.transfer_curve.call(span=0.05, step=0.0001)),),
    )
    def test_output_swing(self, condition: Condition, bench: OtaBench) -> None:
        """The output range over which the open-loop gain is at least half
        its peak."""
        curve = bench.transfer_curve(span=50e-3, step=0.1e-3)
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
            _MAX_OFFSET_3SIGMA[self.pdk.name]
        )
        expect(abs(float(np.mean(offsets))), "offset_mean", "V").at_most(
            _MAX_SYSTEMATIC_OFFSET
        )
