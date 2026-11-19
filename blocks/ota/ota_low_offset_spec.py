"""Specification of ota_low_offset: the five-transistor OTA sized for a low
offset from mismatch.

The OTA is a unity-gain buffer for the reference of a ratiometric 8-bit
ADC: half the supply, divided from it by resistors, which sets the ADC's
full scale. Its offset is a gain error of the ADC, which the spec keeps
within an LSB at full scale: half an LSB, 0.2 % of the reference, for the
offset from mismatch, and the other half for how far the offset without
mismatch moves with the supply, the corner and the temperature. It drives
10 pF from the base OTA's supply current (`ota_spec.py`). See README.md.

What a use requires, the load and the limits on the gain, the bandwidth,
the offsets and their drift, the output range, the supply current and the
area, are the requirements (`requirements/ota_low_offset/<pdk>.txtpb`),
whose comments say where each comes from. It is a block of its own, not a
variant of the base OTA, as it measures more (the drift over the supply,
the offset per unit of a gradient) and draws its own layout.
"""

from __future__ import annotations

from dataclasses import replace

from blocks import process
from blocks.ota.ota_bench import OtaBench
from blocks.ota.ota_pb2 import (
    Loop,
    OtaLowOffsetRequirements,
    OtaParameters,
    TransferCurve,
)
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic.schematic import Block
from ledare.spec.bench import BenchUse, use
from ledare.spec.conditions import Condition, corners, supplies, temperatures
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

# Enough samples to know the 3-sigma offset to about 7 %.
_SAMPLES = 100

# The offset that each of the gradients across the die that the specs
# assume (blocks/process.py) may cause: a tenth of the offset budget for
# mismatch, half an LSB, the share that every spec gives a gradient. A
# gradient's offset adds to the random offset at each place on the die,
# which test_offset still bounds by the whole budget, so that at worst,
# both gradients in their worst directions add a fifth to it. At 10 mV/mm
# and 1 %/mm, each limit, an offset per unit of gradient, is 32.2 um (a uV
# of offset per mV/mm) and 322 uV per %/mm on gf180mcuD, 17.6 um and
# 176 uV per %/mm on sky130A.
_GRADIENT_SHARE = 0.1


