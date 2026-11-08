"""The SKY130 preamplifier driving the StrongARM's input load.

What a use requires, what the SAR ADC states about the preamplifier and
the comparator (the column, the comparator's clock, smallest input and
offset, the load, the gain, the outputs' common mode, the large input and
the offsets) and the limits on the supply current and the area, are the
requirements (`SAR_ADC` in `ic/blocks/cdac/requirements/sar_adc.bzl`,
and `requirements/<pdk>.txtpb`), whose comments say where each comes
from: the preamplifier's (ic/blocks/preamp), on sky130A. The bandwidth and
the offset's limit are derived from them.
"""

from __future__ import annotations

import numpy as np

from ic.blocks import process
from ic.blocks.preamp.preamp_bench import PreampBench
from ic.blocks.resistor_preamp.resistor_preamp_bench import ResistorPreampBench
from ic.blocks.resistor_preamp.resistor_preamp_pb2 import (
    ResistorPreampParameters,
    ResistorPreampRequirements,
)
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
# current is the bias current times 1 + tail_ratio, within this fraction,
# unless the tail has too little voltage across it to be a current source.
# 12.5 % rather than the preamplifier's 10 % (ic/blocks/preamp): after
# layout on sky130A, where each extracted finger's mobility takes its
# diffusion's stress (tools/ngspice/README.md, "Patches"), the tail's
# fingers, which stand otherwise in their rows than the reference's, carry
# more than eight times its current, 501 uA at worst against 450 uA's
# 495 (README.md, "Supply current after layout").
_SUPPLY_CURRENT_TOLERANCE = 0.125

# The share of the offset budget that each gradient across the die may
# take, as in every spec.
_GRADIENT_SHARE = 0.1


