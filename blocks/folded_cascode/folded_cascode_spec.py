"""Specification of the folded-cascode OTA, as the amplifier of a
switched-capacitor sample-and-hold in front of a SAR ADC; see README.md.

What a use requires, what the SAR ADC states about the stage (its load,
the converter's resolution, the settling time, the capacitors, the
output's range, the offset as fractions of it and the phase margin) and
the limits on the supply current and the area, are the requirements
(`SAR_ADC` in `blocks/cdac/requirements/sar_adc.bzl`, and
`requirements/<pdk>.txtpb`), whose comments say where each comes
from. The least gain and unity-gain frequency are derived from them.
"""

from __future__ import annotations

import math

from blocks import process
from blocks.folded_cascode.folded_cascode_bench import (
    FoldedCascodeBench,
    OpenLoop,
    Settling,
)
from blocks.folded_cascode.folded_cascode_pb2 import (
    FoldedCascodeParameters,
    FoldedCascodeRequirements,
)
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic.schematic import Block
from ledare.spec.bench import BenchUse, use
from ledare.spec.conditions import Condition, pvt
from ledare.spec.spec import (
    Activity,
    Gradients,
    MonteCarlo,
    Samples,
    Spec,
    activity,
    expect,
    gradient_sensitivity,
    mean,
    operating_point,
    sigma,
    spec,
)

# The inputs' common mode, the stage's virtual ground, as a fraction of the
# supply: low, where the PMOS input pair's tail has room to work.
_INPUT_LEVEL = {"sky130A": 0.15, "gf180mcuD": 0.3}

# The sinks and the bias branches set the supply current, as copies of the
# bias current's diode, unless one is starved of voltage.
_SUPPLY_CURRENT_TOLERANCE = 0.2

_SAMPLES = 50

# The offset that each of the gradients across the die that the specs
# assume (blocks/process.py) may cause: a tenth of the budget for the
# offset from mismatch, as the low-offset OTA's spec gives it. A gradient's
# offset adds to the random offset at each place on the die, which
# test_offset still bounds by the whole budget, so that at worst, both
# gradients in their worst directions add a fifth to it. At 10 mV/mm and
# 1 %/mm, and the nominal supply's full scale, 1.65 V, the limits are
# 165 um (a uV of offset per mV/mm) and 1.65 mV per %/mm.
_GRADIENT_SHARE = 0.1


