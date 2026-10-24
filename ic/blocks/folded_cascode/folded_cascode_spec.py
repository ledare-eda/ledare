"""Specification of the folded-cascode OTA, as the amplifier of a
switched-capacitor sample-and-hold in front of a SAR ADC; see README.md."""

from __future__ import annotations

import math

import numpy as np

from ic.blocks import process
from ic.blocks.cdac.sar_adc import STAGE_LOAD_FARADS
from ic.blocks.folded_cascode.folded_cascode_bench import FoldedCascodeBench
from ic.blocks.folded_cascode.folded_cascode_pb2 import FoldedCascodeParameters
from ic.ledare.parameters_pb2 import NoRequirements
from ic.ledare.schematic.schematic import Block
from ic.ledare.spec.bench import BenchUse, use
from ic.ledare.spec.conditions import Condition, pvt
from ic.ledare.spec.spec import (
    BenchSamples,
    Gradients,
    MonteCarlo,
    Spec,
    expect,
    gradient_sensitivity,
    spec,
)

# The converter's resolution: the stage must be accurate to half its LSB,
# 2^-9 of the full scale.
_BITS = 8
_ACCURACY = 2.0 ** -(_BITS + 1)

# The output's full scale, from its low to its high end, as fractions of
# the supply, around the middle, where the amplifier idles: half the supply
# on gf180mcuD, and 0.4 of it on sky130A, where four transistors in
# saturation between the output and the supplies leave no more at 1.62 V
# and 125 C (see README.md).
_OUTPUT_RANGE = {"sky130A": (0.3, 0.7), "gf180mcuD": (0.25, 0.75)}
_OUTPUT_IDLE = 0.5

# The inputs' common mode, the stage's virtual ground, as a fraction of the
# supply: low, where the PMOS input pair's tail has room to work.
_INPUT_LEVEL = {"sky130A": 0.15, "gf180mcuD": 0.3}

# The stage: a sampling capacitor into the virtual ground and a feedback
# capacitor from it to the output, alike, so that the feedback factor is
# about one half (less the input pair's capacitance).
_SAMPLING_FARADS = 0.5e-12
_FEEDBACK_FARADS = 0.5e-12
_FEEDBACK_FACTOR = 0.5

# The load: the SAR's capacitor array, which samples the stage's output,
# with its wiring, 1 pF on sky130A and 2 pF on gf180mcuD
# (ic/blocks/cdac/sar_adc.py). The array is 0.64 pF and 1.74 pF, and its
# spec holds its capacitance, with its top plate's to vss, 100 fF below
# the load, for the wiring.
_LOAD_FARADS = STAGE_LOAD_FARADS

# A conversion takes two phases of this time. In one, the stage amplifies
# and the array, its load, samples its output; in the other, the SAR
# converts on the array, in 10 periods of the StrongARM's clock on
# gf180mcuD (ic/blocks/strongarm: 5 ns), while the stage samples the next
# input. So the stage settles within one phase, and the converter runs at
# 10 MS/s, the same on sky130A.
_SETTLING_S = 50e-9

# The static error of the stage is 1 / (A beta) of the output's distance
# from where the amplifier idles, in the middle of the output's range, so
# at most half the full scale over A beta. It changes with the gain A,
# which falls towards the ends of the range, and is within the accuracy
# where the gain is at least 2^8 / beta: 54.2 dB.
_MIN_DC_GAIN_DB = 20 * math.log10(0.5 / (_ACCURACY * _FEEDBACK_FACTOR))

# Settling linearly to the accuracy takes ln(2^9) = 6.2 time constants of
# the closed loop, 1 / (2 pi beta f_u): with the whole settling time for
# it, f_u is at least 39.7 MHz. That is with beta = 0.5 and the load alone;
# in the stage, beta is a little less (the input pair's capacitance), and
# the output also carries the feedback capacitor in series with the
# sampling capacitor and the pair, so it settles more slowly than this
# suggests. Slewing takes part of the time too. The settling test measures
# both.
_MIN_UNITY_GAIN_HZ = math.log(1 / _ACCURACY) / (
    2 * math.pi * _FEEDBACK_FACTOR * _SETTLING_S
)
# At unity feedback, where the phase margin is the least.
_MIN_PHASE_MARGIN_DEG = 60.0

