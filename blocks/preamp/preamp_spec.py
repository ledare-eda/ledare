"""Specification of the preamplifier, as the input stage of the StrongARM
comparator (blocks/strongarm) in a SAR ADC.

What a use requires, what the SAR ADC states about the preamplifier and
the comparator (the column, the comparator's clock, smallest input and
offset, the load, the gain, the outputs' common mode, the large input and
the offsets) and the limits on the supply current and the area, are the
requirements (`SAR_ADC` in `blocks/cdac/requirements/sar_adc.bzl`,
and `requirements/<pdk>.txtpb`), whose comments say where each comes
from. The bandwidth and the offset's limit are derived from them.
"""

from __future__ import annotations

import numpy as np

from blocks import process
from blocks.preamp.preamp_bench import Measurements, PreampBench
from blocks.preamp.preamp_pb2 import PreampParameters, PreampRequirements
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic.schematic import Block
from ledare.spec.bench import BenchUse, use
from ledare.spec.conditions import Condition, corners, pvt, temperatures
from ledare.spec.spec import (
    Gradients,
    MonteCarlo,
    Samples,
    Spec,
    expect,
    gradient_sensitivity,
    mean,
    operating_point,
    sigma,
    spec,
)

# The tail mirrors the bias current `tail_ratio` times, so the supply
# current is the bias current times 1 + tail_ratio, unless the tail has too
# little voltage across it to be a current source.
_SUPPLY_CURRENT_TOLERANCE = 0.1

_SAMPLES = 50

# The offset that each of the gradients across the die that the specs
# assume (blocks/process.py) may cause: a tenth of the budget for the
# offset from mismatch, as the low-offset OTA's spec gives it. A gradient's
# offset adds to the random offset at each place on the die, which
# test_offset still bounds by the whole budget, so that at worst, both
# gradients in their worst directions add a fifth to it. At 10 mV/mm and
# 1 %/mm, the limits are 150 um (a uV of offset per mV/mm) and 1.5 mV per
# %/mm.
_GRADIENT_SHARE = 0.1


