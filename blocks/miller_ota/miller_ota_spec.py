"""Specification of the two-stage Miller OTA, as the amplifier of a
switched-capacitor sample-and-hold in front of a SAR ADC; see README.md.

What a use requires, what the SAR ADC states about the stage (its load,
the converter's resolution, the settling time, the capacitors, the
output's range, the offset as fractions of it and the phase margin) and
the limits on the supply current and the area, are the requirements
(`SAR_ADC` in `blocks/cdac/requirements/sar_adc.bzl`, and
`requirements/<pdk>.txtpb`), whose comments say where each comes
from. The least gain, unity-gain frequency and slew rate are derived from
them, with the spec's own split of the settling time.
"""

from __future__ import annotations

import math

from blocks.miller_ota.miller_ota_bench import MillerOtaBench, OpenLoop, Step
from blocks.miller_ota.miller_ota_pb2 import (
    MillerOtaParameters,
    MillerOtaRequirements,
)
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic.schematic import Block
from ledare.spec.bench import BenchUse, use
from ledare.spec.conditions import Condition, pvt
from ledare.spec.spec import (
    Activity,
    MonteCarlo,
    Samples,
    Spec,
    activity,
    each,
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
            value_in(self.parameters.bias_current, "A"),
            _INPUT_LEVEL[self.pdk.name] * condition.vdd,
            # The load: the SAR's capacitor array, which samples the
            # stage's output, with its wiring, which the folded cascode's
            # requirements and the array's take too.
            value_in(self.requirements.load, "F"),
        )

    def _accuracy(self) -> float:
        """Half the converter's LSB, as a fraction of the full scale, to
        which the stage settles."""
        return 2.0 ** -(self.requirements.converter_bits + 1)

    def _feedback_factor(self) -> float:
        """The stage's feedback factor, the feedback capacitor's share of
        the two: one half for alike capacitors, a little more than the
        stage's, which the input pair's capacitance lowers."""
        sampling = value_in(self.requirements.sampling_capacitance, "F")
        feedback = value_in(self.requirements.feedback_capacitance, "F")
        return feedback / (sampling + feedback)

    def _min_dc_gain(self) -> Quantity:
        """The static error of the stage is 1 / (A beta) of the output's
        distance from where the amplifier idles, at most half the full
        scale over A beta, within the accuracy where the gain is at least
        2^8 / beta: 54.2 dB, a limit in dB, as a use would state it."""
        gain = 0.5 / (self._accuracy() * self._feedback_factor())
        return Quantity(value=20 * math.log10(gain), unit="dB")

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
            * value_in(required.max_settling_time, "s")
        )

    def _output_range(self, condition: Condition) -> tuple[float, float]:
        """The ends of the output's range at `condition`, in volts."""
        required = self.requirements
        return (
            value_in(required.lowest_output_per_supply, "1") * condition.vdd,
            value_in(required.highest_output_per_supply, "1") * condition.vdd,
        )

    def _output_idle(self, condition: Condition) -> float:
        """Where the amplifier idles at `condition`, in volts: the middle
        of the output's range."""
        required = self.requirements
        low = value_in(required.lowest_output_per_supply, "1")
        high = value_in(required.highest_output_per_supply, "1")
        return (low + high) / 2 * condition.vdd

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
        low = value_in(required.lowest_output_per_supply, "1")
        high = value_in(required.highest_output_per_supply, "1")
        return (high - low) * condition.vdd

    def _frequency_response_bench(
        self, condition: Condition
    ) -> BenchUse[MillerOtaBench]:
        return use(
            self._bench(condition),
            MillerOtaBench.open_loop.call(self._output_idle(condition)),
        )

    @spec(pvt, measured=_frequency_response_bench)
    def test_frequency_response(self, condition: Condition, measured: OpenLoop) -> None:
        """Open-loop gain, unity-gain frequency and phase margin, driving
        the load, with the output where it idles."""
        # The gain, measured in V/V, is held to its least in dB, which its
        # report records.
        expect(Quantity(value=measured.dc_gain, unit="V/V"), "dc_gain").at_least(
            self._min_dc_gain()
        )
        expect(
            Quantity(value=measured.unity_gain_hz, unit="Hz"), "unity_gain_frequency"
        ).at_least(Quantity(value=self._min_unity_gain_hz(), unit="Hz"))
        expect(
            Quantity(value=measured.phase_margin_deg, unit="deg"), "phase_margin"
        ).at_least(self.requirements.min_phase_margin)

    @spec(pvt, measured=_frequency_response_bench)
    def test_operating_point(self, condition: Condition, measured: OpenLoop) -> None:
        """The supply current, and the offset without mismatch."""
        p = self.parameters
        bias = value_in(p.bias_current, "A")
        expected = bias * (1 + p.tail_ratio + p.source_ratio)
        supply_current = Quantity(value=measured.supply_current, unit="A")
        expect(supply_current, "supply_current").within_relative(
            Quantity(value=expected, unit="A"), _SUPPLY_CURRENT_TOLERANCE
        )
        expect(supply_current, "supply_current_budget").at_most(
            self.requirements.max_supply_current
        )
        fraction = value_in(self.requirements.max_systematic_offset_per_full_scale, "1")
        expect(Quantity(value=measured.offset, unit="V"), "systematic_offset").within(
            Quantity(value=0, unit="V"),
            Quantity(value=fraction * self._full_scale(condition), unit="V"),
        )

    def _output_low_bench(self, condition: Condition) -> BenchUse[MillerOtaBench]:
        low, _ = self._output_range(condition)
        return use(self._bench(condition), MillerOtaBench.open_loop.call(low))

    def _output_high_bench(self, condition: Condition) -> BenchUse[MillerOtaBench]:
        _, high = self._output_range(condition)
        return use(self._bench(condition), MillerOtaBench.open_loop.call(high))

    @spec(pvt, at_low=_output_low_bench, at_high=_output_high_bench)
    def test_output_swing(
        self, condition: Condition, at_low: OpenLoop, at_high: OpenLoop
    ) -> None:
        """The open-loop gain and the phase margin at the ends of the
        output's range, where the stage settles to after a step across it,
        as test_frequency_response checks them where it idles."""
        ends = {"low": at_low, "high": at_high}
        expect(
            each(
                {
                    end: Quantity(value=loop.dc_gain, unit="V/V")
                    for end, loop in ends.items()
                }
            ),
            "dc_gain_at_output_{}",
        ).at_least(self._min_dc_gain())
        expect(
            each(
                {
                    end: Quantity(value=loop.phase_margin_deg, unit="deg")
                    for end, loop in ends.items()
                }
            ),
            "phase_margin_at_output_{}",
        ).at_least(self.requirements.min_phase_margin)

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
            value_in(required.sampling_capacitance, "F"),
            value_in(required.feedback_capacitance, "F"),
            value_in(required.max_settling_time, "s"),
            self._accuracy() * self._full_scale(condition),
        )

    def _slewing_bench(self, condition: Condition) -> BenchUse[MillerOtaBench]:
        return use(
            self._bench(condition),
            MillerOtaBench.step.call(*self._step(condition)),
        )

    @spec(pvt, step=_slewing_bench)
    def test_slewing(self, condition: Condition, step: Step) -> None:
        """The stage's output steps across its range and back: it slews
        across the full scale in its share of the phase, and settles within
        half an LSB in the phase."""
        required = self.requirements
        full_scale = self._full_scale(condition)
        settling = value_in(required.max_settling_time, "s")
        slew = Quantity(value=full_scale / (_SLEWING_FRACTION * settling), unit="V/s")
        rising = Quantity(value=step.slew_rising, unit="V/s")
        falling = Quantity(value=step.slew_falling, unit="V/s")
        expect(rising, "slew_rate_rising").at_least(slew)
        expect(falling, "slew_rate_falling").at_least(slew)
        settling_rising = Quantity(value=step.settling_rising_s, unit="s")
        settling_falling = Quantity(value=step.settling_falling_s, unit="s")
        expect(settling_rising, "settling_time_rising").at_most(
            required.max_settling_time
        )
        expect(settling_falling, "settling_time_falling").at_most(
            required.max_settling_time
        )

    def _offset_bench(self, condition: Condition) -> BenchUse[MillerOtaBench]:
        return use(
            self._bench(condition),
            MillerOtaBench.offset.call(self._output_idle(condition)),
        )

    @spec(offsets=MonteCarlo(_offset_bench, samples=_SAMPLES))
    def test_offset(self, condition: Condition, offsets: Samples[float]) -> None:
        """Input-referred offset from device mismatch, over Monte Carlo
        samples at the nominal condition, with the output where it idles."""
        required = self.requirements
        full_scale = self._full_scale(condition)
        spread = value_in(required.max_offset_3sigma_per_full_scale, "1")
        systematic = value_in(required.max_systematic_offset_per_full_scale, "1")
        volts = [Quantity(value=offset, unit="V") for offset in offsets]
        expect(3 * sigma(volts), "offset_3sigma").at_most(
            Quantity(value=spread * full_scale, unit="V")
        )
        # The mean of the samples is the offset without mismatch, which its
        # 95 % bound holds to the systematic offset's limit.
        expect(abs(mean(volts)), "offset_mean").at_most(
            Quantity(value=systematic * full_scale, unit="V")
        )

    @spec()
    def test_area(self, condition: Condition) -> None:
        """The layout's area."""
        expect(Quantity(value=self.layout_size().area, unit="m^2"), "area").at_most(
            self.requirements.max_area
        )