# The sinks and the bias branches set the supply current, as copies of the
# bias current's diode, unless one is starved of voltage.
_SUPPLY_CURRENT_TOLERANCE = 0.2
# The supply current that the amplifier may draw, in amperes: the 560 uA
# that settling and slewing need at these sizes (two sinks of 240 uA, from
# 20 uA of bias, and the bias branches; with 160 uA sinks the stage settled
# too slowly, see the parameter file), within 10 %, as the OTAs' 30 uA is
# held to 33 uA: it draws 542.8 to 557.3 uA over the conditions, before
# and after layout. The check above says that the copies are current
# sources; this limit is what the amplifier may cost, which a larger bias
# would otherwise pass. The block has sizes for gf180mcuD only.
_MAX_SUPPLY_CURRENT = {"gf180mcuD": 1.1 * 560e-6}

# No floorplan gives the stage's amplifier room: it is in front of the
# converter, but the READMEs don't place it. The limit is its cell's area
# when the limit was set, 40.74 x 85.16 um, with a quarter more: a search
# pays for the area that it adds, and a change of the rows engine that
# makes cells a little larger passes.
_MAX_AREA_M2 = {"gf180mcuD": 1.25 * 3469e-12}

# The offset shifts every sample alike, an offset of the converter: at most
# 1 % of the full scale, 2.6 LSB, at 3 sigma, from mismatch; without it, at
# most a tenth of that.
_MAX_OFFSET_3SIGMA = 0.01
_MAX_SYSTEMATIC_OFFSET = 0.001
_SAMPLES = 50

# The offset that each of the gradients across the die that the specs
# assume (ic/blocks/process.py) may cause: a tenth of the budget for the
# offset from mismatch, as the low-offset OTA's spec gives it. A gradient's
# offset adds to the random offset at each place on the die, which
# test_offset still bounds by the whole budget, so that at worst, both
# gradients in their worst directions add a fifth to it. At 10 mV/mm and
# 1 %/mm, and the nominal supply's full scale, 1.65 V, the limits are
# 165 um (a uV of offset per mV/mm) and 1.65 mV per %/mm.
_GRADIENT_SHARE = 0.1


