"""Specification of the preamplifier, as the input stage of the StrongARM
comparator (ic/blocks/strongarm) in a SAR ADC.

What a use requires, what the SAR ADC states about the preamplifier and
the comparator (the column, the comparator's clock, smallest input and
offset, the load, the gain, the outputs' common mode, the large input and
the offsets) and the limits on the supply current and the area, are the
requirements (`SAR_ADC` in `ic/blocks/cdac/requirements/sar_adc.bzl`,
and `requirements/<pdk>.textproto`), whose comments say where each comes
from. The bandwidth and the offset's limit are derived from them.
"""

from __future__ import annotations

import numpy as np

from ic.blocks import process
from ic.blocks.preamp.preamp_bench import PreampBench
from ic.blocks.preamp.preamp_pb2 import PreampParameters, PreampRequirements
from ic.ledare import units
from ic.ledare.schematic.schematic import Block
from ic.ledare.spec.bench import BenchUse, use
from ic.ledare.spec.conditions import Condition, corners, pvt, temperatures
from ic.ledare.spec.spec import (
    BenchSamples,
    Gradients,
    MonteCarlo,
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
# assume (ic/blocks/process.py) may cause: a tenth of the budget for the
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
            self.parameters.bias_current.amperes,
            condition.vdd / 2,
            self.requirements.load.farads,
        )

    def _max_offset_3sigma(self) -> float:
        """The most 3-sigma offset from mismatch: a share of the
        comparator's, so that with the comparator's offset divided by the
        gain, the two together are well within the comparator's alone."""
        required = self.requirements
        return (
            required.comparator_offset_3sigma.volts
            * required.max_offset_3sigma_per_comparator_offset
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
        large = self.requirements.large_input_per_supply * condition.vdd
        return self._bench(condition).testbench(held=sign * large)

    @operating_point(steered="inp")
    def steered_outn(self, condition: Condition) -> Block:
        """inp above inn: the whole tail through outn's load, M3."""
        return self._steered(condition, 1)

    @operating_point(steered="inn")
    def steered_outp(self, condition: Condition) -> Block:
        """inn above inp: the whole tail through outp's load, M4."""
        return self._steered(condition, -1)

    @spec(pvt, benches=((_bench, PreampBench.measure.call()),))
    def test_frequency_response(self, condition: Condition, bench: PreampBench) -> None:
        """Differential gain and bandwidth, driving the load."""
        measured = bench.measure()
        expect(measured.gain_db, "gain", "dB").at_least(self.requirements.min_gain_db)
        # The outputs settle to 1 % of a small step, 4.6 time constants, in
        # half a clock period, while the StrongARM resets: 293 MHz on
        # gf180mcuD.
        expect(measured.bandwidth_hz, "bandwidth", "Hz").at_least(
            4.6 / (np.pi * self.requirements.clock_period.seconds)
        )

    @spec(pvt, benches=((_bench, PreampBench.measure.call()),))
    def test_operating_point(self, condition: Condition, bench: PreampBench) -> None:
        """The outputs' common mode, the supply current, and the offset
        without mismatch."""
        required = self.requirements
        measured = bench.measure()
        expect(measured.output_common_mode, "output_common_mode", "V").between(
            required.min_output_common_mode_per_supply * condition.vdd,
            required.max_output_common_mode_per_supply * condition.vdd,
        )
        bias = self.parameters.bias_current.amperes
        expect(measured.supply_current, "supply_current", "A").within_relative(
            bias * (1 + self.parameters.tail_ratio), _SUPPLY_CURRENT_TOLERANCE
        )
        expect(measured.supply_current, "supply_current_budget", "A").at_most(
            required.max_supply_current.amperes
        )
        expect(measured.offset, "systematic_offset", "V").within(
            0, required.max_systematic_offset.volts
        )

    @spec()
    def test_area(self, condition: Condition) -> None:
        """The width and area of the layout that the layout generator
        draws."""
        size = self.layout_size()
        expect(size.width, "width", "m").at_most(
            units.length_m(self.requirements.max_width)
        )
        expect(size.area, "area", "m^2").at_most(
            self.requirements.max_area.square_meters
        )

    def _recovery_inputs(self, condition: Condition) -> tuple[float, float, float]:
        """The clock period, the large input and the small one that
        follows it, as the recovery test steps the inputs."""
        required = self.requirements
        return (
            required.clock_period.seconds,
            required.large_input_per_supply * condition.vdd,
            required.smallest_input.volts,
        )

    def _recovery_bench(self, condition: Condition) -> BenchUse[PreampBench]:
        return use(
            self._bench(condition),
            PreampBench.recovery.call(*self._recovery_inputs(condition)),
        )

    @spec(pvt, benches=(_recovery_bench,))
    def test_recovery(self, condition: Condition, bench: PreampBench) -> None:
        """After a large input for a clock period, a small one of the other
        sign still reaches the StrongARM at its next decision."""
        period, large, small = self._recovery_inputs(condition)
        difference = bench.recovery(period, large, small)
        expect(difference, "output_after_large_input", "V").at_least(small)

    def _offset_bench(self, condition: Condition) -> BenchUse[PreampBench]:
        return use(self._bench(condition), PreampBench.offset.call())

    @spec(
        corners() * temperatures(-40, 27, 125),
        benches=(MonteCarlo(_offset_bench, samples=_SAMPLES),),
    )
    def test_offset(
        self, condition: Condition, samples: BenchSamples[PreampBench]
    ) -> None:
        """Input-referred offset from device mismatch, over Monte Carlo
        samples at each corner and temperature."""

        offsets = np.array([bench.offset() for bench in samples])
        expect(3 * sigma(offsets), "offset_3sigma", "V").at_most(
            self._max_offset_3sigma()
        )
        expect(abs(mean(offsets)), "offset_mean", "V").at_most(
            self.requirements.max_mean_offset.volts
        )

    def measure_gradient(self, condition: Condition, bench: PreampBench) -> float:
        return bench.offset()

    @spec(benches=(Gradients((_bench, PreampBench.offset.call())),))
    def test_gradient(
        self, condition: Condition, values: BenchSamples[PreampBench]
    ) -> None:
        """Offset per unit of a linear gradient across the die, of threshold
        and of current factor, worst over its direction, NMOS and PMOS each
        with its own (see `per_gradient`): what the input pair's quad
        cancels, which Monte Carlo mismatch doesn't model. After layout,
        the quad gives 0.40 um and 1.2 uV per %/mm, what the loads, a plain
        mirrored pair, leave; the pair drawn plain, 4.1 um and 3.9 uV per
        %/mm, a 37th of the limits or less (see README.md, "Gradients")."""
        gradient = gradient_sensitivity(
            [self.measure_gradient(bench.condition, bench) for bench in values]
        )
        budget = _GRADIENT_SHARE * self._max_offset_3sigma()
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