class FoldedCascodeSpec(
    Spec[FoldedCascodeParameters, FoldedCascodeRequirements],
):
    def _bench(self, condition: Condition) -> FoldedCascodeBench:
        return FoldedCascodeBench(
            self.dut,
            condition,
            value_in(self.parameters.bias_current, "A"),
            _INPUT_LEVEL[self.pdk.name] * condition.vdd,
            # The load: the SAR's capacitor array, which samples the
            # stage's output, with its wiring, 1 pF on sky130A and 2 pF on
            # gf180mcuD (blocks/cdac/requirements/sar_adc.bzl). The array is
            # 0.64 pF and 1.74 pF, and its spec holds its capacitance, with its
            # top plate's to vss, 100 fF below the load, for the wiring.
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
        distance from where the amplifier idles, in the middle of the
        output's range, so at most half the full scale over A beta. It
        changes with the gain A, which falls towards the ends of the range,
        and is within the accuracy where the gain is at least 2^8 / beta:
        54.2 dB, a limit in dB, as a use would state it."""
        gain = 0.5 / (self._accuracy() * self._feedback_factor())
        return Quantity(value=20 * math.log10(gain), unit="dB")

    def _min_unity_gain_hz(self) -> float:
        """Settling linearly to the accuracy takes ln(2^9) = 6.2 time
        constants of the closed loop, 1 / (2 pi beta f_u): with the whole
        settling time for it, f_u is at least 39.7 MHz. That is with beta =
        0.5 and the load alone; in the stage, beta is a little less (the
        input pair's capacitance), and the output also carries the feedback
        capacitor in series with the sampling capacitor and the pair, so it
        settles more slowly than this suggests. Slewing takes part of the
        time too. The settling test measures both."""
        return math.log(1 / self._accuracy()) / (
            2
            * math.pi
            * self._feedback_factor()
            * value_in(self.requirements.max_settling_time, "s")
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
        down in turn, as the settling test steps it, without pause: two
        periods of two phases, the first from the initial operating point.
        While it slews, the tail runs through one side of the input pair,
        each side in turn, and the output's branch carries what charges the
        load, which no DC state has. The PDK's limits hold a current by its
        average over the period, which each side's slewing both ways in
        turn keeps at its balanced current, so this, not a state with the
        inputs held apart, is what the use wears: held apart, open loop, a
        loop saturated for good, which the stage's input range keeps it
        from, puts 1.30 of the limit through the mirror's side's `via2`
        cuts (f1, p1 and x), which carry 0.62 of it over this period
        (README.md, "Electromigration")."""
        low, high, sampling, feedback, phase, _ = self._settling_step(condition)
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
    ) -> BenchUse[FoldedCascodeBench]:
        return use(
            self._bench(condition),
            FoldedCascodeBench.open_loop.call(self._output_idle(condition)),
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
        bias = value_in(self.parameters.bias_current, "A")
        # The sinks, and three bias branches besides the bias current's own.
        expected = bias * (2 * self.parameters.sink_ratio + 4)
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

    @spec()
    def test_area(self, condition: Condition) -> None:
        """The area of the layout that the layout generator draws."""
        expect(Quantity(value=self.layout_size().area, unit="m^2"), "area").at_most(
            self.requirements.max_area
        )

    def _output_low_bench(self, condition: Condition) -> BenchUse[FoldedCascodeBench]:
        low, _ = self._output_range(condition)
        return use(self._bench(condition), FoldedCascodeBench.open_loop.call(low))

    def _output_high_bench(self, condition: Condition) -> BenchUse[FoldedCascodeBench]:
        _, high = self._output_range(condition)
        return use(self._bench(condition), FoldedCascodeBench.open_loop.call(high))

    @spec(pvt, at_low=_output_low_bench, at_high=_output_high_bench)
    def test_output_swing(
        self, condition: Condition, at_low: OpenLoop, at_high: OpenLoop
    ) -> None:
        """The open-loop gain at the ends of the output's range."""
        expect(
            Quantity(value=at_low.dc_gain, unit="V/V"), "dc_gain_at_output_low"
        ).at_least(self._min_dc_gain())
        expect(
            Quantity(value=at_high.dc_gain, unit="V/V"), "dc_gain_at_output_high"
        ).at_least(self._min_dc_gain())

    def _settling_step(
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

    def _settling_bench(self, condition: Condition) -> BenchUse[FoldedCascodeBench]:
        return use(
            self._bench(condition),
            FoldedCascodeBench.settling.call(*self._settling_step(condition)),
        )

    @spec(pvt, settling=_settling_bench)
    def test_settling(self, condition: Condition, settling: Settling) -> None:
        """The stage's output steps across its range and back, and settles
        within half an LSB in the settling time."""
        limit = self.requirements.max_settling_time
        rising = Quantity(value=settling.rising_s, unit="s")
        falling = Quantity(value=settling.falling_s, unit="s")
        expect(rising, "settling_time_rising").at_most(limit)
        expect(falling, "settling_time_falling").at_most(limit)

    def _offset_bench(self, condition: Condition) -> BenchUse[FoldedCascodeBench]:
        return use(
            self._bench(condition),
            FoldedCascodeBench.offset.call(self._output_idle(condition)),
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

    def _gradient_bench(self, condition: Condition) -> BenchUse[FoldedCascodeBench]:
        return use(
            self._bench(condition),
            FoldedCascodeBench.offset.call(self._output_idle(condition)),
        )

    @spec(offsets=Gradients(_gradient_bench))
    def test_gradient(self, condition: Condition, offsets: Samples[float]) -> None:
        """Offset per unit of a linear gradient across the die, of threshold
        and of current factor, worst over its direction, NMOS and PMOS each
        with its own (see `per_gradient`), with the output where it idles:
        what the input pair's, the sinks' and the mirror's common centroids
        cancel, which Monte Carlo mismatch doesn't model. After layout, the
        common centroids give 0.21 um and 0.21 uV per %/mm; the three pairs
        drawn plain, 51 um and 54 uV per %/mm, which pass the limits by
        3.3 and 31 times (see README.md, "Gradients")."""
        # The offsets are in V, so the sensitivities are in V/(V/m), a
        # length, which its limit states in m, and in V/(%/mm).
        gradient = gradient_sensitivity(
            [Quantity(value=offset, unit="V") for offset in offsets]
        )
        budget = (
            _GRADIENT_SHARE
            * value_in(self.requirements.max_offset_3sigma_per_full_scale, "1")
            * self._full_scale(condition)
        )
        threshold = budget / process.THRESHOLD_GRADIENT_V_PER_M[self.pdk.name]
        current_factor = (
            budget / process.CURRENT_FACTOR_GRADIENT_PERCENT_PER_MM[self.pdk.name]
        )
        expect(gradient.threshold.worst, "offset_per_threshold_gradient").at_most(
            Quantity(value=threshold, unit="m")
        )
        expect(
            gradient.current_factor.worst, "offset_per_current_factor_gradient"
        ).at_most(Quantity(value=current_factor, unit="V/(%/mm)"))
