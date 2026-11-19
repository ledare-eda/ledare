"""The SKY130 preamplifier driving the StrongARM's input load.

What a use requires, what the SAR ADC states about the preamplifier and
the comparator (the column, the comparator's clock, smallest input and
offset, the load, the gain, the outputs' common mode, the large input and
the offsets) and the limits on the supply current and the area, are the
requirements (`SAR_ADC` in `blocks/cdac/requirements/sar_adc.bzl`,
and `requirements/<pdk>.txtpb`), whose comments say where each comes
from: the preamplifier's (blocks/preamp), on sky130A. The bandwidth and
the offset's limit are derived from them.
"""

from __future__ import annotations

import numpy as np

from blocks import process
from blocks.preamp.preamp_bench import PreampBench
from blocks.preamp.preamp_pb2 import Measurements
from blocks.resistor_preamp.resistor_preamp_bench import ResistorPreampBench
from blocks.resistor_preamp.resistor_preamp_pb2 import (
    Headroom,
    Recovery,
    ResistorPreampParameters,
    ResistorPreampRequirements,
)
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic.schematic import Block
from ledare.spec.bench import BenchUse, use
from ledare.spec.conditions import Condition, corners, pvt, temperatures
from ledare.spec.spec import (
    Gradients,
    MonteCarlo,
    Samples,
    Spec,
    each,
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
# 12.5 % rather than the preamplifier's 10 % (blocks/preamp): after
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
            value_in(self.parameters.bias_current, "A"),
            condition.vdd / 2,
            value_in(self.requirements.load, "F"),
        )

    def _measured(self, condition: Condition) -> BenchUse[PreampBench]:
        """The operating point, the frequency response and the offset, about
        the bench's common mode, which it binds."""
        bench = self._bench(condition)
        return use(bench, bench.measure())

    def _max_offset_3sigma(self) -> float:
        """The most 3-sigma offset from mismatch: a share of the
        comparator's, as for the preamplifier (blocks/preamp)."""
        required = self.requirements
        return value_in(required.comparator_offset_3sigma, "V") * value_in(
            required.max_offset_3sigma_per_comparator_offset, "1"
        )

    @operating_point(typical=True)
    def inputs_equal(self, condition: Condition) -> Block:
        return self._bench(condition).testbench()

    def _steered(self, condition: Condition, sign: int) -> Block:
        """The inputs held apart by the large input, the SAR's half of the
        supply, which steers the whole tail through one load, as a SAR
        holds them while its residue is large: the most current that each
        load and output carries for longer than a decision."""
        large = value_in(self.requirements.large_input_per_supply, "1") * condition.vdd
        return self._bench(condition).testbench(held=sign * large)

    @operating_point(steered="inp")
    def steered_outn(self, condition: Condition) -> Block:
        """inp above inn: the whole tail through outn's load, R1."""
        return self._steered(condition, 1)

    @operating_point(steered="inn")
    def steered_outp(self, condition: Condition) -> Block:
        """inn above inp: the whole tail through outp's load, R2."""
        return self._steered(condition, -1)

    @spec(pvt, measured=_measured)
    def test_frequency_response(
        self, condition: Condition, measured: Measurements
    ) -> None:
        # The gain, measured in V/V, is held to the requirement in dB, which
        # its report records.
        expect(measured.gain, "gain").at_least(self.requirements.min_gain)
        # The outputs settle to 1 % of a small step, 4.6 time constants, in
        # half a clock period, while the StrongARM resets.
        period = value_in(self.requirements.clock_period, "s")
        expect(measured.bandwidth, "bandwidth").at_least(
            Quantity(value=4.6 / (np.pi * period), unit="Hz")
        )

    @spec(pvt, measured=_measured)
    def test_operating_point(
        self, condition: Condition, measured: Measurements
    ) -> None:
        required = self.requirements
        low = value_in(required.min_output_common_mode_per_supply, "1")
        high = value_in(required.max_output_common_mode_per_supply, "1")
        expect(measured.output_common_mode, "output_common_mode").between(
            Quantity(value=low * condition.vdd, unit="V"),
            Quantity(value=high * condition.vdd, unit="V"),
        )
        bias = value_in(self.parameters.bias_current, "A")
        expect(measured.supply_current, "supply_current").within_relative(
            Quantity(value=bias * (1 + self.parameters.tail_ratio), unit="A"),
            _SUPPLY_CURRENT_TOLERANCE,
        )
        expect(measured.supply_current, "supply_current_budget").at_most(
            required.max_supply_current
        )
        # The target in the tolerance's unit, as `within` holds them in one.
        expect(measured.offset, "systematic_offset").within(
            Quantity(value=0, unit=required.max_systematic_offset.unit),
            required.max_systematic_offset,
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

    def _recovery(self, condition: Condition) -> BenchUse[ResistorPreampBench]:
        return use(
            self._bench(condition),
            ResistorPreampBench.checked_recovery.call(
                *self._recovery_inputs(condition)
            ),
        )

    @spec(pvt, result=_recovery)
    def test_recovery(self, condition: Condition, result: Recovery) -> None:
        expect(result.output, "output_after_large_input").at_least(
            self.requirements.smallest_input
        )
        # A map has no order: its nodes by name, so that each run's report
        # records them in one.
        nodes = sorted(result.nodes.items())
        lows = {name: node.low for name, node in nodes}
        highs = {name: node.high for name, node in nodes}
        expect(each(lows), "{}_recovery_min").at_least(Quantity(value=0, unit="V"))
        expect(each(highs), "{}_recovery_max").at_most(
            Quantity(value=condition.vdd, unit="V")
        )

    def _offset(self, condition: Condition) -> BenchUse[PreampBench]:
        """The offset alone, about the bench's common mode, which it
        binds."""
        bench = self._bench(condition)
        return use(bench, bench.offset())

    @spec(
        corners() * temperatures(-40, 27, 125),
        offsets=MonteCarlo(_offset, samples=50),
    )
    def test_offset(self, condition: Condition, offsets: Samples[Quantity]) -> None:
        expect(3 * sigma(offsets), "offset_3sigma").at_most(
            Quantity(value=self._max_offset_3sigma(), unit="V")
        )
        expect(abs(mean(offsets)), "offset_mean").at_most(
            self.requirements.max_mean_offset
        )

    @spec(offsets=Gradients(_offset))
    def test_gradient(self, condition: Condition, offsets: Samples[Quantity]) -> None:
        # The offsets are in V, so the sensitivities are in V/(V/m), a
        # length, which its limit states in m, and in V/(%/mm).
        sensitivity = gradient_sensitivity(offsets)
        budget = _GRADIENT_SHARE * self._max_offset_3sigma()
        threshold = budget / process.THRESHOLD_GRADIENT_V_PER_M[self.pdk.name]
        current_factor = (
            budget / process.CURRENT_FACTOR_GRADIENT_PERCENT_PER_MM[self.pdk.name]
        )
        expect(sensitivity.threshold.worst, "offset_per_threshold_gradient").at_most(
            Quantity(value=threshold, unit="m")
        )
        expect(
            sensitivity.current_factor.worst, "offset_per_current_factor_gradient"
        ).at_most(Quantity(value=current_factor, unit="V/(%/mm)"))

    def _headroom(self, condition: Condition) -> BenchUse[ResistorPreampBench]:
        return use(
            self._bench(condition),
            ResistorPreampBench.headroom.call(),
        )

    @spec(pvt, headroom=_headroom)
    def test_bias_headroom(self, condition: Condition, headroom: Headroom) -> None:
        # By node's name, as test_recovery reads its map.
        voltages = dict(sorted(headroom.voltages.items()))
        expect(each(voltages), "{}_voltage").between(
            Quantity(value=0, unit="V"), Quantity(value=condition.vdd, unit="V")
        )

    @spec()
    def test_area(self, condition: Condition) -> None:
        size = self.layout_size()
        expect(size.width, "width").at_most(self.requirements.max_width)
        expect(size.area, "area").at_most(self.requirements.max_area)
