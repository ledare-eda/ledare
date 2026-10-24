"""Specification of the two-stage Miller OTA, as the amplifier of a
switched-capacitor sample-and-hold in front of a SAR ADC; see README.md."""

from __future__ import annotations

import math

import numpy as np

from ic.blocks.cdac.sar_adc import STAGE_LOAD_FARADS
from ic.blocks.miller_ota.miller_ota_bench import MillerOtaBench
from ic.blocks.miller_ota.miller_ota_pb2 import MillerOtaParameters
from ic.ledare.parameters_pb2 import NoRequirements
from ic.ledare.schematic.schematic import Block
from ic.ledare.spec.bench import BenchUse, use
from ic.ledare.spec.conditions import Condition, pvt
from ic.ledare.spec.spec import BenchSamples, MonteCarlo, Spec, expect, spec

# The converter's resolution: the stage must be accurate to half its LSB,
# 2^-9 of the full scale.
_BITS = 8
_ACCURACY = 2.0 ** -(_BITS + 1)

# The output's full scale, from its low to its high end, as fractions of
# the supply, around the middle, where the amplifier idles: on sky130A 0.6
# of the supply, as the second stage leaves the output one transistor from
# each supply (the folded-cascode OTA's four leave it 0.4); on gf180mcuD
# half of it, as the folded-cascode OTA's, for the same stage.
_OUTPUT_RANGE = {"sky130A": (0.2, 0.8), "gf180mcuD": (0.25, 0.75)}
_OUTPUT_IDLE = 0.5

# The inputs' common mode, the stage's virtual ground, as a fraction of the
# supply: low, where the PMOS input pair's tail has room to work.
_INPUT_LEVEL = {"sky130A": 0.1, "gf180mcuD": 0.3}

# The stage: a sampling capacitor into the virtual ground and a feedback
# capacitor from it to the output, alike, so that the feedback factor is
# about one half (less the input pair's capacitance). As in
# ic/blocks/folded_cascode. Its load is the SAR's capacitor array, which
# samples the stage's output, with its wiring: STAGE_LOAD_FARADS, 1 pF on
# sky130A and 2 pF on gf180mcuD (ic/blocks/cdac/sar_adc.py), which the
# folded cascode's spec and the array's read too.
_SAMPLING_FARADS = 0.5e-12
_FEEDBACK_FARADS = 0.5e-12
_FEEDBACK_FACTOR = 0.5

# A conversion takes two phases of this time; in one the stage amplifies
# and the array samples its output, so the stage settles within it. As in
# ic/blocks/folded_cascode: 10 MS/s.
_SETTLING_S = 50e-9

# Of the phase, at most this fraction for slewing across the full scale;
# the rest for settling linearly.
_SLEWING_FRACTION = 0.4

# The static error of the stage is 1 / (A beta) of the output's distance
# from where the amplifier idles, at most half the full scale over A beta,
# within the accuracy where the gain is at least 2^8 / beta: 54.2 dB.
_MIN_DC_GAIN_DB = 20 * math.log10(0.5 / (_ACCURACY * _FEEDBACK_FACTOR))

# Settling linearly to the accuracy takes ln(2^9) = 6.2 time constants of
# the closed loop, 1 / (2 pi beta f_u): in the 30 ns that slewing leaves,
# f_u is at least 66.2 MHz.
_MIN_UNITY_GAIN_HZ = math.log(1 / _ACCURACY) / (
    2 * math.pi * _FEEDBACK_FACTOR * (1 - _SLEWING_FRACTION) * _SETTLING_S
)
# At unity feedback, where the phase margin is the least.
_MIN_PHASE_MARGIN_DEG = 60.0

# The copies of the bias current set the supply current, unless one is
# starved of voltage.
_SUPPLY_CURRENT_TOLERANCE = 0.2
# What the amplifier may draw from the supply, in amperes: no more than the
# folded-cascode OTA draws for the same stage on gf180mcuD (557 uA at
# most). On sky130A, where the folded cascode has no sizes for this stage,
# the same, for want of a budget of its own (see README.md, "Spec").
_MAX_SUPPLY_CURRENT = 560e-6

# The offset shifts every sample alike, an offset of the converter: at most
# 1 % of the full scale at 3 sigma, from mismatch; without it, at most a
# tenth of that.
_MAX_OFFSET_3SIGMA = 0.01
_MAX_SYSTEMATIC_OFFSET = 0.001
_SAMPLES = 50

# The cell's area, in square meters: no more than the folded-cascode OTA's
# for the same stage on gf180mcuD; on sky130A the same, as for the supply
# current (see README.md, "Spec").
_MAX_AREA = 3500e-12