class OtaLowOffsetSpec(
    Spec[OtaParameters, OtaLowOffsetRequirements],
    no_activity=(
        "biased at DC: an amplifier whose supply current is its bias, which "
        "its DC state carries"
    ),
    no_steering=(
        "the buffer of a DC reference: its inputs stay balanced, but for the "
        "array's brief kicks"
    ),
):
    def _reference(self, condition: Condition) -> float:
        return condition.vdd / 2

    def _bench(self, condition: Condition) -> OtaBench:
        return OtaBench(
            self.dut,
            condition,
            value_in(self.parameters.bias_current, "A"),
            self._reference(condition),
            value_in(self.requirements.load, "F"),
        )

    @operating_point(typical=True)
    def follower(self, condition: Condition) -> Block:
        """The follower of the reference that test_operating_point measures:
        where the symmetry test compares the drops in the wiring of the
        pair and the load."""
        return self._bench(condition).follower_testbench()

    @spec(
        corners() * temperatures(-40, 27, 125),
        dc_gain=(_bench, OtaBench.dc_gain.call()),
        loop=(_bench, OtaBench.loop.call()),
    )
    def test_frequency_response(
        self, condition: Condition, dc_gain: Quantity, loop: Loop
    ) -> None:
        """Open-loop gain, and the unity-gain frequency and phase margin of
        the loop, driving the load, as a follower of the reference, as the
        base OTA's spec measures them."""
        required = self.requirements
        expect(dc_gain, "dc_gain").at_least(required.min_dc_gain)
        expect(loop.unity_gain_frequency, "unity_gain_frequency").at_least(
            required.min_unity_gain_frequency
        )
        expect(loop.phase_margin, "phase_margin").at_least(required.min_phase_margin)

    def _drift_bench(self, condition: Condition) -> BenchUse[OtaBench]:
        nominal = replace(condition, corner="tt", temperature_c=27.0, supply_scale=1.0)
        bench = self._bench(condition)
        return use(
            bench,
            bench.systematic_drift(nominal_common_mode=self._reference(nominal)),
        )

    @spec(
        corners() * temperatures(-40, 27, 125) * supplies(0.9, 1.0, 1.1),
        supply_current=(_bench, OtaBench.supply_current.call()),
        offset=(_bench, OtaBench.offset.call()),
        systematic_drift=_drift_bench,
    )
    def test_operating_point(
        self,
        condition: Condition,
        supply_current: Quantity,
        offset: Quantity,
        systematic_drift: Quantity,
    ) -> None:
        """The supply current, and the offset without mismatch: its value,
        and how far it is from the part the divider absorbs, its value at
        the nominal condition scaled with the supply."""
        required = self.requirements
        bias = value_in(self.parameters.bias_current, "A")
        expected = Quantity(value=bias * (1 + self.parameters.tail_ratio), unit="A")
        expect(supply_current, "supply_current").within_relative(expected, 0.2)
        expect(supply_current, "supply_current_budget").at_most(
            required.max_supply_current
        )
        # The target in the tolerance's unit, as `within` holds them in one.
        expect(offset, "systematic_offset").within(
            Quantity(value=0, unit=required.max_systematic_offset.unit),
            required.max_systematic_offset,
        )
        drift = value_in(
            required.max_systematic_drift_per_reference, "1"
        ) * self._reference(condition)
        expect(
            systematic_drift,
            "systematic_drift",
        ).within(Quantity(value=0, unit="V"), Quantity(value=drift, unit="V"))

    def _swing_bench(self, condition: Condition) -> BenchUse[OtaBench]:
        """The bench's open-loop transfer curve about its common mode, the
        reference."""
        # Steps of 50 uV are 11 mV of output at a gain of 47 dB, finer than
        # the base OTA's, and on sky130A's extracted netlist each curve took
        # 50 s rather than 100 s with steps of 20 uV.
        bench = self._bench(condition)
        return use(bench, bench.transfer_curve(span=0.01, step=5e-05))

    @spec(corners() * temperatures(-40, 27, 125), curve=_swing_bench)
    def test_output_swing(self, condition: Condition, curve: TransferCurve) -> None:
        """The output range over which the open-loop gain is at least half
        its peak, around the reference."""
        reference = self._reference(condition)
        output_range = value_in(self.requirements.min_output_range_per_reference, "1")
        expect(curve.high, "output_high").at_least(
            Quantity(value=(1 + output_range) * reference, unit="V")
        )
        expect(curve.low, "output_low").at_most(
            Quantity(value=(1 - output_range) * reference, unit="V")
        )

    @spec()
    def test_area(self, condition: Condition) -> None:
        """The area of the layout that the layout generator draws."""
        expect(self.layout_size().area, "area").at_most(self.requirements.max_area)

    @spec(offsets=MonteCarlo((_bench, OtaBench.offset.call()), _SAMPLES))
    def test_offset(self, condition: Condition, offsets: Samples[Quantity]) -> None:
        """Input-referred offset from device mismatch, over Monte Carlo
        samples at the nominal condition."""
        required = self.requirements
        reference = self._reference(condition)
        fraction = value_in(required.max_offset_3sigma_per_reference, "1")
        expect(3 * sigma(offsets), "offset_3sigma").at_most(
            Quantity(value=fraction * reference, unit="V")
        )
        expect(abs(mean(offsets)), "offset_mean").at_most(
            required.max_systematic_offset
        )

    @spec(offsets=Gradients((_bench, OtaBench.offset.call())))
    def test_gradient(self, condition: Condition, offsets: Samples[Quantity]) -> None:
        """Offset per unit of a linear gradient across the die, of threshold
        and of current factor, worst over its direction, NMOS and PMOS each
        with its own (see `per_gradient`): what the pair's and the load's
        quads cancel, which Monte Carlo mismatch doesn't model. A plain
        pair in the quads' places gives 69.6 um on sky130A, beyond its
        limit, and 11.7 um on gf180mcuD, within it (see README.md)."""
        # The offsets are in V, so the sensitivities are in V/(V/m), a
        # length, which its limit states in m, and in V/(%/mm).
        gradient = gradient_sensitivity(list(offsets))
        budget = (
            _GRADIENT_SHARE
            * value_in(self.requirements.max_offset_3sigma_per_reference, "1")
            * self._reference(condition)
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