class ResistorPreampSpec(
    Spec[ResistorPreampParameters, ResistorPreampRequirements],
    no_activity=(
        "biased at DC: an amplifier whose supply current is its bias, which "
        "its DC states carry, balanced and steered either way"
    ),
):
    def _bench(self, condition: Condition) -> ResistorPreampBench:
        return ResistorPreampBench(
            self.dut,
            condition,
            self.parameters.bias_current.amperes,
            condition.vdd / 2,
            self.requirements.load.farads,
        )

    def _max_offset_3sigma(self) -> float:
        """The most 3-sigma offset from mismatch: a share of the
        comparator's, as for the preamplifier (ic/blocks/preamp)."""
        required = self.requirements
        return (
            required.comparator_offset_3sigma.volts
            * required.max_offset_3sigma_per_comparator_offset
        )

    @operating_point(typical=True)
    def inputs_equal(self, condition: Condition) -> Block:
        return self._bench(condition).testbench()

    def _steered(self, condition: Condition, sign: int) -> Block:
        """The inputs held apart by the large input, the SAR's half of the
        supply, which steers the whole tail through one load, as a SAR
        holds them while its residue is large: the most current that each
        load and output carries for longer than a decision."""
        large = self.requirements.large_input_per_supply * condition.vdd
        return self._bench(condition).testbench(held=sign * large)

    @operating_point(steered="inp")
    def steered_outn(self, condition: Condition) -> Block:
        """inp above inn: the whole tail through outn's load, R1."""
        return self._steered(condition, 1)

    @operating_point(steered="inn")
    def steered_outp(self, condition: Condition) -> Block:
        """inn above inp: the whole tail through outp's load, R2."""
        return self._steered(condition, -1)

    @spec(pvt, benches=((_bench, PreampBench.measure.call()),))
    def test_frequency_response(self, condition: Condition, bench: PreampBench) -> None:
        measured = bench.measure()
        expect(measured.gain_db, "gain", "dB").at_least(self.requirements.min_gain_db)
        # The outputs settle to 1 % of a small step, 4.6 time constants, in
        # half a clock period, while the StrongARM resets.
        expect(measured.bandwidth_hz, "bandwidth", "Hz").at_least(
            4.6 / (np.pi * self.requirements.clock_period.seconds)
        )

    @spec(pvt, benches=((_bench, PreampBench.measure.call()),))
    def test_operating_point(self, condition: Condition, bench: PreampBench) -> None:
        required = self.requirements
        measured = bench.measure()
        expect(measured.output_common_mode, "output_common_mode", "V").between(
            required.min_output_common_mode_per_supply * condition.vdd,
            required.max_output_common_mode_per_supply * condition.vdd,
        )
        expect(measured.supply_current, "supply_current", "A").within_relative(
            self.parameters.bias_current.amperes * (1 + self.parameters.tail_ratio),
            _SUPPLY_CURRENT_TOLERANCE,
        )
        expect(measured.supply_current, "supply_current_budget", "A").at_most(
            required.max_supply_current.amperes
        )
        expect(measured.offset, "systematic_offset", "V").within(
            0, required.max_systematic_offset.volts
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

    def _recovery(self, condition: Condition) -> BenchUse[ResistorPreampBench]:
        return use(
            self._bench(condition),
            ResistorPreampBench.checked_recovery.call(
                *self._recovery_inputs(condition)
            ),
        )

    @spec(pvt, benches=(_recovery,))
    def test_recovery(self, condition: Condition, bench: ResistorPreampBench) -> None:
        period, large, small = self._recovery_inputs(condition)
        result = bench.checked_recovery(period, large, small)
        expect(result.output, "output_after_large_input", "V").at_least(small)
        for name, (low, high) in result.nodes.items():
            expect(low, name + "_recovery_min", "V").at_least(0)
            expect(high, name + "_recovery_max", "V").at_most(condition.vdd)

    def _offset(self, condition: Condition) -> BenchUse[PreampBench]:
        return use(self._bench(condition), PreampBench.offset.call())

    @spec(
        corners() * temperatures(-40, 27, 125),
        benches=(MonteCarlo(_offset, samples=50),),
    )
    def test_offset(
        self, condition: Condition, samples: BenchSamples[PreampBench]
    ) -> None:
        values = np.array([bench.offset() for bench in samples])
        expect(3 * sigma(values), "offset_3sigma", "V").at_most(
            self._max_offset_3sigma()
        )
        expect(abs(mean(values)), "offset_mean", "V").at_most(
            self.requirements.max_mean_offset.volts
        )

    @spec(benches=(Gradients((_bench, PreampBench.offset.call())),))
    def test_gradient(
        self, condition: Condition, values: BenchSamples[PreampBench]
    ) -> None:
        sensitivity = gradient_sensitivity([bench.offset() for bench in values])
        offset = self._max_offset_3sigma()
        expect(
            sensitivity.threshold.worst, "offset_per_threshold_gradient", "m"
        ).at_most(
            _GRADIENT_SHARE
            * offset
            / process.THRESHOLD_GRADIENT_V_PER_M[self.pdk.name],
        )
        expect(
            sensitivity.current_factor.worst,
            "offset_per_current_factor_gradient",
            "V/(%/mm)",
        ).at_most(
            _GRADIENT_SHARE
            * offset
            / process.CURRENT_FACTOR_GRADIENT_PERCENT_PER_MM[self.pdk.name],
        )

    def _headroom(self, condition: Condition) -> BenchUse[ResistorPreampBench]:
        return use(
            self._bench(condition),
            ResistorPreampBench.headroom.call(),
        )

    @spec(pvt, benches=(_headroom,))
    def test_bias_headroom(
        self, condition: Condition, bench: ResistorPreampBench
    ) -> None:
        for name, voltage in bench.headroom().items():
            expect(voltage, name + "_voltage", "V").between(0, condition.vdd)

    @spec()
    def test_area(self, condition: Condition) -> None:
        size = self.layout_size()
        expect(size.width, "width", "m").at_most(
            units.length_m(self.requirements.max_width)
        )
        expect(size.area, "area", "m^2").at_most(
            self.requirements.max_area.square_meters
        )
