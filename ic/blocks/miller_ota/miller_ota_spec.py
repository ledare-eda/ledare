"""Specification of the two-stage Miller OTA, as the amplifier of a
switched-capacitor sample-and-hold in front of a SAR ADC; see README.md.

What a use requires, what the SAR ADC states about the stage (its load,
the converter's resolution, the settling time, the capacitors, the
output's range, the offset as fractions of it and the phase margin) and
the limits on the supply current and the area, are the requirements
(`SAR_ADC` in `ic/blocks/cdac/requirements/sar_adc.bzl`, and
`requirements/<pdk>.textproto`), whose comments say where each comes
from. The least gain, unity-gain frequency and slew rate are derived from
them, with the spec's own split of the settling time.
"""

from __future__ import annotations

import math

import numpy as np

from ic.blocks.miller_ota.miller_ota_bench import MillerOtaBench
from ic.blocks.miller_ota.miller_ota_pb2 import (
    MillerOtaParameters,
    MillerOtaRequirements,
)
from ic.ledare.schematic.schematic import Block
from ic.ledare.spec.bench import BenchUse, use
from ic.ledare.spec.conditions import Condition, pvt
from ic.ledare.spec.spec import (
    Activity,
    BenchSamples,
    MonteCarlo,
    Spec,
    activity,
    expect,
    mean,
    operating_point,
    sigma,
    spec,
)

# The inputs' common mode, the stage's virtual ground, as a fraction of the
# supply: low, where the PMOS input pair's tail has room to work.
_INPUT_LEVEL = {"sky130A": 0.1, "gf180mcuD": 0.3}

# The copies of the bias current set the supply current, unless one is
# starved of voltage.
_SUPPLY_CURRENT_TOLERANCE = 0.2

# Of the settling time, at most this fraction for slewing across the full
# scale; the rest for settling linearly. The split is an allocation, the
# block's own, not a requirement of the stage, so the spec also measures
# what the two stand for, the settling in the stage itself. The folded
# cascode's spec gives all of the time to settling linearly.
_SLEWING_FRACTION = 0.4

_SAMPLES = 50


