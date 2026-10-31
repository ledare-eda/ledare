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
area, are the requirements (`requirements/ota_low_offset/<pdk>.textproto`),
whose comments say where each comes from. It is a block of its own, not a
variant of the base OTA, as it measures more (the drift over the supply,
the offset per unit of a gradient) and draws its own layout.
"""

from __future__ import annotations

from dataclasses import replace

import numpy as np

from ic.blocks import process
from ic.blocks.ota.ota_bench import OtaBench
from ic.blocks.ota.ota_pb2 import OtaLowOffsetRequirements, OtaParameters
from ic.ledare.schematic.schematic import Block
from ic.ledare.spec.bench import BenchUse, use
from ic.ledare.spec.conditions import Condition, corners, supplies, temperatures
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

# Enough samples to know the 3-sigma offset to about 7 %.
_SAMPLES = 100

# The offset that each of the gradients across the die that the specs
# assume (ic/blocks/process.py) may cause: a tenth of the offset budget for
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
            self.parameters.bias_current.amperes,
            self._reference(condition),
            self.requirements.load.farads,
        )

    @operating_point(typical=True)
    def follower(self, condition: Condition) -> Block:
        """The follower of the reference that test_operating_point measures:
        where the symmetry test compares the drops in the wiring of the
        pair and the load."""
        return self._bench(condition).follower_testbench()

    @spec(
        corners() * temperatures(-40, 27, 125),
        benches=((_bench, OtaBench.follower.call(), OtaBench.loop.call()),),
    )
    def test_frequency_response(self, condition: Condition, bench: OtaBench) -> None:
        """Open-loop gain, and the unity-gain frequency and phase margin of
        the loop, driving the load, as a follower of the reference, as the
        base OTA's spec measures them."""
        required = self.requirements
        expect(bench.follower().dc_gain_db, "dc_gain", "dB").at_least(
            required.min_dc_gain_db
        )
        loop = bench.loop()
        expect(loop.unity_gain_hz, "unity_gain_frequency", "Hz").at_least(
            required.min_unity_gain_frequency.hertz
        )
        expect(loop.phase_margin_deg, "phase_margin", "deg").at_least(
            required.min_phase_margin.degrees
        )

    def _nominal_follower(self, condition: Condition) -> BenchUse[OtaBench]:
        return use(
            self._bench(
                replace(condition, corner="tt", temperature_c=27.0, supply_scale=1.0)
            ),
            OtaBench.follower.call(),
        )

    @spec(
        corners() * temperatures(-40, 27, 125) * supplies(0.9, 1.0, 1.1),
        benches=((_bench, OtaBench.follower.call()), _nominal_follower),
    )
    def test_operating_point(
        self, condition: Condition, bench: OtaBench, nominal: OtaBench
    ) -> None:
        """The supply current, and the offset without mismatch: its value,
        and how far it is from the part the divider absorbs, its value at
        the nominal condition scaled with the supply."""
        follower = bench.follower()
        required = self.requirements
        absorbed = condition.supply_scale * nominal.follower().offset
        bias = self.parameters.bias_current.amperes
        expected = bias * (1 + self.parameters.tail_ratio)
        expect(follower.supply_current, "supply_current", "A").within_relative(
            expected, 0.2
        )
        expect(follower.supply_current, "supply_current_budget", "A").at_most(
            required.max_supply_current.amperes
        )
        expect(follower.offset, "systematic_offset", "V").within(
            0, required.max_systematic_offset.volts
        )
        expect(follower.offset - absorbed, "systematic_drift", "V").within(
            0, required.max_systematic_drift_per_reference * self._reference(condition)
        )

    @spec(
        corners() * temperatures(-40, 27, 125),
        benches=((_bench, OtaBench.transfer_curve.call(span=0.01, step=5e-05)),),
    )
    def test_output_swing(self, condition: Condition, bench: OtaBench) -> None:
        """The output range over which the open-loop gain is at least half
        its peak, around the reference."""
        # Steps of 50 uV are 11 mV of output at a gain of 47 dB, finer than
        # the base OTA's, and on sky130A's extracted netlist each curve took
        # 50 s rather than 100 s with steps of 20 uV.
        curve = bench.transfer_curve(span=10e-3, step=50e-6)
        reference = self._reference(condition)
        output_range = self.requirements.min_output_range_per_reference
        expect(curve.high, "output_high", "V").at_least((1 + output_range) * reference)
        expect(curve.low, "output_low", "V").at_most((1 - output_range) * reference)

    @spec()
    def test_area(self, condition: Condition) -> None:
        """The area of the layout that the layout generator draws."""
        expect(self.layout_size().area, "area", "m^2").at_most(
            self.requirements.max_area.square_meters
        )

    def measure_offset(self, condition: Condition, bench: OtaBench) -> float:
        return bench.follower().offset

    @spec(benches=(MonteCarlo((_bench, OtaBench.follower.call()), _SAMPLES),))
    def test_offset(self, condition: Condition, values: BenchSamples[OtaBench]) -> None:
        """Input-referred offset from device mismatch, over Monte Carlo
        samples at the nominal condition."""

        offsets = np.array(
            [self.measure_offset(bench.condition, bench) for bench in values]
        )
        required = self.requirements
        reference = self._reference(condition)
        expect(3 * sigma(offsets), "offset_3sigma", "V").at_most(
            required.max_offset_3sigma_per_reference * reference
        )
        expect(abs(mean(offsets)), "offset_mean", "V").at_most(
            required.max_systematic_offset.volts
        )

    def measure_gradient(self, condition: Condition, bench: OtaBench) -> float:
        return bench.offset()

    @spec(benches=(Gradients((_bench, OtaBench.offset.call())),))
    def test_gradient(
        self, condition: Condition, values: BenchSamples[OtaBench]
    ) -> None:
        """Offset per unit of a linear gradient across the die, of threshold
        and of current factor, worst over its direction, NMOS and PMOS each
        with its own (see `per_gradient`): what the pair's and the load's
        quads cancel, which Monte Carlo mismatch doesn't model. A plain
        pair in the quads' places gives 69.6 um on sky130A, beyond its
        limit, and 11.7 um on gf180mcuD, within it (see README.md)."""
        gradient = gradient_sensitivity(
            [self.measure_gradient(bench.condition, bench) for bench in values]
        )
        budget = (
            _GRADIENT_SHARE
            * self.requirements.max_offset_3sigma_per_reference
            * self._reference(condition)
        )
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