class MillerOtaSpec(Spec[MillerOtaParameters, NoRequirements]):
    def _bench(self, condition: Condition) -> MillerOtaBench:
        return MillerOtaBench(
            self.dut,
            condition,
            self.parameters.bias_current.amperes,
            _INPUT_LEVEL[self.pdk.name] * condition.vdd,
            STAGE_LOAD_FARADS[self.pdk.name],
        )

    def operating_point(self, condition: Condition) -> Block:
        """The output where it idles, as test_operating_point and
        test_offset simulate the stage: where the symmetry test compares
        the drops in the wiring of its matched groups."""
        return self._bench(condition).follower_testbench(_OUTPUT_IDLE * condition.vdd)

    def _full_scale(self, condition: Condition) -> float:
        """The output's full scale at `condition`, in volts."""
        low, high = _OUTPUT_RANGE[self.pdk.name]
        return (high - low) * condition.vdd

    def _frequency_response_bench(
        self, condition: Condition
    ) -> BenchUse[MillerOtaBench]:
        return use(
            self._bench(condition),
            MillerOtaBench.open_loop.call(_OUTPUT_IDLE * condition.vdd),
        )

    @spec(pvt, benches=(_frequency_response_bench,))
    def test_frequency_response(
        self, condition: Condition, bench: MillerOtaBench
    ) -> None:
        """Open-loop gain, unity-gain frequency and phase margin, driving
        the load, with the output where it idles."""
        measured = bench.open_loop(_OUTPUT_IDLE * condition.vdd)
        expect(measured.dc_gain_db, "dc_gain", "dB").at_least(_MIN_DC_GAIN_DB)
        expect(measured.unity_gain_hz, "unity_gain_frequency", "Hz").at_least(
            _MIN_UNITY_GAIN_HZ
        )
        expect(measured.phase_margin_deg, "phase_margin", "deg").at_least(
            _MIN_PHASE_MARGIN_DEG
        )

    @spec(pvt, benches=(_frequency_response_bench,))
    def test_operating_point(self, condition: Condition, bench: MillerOtaBench) -> None:
        """The supply current, and the offset without mismatch."""
        measured = bench.open_loop(_OUTPUT_IDLE * condition.vdd)
        p = self.parameters
        expected = p.bias_current.amperes * (1 + p.tail_ratio + p.source_ratio)
        expect(measured.supply_current, "supply_current", "A").within_relative(
            expected, _SUPPLY_CURRENT_TOLERANCE
        )
        expect(measured.supply_current, "supply_current_budget", "A").at_most(
            _MAX_SUPPLY_CURRENT
        )
        expect(measured.offset, "systematic_offset", "V").within(
            0, _MAX_SYSTEMATIC_OFFSET * self._full_scale(condition)
        )

    def _output_swing_bench(self, condition: Condition) -> BenchUse[MillerOtaBench]:
        low, high = _OUTPUT_RANGE[self.pdk.name]
        return use(
            self._bench(condition),
            MillerOtaBench.open_loop.call(low * condition.vdd),
            MillerOtaBench.open_loop.call(high * condition.vdd),
        )

    @spec(pvt, benches=(_output_swing_bench,))
    def test_output_swing(self, condition: Condition, bench: MillerOtaBench) -> None:
        """The open-loop gain at the ends of the output's range."""
        low, high = _OUTPUT_RANGE[self.pdk.name]
        at_low = bench.open_loop(low * condition.vdd)
        at_high = bench.open_loop(high * condition.vdd)
        expect(at_low.dc_gain_db, "dc_gain_at_output_low", "dB").at_least(
            _MIN_DC_GAIN_DB
        )
        expect(at_high.dc_gain_db, "dc_gain_at_output_high", "dB").at_least(
            _MIN_DC_GAIN_DB
        )

    def _slewing_bench(self, condition: Condition) -> BenchUse[MillerOtaBench]:
        low, high = _OUTPUT_RANGE[self.pdk.name]
        full_scale = self._full_scale(condition)
        return use(
            self._bench(condition),
            MillerOtaBench.step.call(
                low * condition.vdd,
                high * condition.vdd,
                _SAMPLING_FARADS,
                _FEEDBACK_FARADS,
                _SETTLING_S,
                _ACCURACY * full_scale,
            ),
        )

    @spec(pvt, benches=(_slewing_bench,))
    def test_slewing(self, condition: Condition, bench: MillerOtaBench) -> None:
        """The stage's output steps across its range and back: it slews
        across the full scale in its share of the phase, and settles within
        half an LSB in the phase."""
        low, high = _OUTPUT_RANGE[self.pdk.name]
        full_scale = self._full_scale(condition)
        step = bench.step(
            low * condition.vdd,
            high * condition.vdd,
            _SAMPLING_FARADS,
            _FEEDBACK_FARADS,
            _SETTLING_S,
            _ACCURACY * full_scale,
        )
        slew = full_scale / (_SLEWING_FRACTION * _SETTLING_S)
        expect(step.slew_rising, "slew_rate_rising", "V/s").at_least(slew)
        expect(step.slew_falling, "slew_rate_falling", "V/s").at_least(slew)
        expect(step.settling_rising_s, "settling_time_rising", "s").at_most(_SETTLING_S)
        expect(step.settling_falling_s, "settling_time_falling", "s").at_most(
            _SETTLING_S
        )

    def _offset_bench(self, condition: Condition) -> BenchUse[MillerOtaBench]:
        return use(
            self._bench(condition),
            MillerOtaBench.offset.call(_OUTPUT_IDLE * condition.vdd),
        )

    @spec(benches=(MonteCarlo(_offset_bench, samples=_SAMPLES),))
    def test_offset(
        self, condition: Condition, samples: BenchSamples[MillerOtaBench]
    ) -> None:
        """Input-referred offset from device mismatch, over Monte Carlo
        samples at the nominal condition, with the output where it idles."""

        offsets = np.array(
            [bench.offset(_OUTPUT_IDLE * bench.condition.vdd) for bench in samples]
        )
        full_scale = self._full_scale(condition)
        limit = _MAX_OFFSET_3SIGMA * full_scale
        expect(3 * float(np.std(offsets, ddof=1)), "offset_3sigma", "V").at_most(limit)
        # The mean of the samples is the offset without mismatch, known to
        # the spread over the square root of their number: at most the
        # systematic offset's limit, and three times the spread that the
        # 3-sigma limit allows over that square root.
        expect(abs(float(np.mean(offsets))), "offset_mean", "V").at_most(
            _MAX_SYSTEMATIC_OFFSET * full_scale + limit / math.sqrt(_SAMPLES)
        )

    @spec()
    def test_area(self, condition: Condition) -> None:
        """The layout's area."""
        expect(self.layout_size().area, "area", "m^2").at_most(_MAX_AREA)