class MillerOtaSpec(
    Spec[MillerOtaParameters, MillerOtaRequirements],
):
    def _bench(self, condition: Condition) -> MillerOtaBench:
        return MillerOtaBench(
            self.dut,
            condition,
            self.parameters.bias_current.amperes,
            _INPUT_LEVEL[self.pdk.name] * condition.vdd,
            # The load: the SAR's capacitor array, which samples the
            # stage's output, with its wiring, which the folded cascode's
            # requirements and the array's take too.
            self.requirements.load.farads,
        )

    def _accuracy(self) -> float:
        """Half the converter's LSB, as a fraction of the full scale, to
        which the stage settles."""
        return 2.0 ** -(self.requirements.converter_bits + 1)

    def _feedback_factor(self) -> float:
        """The stage's feedback factor, the feedback capacitor's share of
        the two: one half for alike capacitors, a little more than the
        stage's, which the input pair's capacitance lowers."""
        sampling = self.requirements.sampling_capacitance.farads
        feedback = self.requirements.feedback_capacitance.farads
        return feedback / (sampling + feedback)

    def _min_dc_gain_db(self) -> float:
        """The static error of the stage is 1 / (A beta) of the output's
        distance from where the amplifier idles, at most half the full
        scale over A beta, within the accuracy where the gain is at least
        2^8 / beta: 54.2 dB."""
        return 20 * math.log10(0.5 / (self._accuracy() * self._feedback_factor()))

    def _min_unity_gain_hz(self) -> float:
        """Settling linearly to the accuracy takes ln(2^9) = 6.2 time
        constants of the closed loop, 1 / (2 pi beta f_u): in the 30 ns
        that slewing leaves, f_u is at least 66.2 MHz."""
        required = self.requirements
        return math.log(1 / self._accuracy()) / (
            2
            * math.pi
            * self._feedback_factor()
            * (1 - _SLEWING_FRACTION)
            * required.max_settling_time.seconds
        )

    def _output_range(self, condition: Condition) -> tuple[float, float]:
        """The ends of the output's range at `condition`, in volts."""
        required = self.requirements
        return (
            required.lowest_output_per_supply * condition.vdd,
            required.highest_output_per_supply * condition.vdd,
        )

    def _output_idle(self, condition: Condition) -> float:
        """Where the amplifier idles at `condition`, in volts: the middle
        of the output's range."""
        required = self.requirements
        middle = (
            required.lowest_output_per_supply + required.highest_output_per_supply
        ) / 2
        return middle * condition.vdd

    @operating_point(typical=True)
    def idle(self, condition: Condition) -> Block:
        """The output where it idles, as test_operating_point and
        test_offset simulate the stage: where the symmetry test compares
        the drops in the wiring of its matched groups."""
        return self._bench(condition).follower_testbench(self._output_idle(condition))

    @activity(steered=("inp", "inn"))
    def slewing(self, condition: Condition) -> Activity:
        """The stage stepping across its output's range every phase, up and
        down in turn, as the slewing test steps it, without pause: two
        periods of two phases, the first from the initial operating point.
        While it slews, the tail runs through one side of the input pair,
        each side in turn, and the output's branch carries what charges the
        load, which no DC state has. The PDK's limits hold a current by its
        average over the period, which each side's slewing both ways in
        turn keeps near its balanced current, and on sky130A by its RMS
        too, so this, not a state with the inputs held apart, is what the
        use wears: held apart, open loop, a loop saturated for good, which
        the stage's input range keeps it from, puts twice its balanced
        current through the mirror's diode side, x, for good, where over
        this period it carries a twentieth more (README.md,
        "Electromigration")."""
        low, high, sampling, feedback, phase, _ = self._step(condition)
        bench = self._bench(condition)
        return Activity(
            bench.stepping(low, high, sampling, feedback, phase),
            bench.stepping_transient(phase, 2),
            2 * phase,
        )

    def _full_scale(self, condition: Condition) -> float:
        """The output's full scale at `condition`, in volts."""
        required = self.requirements
        low = required.lowest_output_per_supply
        high = required.highest_output_per_supply
        return (high - low) * condition.vdd

    def _frequency_response_bench(
        self, condition: Condition
    ) -> BenchUse[MillerOtaBench]:
        return use(
            self._bench(condition),
            MillerOtaBench.open_loop.call(self._output_idle(condition)),
        )

    @spec(pvt, benches=(_frequency_response_bench,))
    def test_frequency_response(
        self, condition: Condition, bench: MillerOtaBench
    ) -> None:
        """Open-loop gain, unity-gain frequency and phase margin, driving
        the load, with the output where it idles."""
        measured = bench.open_loop(self._output_idle(condition))
        expect(measured.dc_gain_db, "dc_gain", "dB").at_least(self._min_dc_gain_db())
        expect(measured.unity_gain_hz, "unity_gain_frequency", "Hz").at_least(
            self._min_unity_gain_hz()
        )
        expect(measured.phase_margin_deg, "phase_margin", "deg").at_least(
            self.requirements.min_phase_margin.degrees
        )

    @spec(pvt, benches=(_frequency_response_bench,))
    def test_operating_point(self, condition: Condition, bench: MillerOtaBench) -> None:
        """The supply current, and the offset without mismatch."""
        measured = bench.open_loop(self._output_idle(condition))
        p = self.parameters
        expected = p.bias_current.amperes * (1 + p.tail_ratio + p.source_ratio)
        expect(measured.supply_current, "supply_current", "A").within_relative(
            expected, _SUPPLY_CURRENT_TOLERANCE
        )
        expect(measured.supply_current, "supply_current_budget", "A").at_most(
            self.requirements.max_supply_current.amperes
        )
        expect(measured.offset, "systematic_offset", "V").within(
            0,
            self.requirements.max_systematic_offset_per_full_scale
            * self._full_scale(condition),
        )

    def _output_swing_bench(self, condition: Condition) -> BenchUse[MillerOtaBench]:
        low, high = self._output_range(condition)
        return use(
            self._bench(condition),
            MillerOtaBench.open_loop.call(low),
            MillerOtaBench.open_loop.call(high),
        )

    @spec(pvt, benches=(_output_swing_bench,))
    def test_output_swing(self, condition: Condition, bench: MillerOtaBench) -> None:
        """The open-loop gain and the phase margin at the ends of the
        output's range, where the stage settles to after a step across it,
        as test_frequency_response checks them where it idles."""
        for name, level in zip(("low", "high"), self._output_range(condition)):
            measured = bench.open_loop(level)
            expect(measured.dc_gain_db, f"dc_gain_at_output_{name}", "dB").at_least(
                self._min_dc_gain_db()
            )
            expect(
                measured.phase_margin_deg, f"phase_margin_at_output_{name}", "deg"
            ).at_least(self.requirements.min_phase_margin.degrees)

    def _step(
        self, condition: Condition
    ) -> tuple[float, float, float, float, float, float]:
        """The stage's step across the output's range and back: its ends,
        the sampling and feedback capacitors, the settling time, and the
        error within which it settles, half an LSB."""
        required = self.requirements
        low, high = self._output_range(condition)
        return (
            low,
            high,
            required.sampling_capacitance.farads,
            required.feedback_capacitance.farads,
            required.max_settling_time.seconds,
            self._accuracy() * self._full_scale(condition),
        )

    def _slewing_bench(self, condition: Condition) -> BenchUse[MillerOtaBench]:
        return use(
            self._bench(condition),
            MillerOtaBench.step.call(*self._step(condition)),
        )

    @spec(pvt, benches=(_slewing_bench,))
    def test_slewing(self, condition: Condition, bench: MillerOtaBench) -> None:
        """The stage's output steps across its range and back: it slews
        across the full scale in its share of the phase, and settles within
        half an LSB in the phase."""
        required = self.requirements
        full_scale = self._full_scale(condition)
        step = bench.step(*self._step(condition))
        settling = required.max_settling_time.seconds
        slew = full_scale / (_SLEWING_FRACTION * settling)
        expect(step.slew_rising, "slew_rate_rising", "V/s").at_least(slew)
        expect(step.slew_falling, "slew_rate_falling", "V/s").at_least(slew)
        expect(step.settling_rising_s, "settling_time_rising", "s").at_most(settling)
        expect(step.settling_falling_s, "settling_time_falling", "s").at_most(settling)

    def _offset_bench(self, condition: Condition) -> BenchUse[MillerOtaBench]:
        return use(
            self._bench(condition),
            MillerOtaBench.offset.call(self._output_idle(condition)),
        )

    @spec(benches=(MonteCarlo(_offset_bench, samples=_SAMPLES),))
    def test_offset(
        self, condition: Condition, samples: BenchSamples[MillerOtaBench]
    ) -> None:
        """Input-referred offset from device mismatch, over Monte Carlo
        samples at the nominal condition, with the output where it idles."""

        required = self.requirements
        offsets = np.array(
            [bench.offset(self._output_idle(bench.condition)) for bench in samples]
        )
        full_scale = self._full_scale(condition)
        limit = required.max_offset_3sigma_per_full_scale * full_scale
        expect(3 * sigma(offsets), "offset_3sigma", "V").at_most(limit)
        # The mean of the samples is the offset without mismatch, which its
        # 95 % bound holds to the systematic offset's limit.
        expect(abs(mean(offsets)), "offset_mean", "V").at_most(
            required.max_systematic_offset_per_full_scale * full_scale
        )

    @spec()
    def test_area(self, condition: Condition) -> None:
        """The layout's area."""
        expect(self.layout_size().area, "area", "m^2").at_most(
            self.requirements.max_area.square_meters
        )