class FoldedCascodeSpec(Spec[FoldedCascodeParameters, NoRequirements]):
    def _bench(self, condition: Condition) -> FoldedCascodeBench:
        return FoldedCascodeBench(
            self.dut,
            condition,
            self.parameters.bias_current.amperes,
            _INPUT_LEVEL[self.pdk.name] * condition.vdd,
            _LOAD_FARADS[self.pdk.name],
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
    ) -> BenchUse[FoldedCascodeBench]:
        return use(
            self._bench(condition),
            FoldedCascodeBench.open_loop.call(_OUTPUT_IDLE * condition.vdd),
        )

    @spec(pvt, benches=(_frequency_response_bench,))
    def test_frequency_response(
        self, condition: Condition, bench: FoldedCascodeBench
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
    def test_operating_point(
        self, condition: Condition, bench: FoldedCascodeBench
    ) -> None:
        """The supply current, and the offset without mismatch."""
        measured = bench.open_loop(_OUTPUT_IDLE * condition.vdd)
        bias = self.parameters.bias_current.amperes
        # The sinks, and three bias branches besides the bias current's own.
        expected = bias * (2 * self.parameters.sink_ratio + 4)
        expect(measured.supply_current, "supply_current", "A").within_relative(
            expected, _SUPPLY_CURRENT_TOLERANCE
        )
        expect(measured.supply_current, "supply_current_budget", "A").at_most(
            _MAX_SUPPLY_CURRENT[self.pdk.name]
        )
        expect(measured.offset, "systematic_offset", "V").within(
            0, _MAX_SYSTEMATIC_OFFSET * self._full_scale(condition)
        )

    @spec()
    def test_area(self, condition: Condition) -> None:
        """The area of the layout that the layout generator draws."""
        expect(self.layout_size().area, "area", "m^2").at_most(
            _MAX_AREA_M2[self.pdk.name]
        )

    def _output_swing_bench(self, condition: Condition) -> BenchUse[FoldedCascodeBench]:
        low, high = _OUTPUT_RANGE[self.pdk.name]
        return use(
            self._bench(condition),
            FoldedCascodeBench.open_loop.call(low * condition.vdd),
            FoldedCascodeBench.open_loop.call(high * condition.vdd),
        )

    @spec(pvt, benches=(_output_swing_bench,))
    def test_output_swing(
        self, condition: Condition, bench: FoldedCascodeBench
    ) -> None:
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

    def _settling_bench(self, condition: Condition) -> BenchUse[FoldedCascodeBench]:
        low, high = _OUTPUT_RANGE[self.pdk.name]
        return use(
            self._bench(condition),
            FoldedCascodeBench.settling.call(
                low * condition.vdd,
                high * condition.vdd,
                _SAMPLING_FARADS,
                _FEEDBACK_FARADS,
                _SETTLING_S,
                _ACCURACY * self._full_scale(condition),
            ),
        )

    @spec(pvt, benches=(_settling_bench,))
    def test_settling(self, condition: Condition, bench: FoldedCascodeBench) -> None:
        """The stage's output steps across its range and back, and settles
        within half an LSB in the settling time."""
        low, high = _OUTPUT_RANGE[self.pdk.name]
        settling = bench.settling(
            low * condition.vdd,
            high * condition.vdd,
            _SAMPLING_FARADS,
            _FEEDBACK_FARADS,
            _SETTLING_S,
            _ACCURACY * self._full_scale(condition),
        )
        expect(settling.rising_s, "settling_time_rising", "s").at_most(_SETTLING_S)
        expect(settling.falling_s, "settling_time_falling", "s").at_most(_SETTLING_S)

    def _offset_bench(self, condition: Condition) -> BenchUse[FoldedCascodeBench]:
        return use(
            self._bench(condition),
            FoldedCascodeBench.offset.call(_OUTPUT_IDLE * condition.vdd),
        )

    @spec(benches=(MonteCarlo(_offset_bench, samples=_SAMPLES),))
    def test_offset(
        self, condition: Condition, samples: BenchSamples[FoldedCascodeBench]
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

    def _gradient_bench(self, condition: Condition) -> BenchUse[FoldedCascodeBench]:
        return use(
            self._bench(condition),
            FoldedCascodeBench.offset.call(_OUTPUT_IDLE * condition.vdd),
        )

    def measure_gradient(
        self, condition: Condition, bench: FoldedCascodeBench
    ) -> float:
        return bench.offset(_OUTPUT_IDLE * condition.vdd)

    @spec(benches=(Gradients(_gradient_bench),))
    def test_gradient(
        self, condition: Condition, values: BenchSamples[FoldedCascodeBench]
    ) -> None:
        """Offset per unit of a linear gradient across the die, of threshold
        and of current factor, worst over its direction, NMOS and PMOS each
        with its own (see `per_gradient`), with the output where it idles:
        what the input pair's, the sinks' and the mirror's common centroids
        cancel, which Monte Carlo mismatch doesn't model. After layout, the
        common centroids give 0.21 um and 0.21 uV per %/mm; the three pairs
        drawn plain, 51 um and 54 uV per %/mm, which pass the limits by
        3.3 and 31 times (see README.md, "Gradients")."""
        gradient = gradient_sensitivity(
            [self.measure_gradient(bench.condition, bench) for bench in values]
        )
        budget = _GRADIENT_SHARE * _MAX_OFFSET_3SIGMA * self._full_scale(condition)
        expect(gradient.threshold.worst, "offset_per_threshold_gradient", "m").at_most(
            budget / process.THRESHOLD_GRADIENT_V_PER_M[self.pdk.name]
        )
        expect(
            gradient.current_factor.worst,
            "offset_per_current_factor_gradient",
            "V/(%/mm)",
        ).at_most(
            budget / process.CURRENT_FACTOR_GRADIENT_PERCENT_PER_MM[self.pdk.name]
        )