class PreampSpec(
    Spec[PreampParameters, PreampRequirements],
    no_activity=(
        "biased at DC: an amplifier whose supply current is its bias, which "
        "its DC states carry, balanced and steered either way"
    ),
):
    def _bench(self, condition: Condition) -> PreampBench:
        """With the inputs at half the supply, the common mode of the
        capacitor DAC's top plates in a SAR ADC."""
        return PreampBench(
            self.dut,
            condition,
            value_in(self.parameters.bias_current, "A"),
            condition.vdd / 2,
            value_in(self.requirements.load, "F"),
        )

    def _max_offset_3sigma(self) -> float:
        """The most 3-sigma offset from mismatch: a share of the
        comparator's, so that with the comparator's offset divided by the
        gain, the two together are well within the comparator's alone."""
        required = self.requirements
        return value_in(required.comparator_offset_3sigma, "V") * value_in(
            required.max_offset_3sigma_per_comparator_offset, "1"
        )

    @operating_point(typical=True)
    def inputs_equal(self, condition: Condition) -> Block:
        """The inputs equal, at half the supply, as test_operating_point
        simulates the preamplifier: where the symmetry test compares the
        drops in the wiring of its pair and loads."""
        return self._bench(condition).testbench()

    def _steered(self, condition: Condition, sign: int) -> Block:
        """The inputs held apart by the large input, half the supply
        (`large_input_per_supply`), of `sign`, as a SAR holds them while
        its residue is large, a decision period at least and the same sign
        through a run near full scale: the whole tail through one load and
        its output, the most current that each carries for longer than a
        decision (README.md, "Electromigration")."""
        large = value_in(self.requirements.large_input_per_supply, "1") * condition.vdd
        return self._bench(condition).testbench(held=sign * large)

    @operating_point(steered="inp")
    def steered_outn(self, condition: Condition) -> Block:
        """inp above inn: the whole tail through outn's load, M3."""
        return self._steered(condition, 1)

    @operating_point(steered="inn")
    def steered_outp(self, condition: Condition) -> Block:
        """inn above inp: the whole tail through outp's load, M4."""
        return self._steered(condition, -1)

    @spec(pvt, measured=(_bench, PreampBench.measure.call()))
    def test_frequency_response(
        self, condition: Condition, measured: Measurements
    ) -> None:
        """Differential gain and bandwidth, driving the load."""
        # The gain, measured in V/V, is held to the requirement in dB, which
        # its report records.
        expect(Quantity(value=measured.gain, unit="V/V"), "gain").at_least(
            self.requirements.min_gain
        )
        # The outputs settle to 1 % of a small step, 4.6 time constants, in
        # half a clock period, while the StrongARM resets: 293 MHz on
        # gf180mcuD.
        period = value_in(self.requirements.clock_period, "s")
        expect(Quantity(value=measured.bandwidth_hz, unit="Hz"), "bandwidth").at_least(
            Quantity(value=4.6 / (np.pi * period), unit="Hz")
        )

    @spec(pvt, measured=(_bench, PreampBench.measure.call()))
    def test_operating_point(
        self, condition: Condition, measured: Measurements
    ) -> None:
        """The outputs' common mode, the supply current, and the offset
        without mismatch."""
        required = self.requirements
        low = value_in(required.min_output_common_mode_per_supply, "1")
        high = value_in(required.max_output_common_mode_per_supply, "1")
        expect(
            Quantity(value=measured.output_common_mode, unit="V"), "output_common_mode"
        ).between(
            Quantity(value=low * condition.vdd, unit="V"),
            Quantity(value=high * condition.vdd, unit="V"),
        )
        bias = value_in(self.parameters.bias_current, "A")
        supply_current = Quantity(value=measured.supply_current, unit="A")
        expect(supply_current, "supply_current").within_relative(
            Quantity(value=bias * (1 + self.parameters.tail_ratio), unit="A"),
            _SUPPLY_CURRENT_TOLERANCE,
        )
        expect(supply_current, "supply_current_budget").at_most(
            required.max_supply_current
        )
        # The target in the tolerance's unit, as `within` holds them in one.
        expect(Quantity(value=measured.offset, unit="V"), "systematic_offset").within(
            Quantity(value=0, unit=required.max_systematic_offset.unit),
            required.max_systematic_offset,
        )

    @spec()
    def test_area(self, condition: Condition) -> None:
        """The width and area of the layout that the layout generator
        draws."""
        size = self.layout_size()
        expect(Quantity(value=size.width, unit="m"), "width").at_most(
            self.requirements.max_width
        )
        expect(Quantity(value=size.area, unit="m^2"), "area").at_most(
            self.requirements.max_area
        )

    def _recovery_inputs(self, condition: Condition) -> tuple[float, float, float]:
        """The clock period, the large input and the small one that
        follows it, as the recovery test steps the inputs."""
        required = self.requirements
        return (
            value_in(required.clock_period, "s"),
            value_in(required.large_input_per_supply, "1") * condition.vdd,
            value_in(required.smallest_input, "V"),
        )

    def _recovery_bench(self, condition: Condition) -> BenchUse[PreampBench]:
        return use(
            self._bench(condition),
            PreampBench.recovery.call(*self._recovery_inputs(condition)),
        )

    @spec(pvt, difference=_recovery_bench)
    def test_recovery(self, condition: Condition, difference: float) -> None:
        """After a large input for a clock period, a small one of the other
        sign still reaches the StrongARM at its next decision."""
        expect(
            Quantity(value=difference, unit="V"), "output_after_large_input"
        ).at_least(self.requirements.smallest_input)

    def _offset_bench(self, condition: Condition) -> BenchUse[PreampBench]:
        return use(self._bench(condition), PreampBench.offset.call())

    @spec(
        corners() * temperatures(-40, 27, 125),
        offsets=MonteCarlo(_offset_bench, samples=_SAMPLES),
    )
    def test_offset(self, condition: Condition, offsets: Samples[float]) -> None:
        """Input-referred offset from device mismatch, over Monte Carlo
        samples at each corner and temperature."""
        volts = [Quantity(value=offset, unit="V") for offset in offsets]
        expect(3 * sigma(volts), "offset_3sigma").at_most(
            Quantity(value=self._max_offset_3sigma(), unit="V")
        )
        expect(abs(mean(volts)), "offset_mean").at_most(
            self.requirements.max_mean_offset
        )

    @spec(offsets=Gradients((_bench, PreampBench.offset.call())))
    def test_gradient(self, condition: Condition, offsets: Samples[float]) -> None:
        """Offset per unit of a linear gradient across the die, of threshold
        and of current factor, worst over its direction, NMOS and PMOS each
        with its own (see `per_gradient`): what the input pair's quad
        cancels, which Monte Carlo mismatch doesn't model. After layout,
        the quad gives 0.40 um and 1.2 uV per %/mm, what the loads, a plain
        mirrored pair, leave; the pair drawn plain, 4.1 um and 3.9 uV per
        %/mm, a 37th of the limits or less (see README.md, "Gradients")."""
        # The offsets are in V, so the sensitivities are in V/(V/m), a
        # length, which its limit states in m, and in V/(%/mm).
        gradient = gradient_sensitivity(
            [Quantity(value=offset, unit="V") for offset in offsets]
        )
        budget = _GRADIENT_SHARE * self._max_offset_3sigma()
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
