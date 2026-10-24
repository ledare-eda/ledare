"""Specification of ota_low_offset: the five-transistor OTA sized for a low
offset from mismatch.

The OTA is a unity-gain buffer for the reference of a ratiometric 8-bit
ADC: half the supply, divided from it by resistors, which sets the ADC's
full scale. Its offset is a gain error of the ADC, which the spec keeps
within an LSB at full scale: half an LSB, 0.2 % of the reference, for the
offset from mismatch, and the other half for how far the offset without
mismatch moves with the supply, the corner and the temperature. It drives
10 pF from the base OTA's supply current (`ota_spec.py`). See README.md.
"""

from __future__ import annotations

from dataclasses import replace

import numpy as np

from ic.blocks import process
from ic.blocks.ota.ota_bench import OtaBench
from ic.blocks.ota.ota_pb2 import OtaParameters
from ic.ledare.parameters_pb2 import NoRequirements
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
    spec,
)

# The load, in farads: 10 pF on the reference node (about 5000 um^2 of
# MIM capacitor on either PDK), chosen for the phase margin: at 1 pF,
# every size that met the offset on sky130A had 41 to 58 degrees at the
# worst condition. It stands in for the node's capacitance; it isn't a
# decoupling capacitor that the ADC could draw its conversions' charge
# from while the buffer only restores it between them. That would have to
# hold the reference within half an LSB through a conversion by itself,
# which takes hundreds of times the ADC's capacitor array (an 8-bit array
# of `ic/blocks/cdac`'s unit capacitors is 5.1 pF on sky130A and 14 pF on
# gf180mcuD). The spec doesn't model the conversions.
_LOAD_FARADS = 10e-12

# Half an LSB of an 8-bit ADC whose full scale is the reference, at 3
# sigma, as a fraction of the reference: 1.76 mV on sky130A, 3.22 mV on
# gf180mcuD.
_MAX_OFFSET_3SIGMA = 1 / 512
# Without mismatch, the follower's offset is its error from the OTA's
# finite gain and the difference between the mirror's diode voltage and
# the output. At the nominal condition it is the same in every part, so
# the divider that makes the reference can be drawn to absorb it, as a
# fraction of the supply, which the divider's output follows. What it
# can't absorb is how far the offset moves from that over the supply
# (10 % either way), corners and temperatures, which gets the other half
# LSB, so that the two together are within an LSB. The offset itself is
# bounded as the base OTA's is.
_MAX_SYSTEMATIC_DRIFT = _MAX_OFFSET_3SIGMA
_MAX_SYSTEMATIC_OFFSET = 5e-3
# Enough samples to know the 3-sigma offset to about 7 %.
_SAMPLES = 100

# The supply current the OTA may draw, in amperes: the base OTA's 30 uA,
# within the 10 % by which its tail and bias currents vary, so that the
# offset comes from sizing, not from current.
_MAX_SUPPLY_CURRENT = 33e-6

# The base OTA's limits: the follower's static error from the finite gain
# is part of its systematic offset, which the limits above bound.
_MIN_DC_GAIN_DB = {"sky130A": 40.0, "gf180mcuD": 45.0}
# The base OTA's limit, 10 MHz into 1 pF, at ten times the load: the sizes
# for a low offset may not give up the base OTA's transconductance. No
# conversion sets it, as the spec doesn't model them.
_MIN_UNITY_GAIN_HZ = 1e6
_MIN_PHASE_MARGIN_DEG = 60.0

# The output must still amplify 10 % either side of the reference, room
# for the reference's tolerance and the buffer's offset.
_OUTPUT_RANGE = 0.1

# No use gives the buffer room: the ADC's reference is described, but not
# where it goes. The limit is its cell's area when the limit was set,
# 85.09 x 41.56 um on sky130A and 27.96 x 36.93 um on gf180mcuD, with a
# quarter more: a search pays for the area that it adds, which a lower
# offset tends to want, and a change of the rows engine that makes cells
# a little larger passes.
_MAX_AREA_M2 = {"sky130A": 1.25 * 3536e-12, "gf180mcuD": 1.25 * 1033e-12}

# The offset that each of the gradients across the die that the specs
# assume (ic/blocks/process.py) may cause: a tenth of the offset budget for
# mismatch, half an LSB. A gradient's offset adds to the random offset at
# each place on the die, which test_offset still bounds by the whole
# budget, so that at worst, both gradients in their worst directions add a
# fifth to it. At 10 mV/mm and 1 %/mm, each limit, an offset per unit of
# gradient, is 32.2 um (a uV of offset per mV/mm) and 322 uV per %/mm on
# gf180mcuD, 17.6 um and 176 uV per %/mm on sky130A.
_GRADIENT_SHARE = 0.1


class OtaLowOffsetSpec(Spec[OtaParameters, NoRequirements]):
    def _reference(self, condition: Condition) -> float:
        return condition.vdd / 2

    def _bench(self, condition: Condition) -> OtaBench:
        return OtaBench(
            self.dut,
            condition,
            self.parameters.bias_current.amperes,
            self._reference(condition),
            _LOAD_FARADS,
        )

    def operating_point(self, condition: Condition) -> Block:
        """The follower of the reference that test_operating_point measures:
        where the symmetry test compares the drops in the wiring of the
        pair and the load."""
        return self._bench(condition).follower_testbench()

    @spec(
        corners() * temperatures(-40, 27, 125),
        benches=((_bench, OtaBench.follower.call()),),
    )
    def test_frequency_response(self, condition: Condition, bench: OtaBench) -> None:
        """Open-loop gain, unity-gain frequency and phase margin, driving
        the load, as a follower of the reference."""
        follower = bench.follower()
        expect(follower.dc_gain_db, "dc_gain", "dB").at_least(
            _MIN_DC_GAIN_DB[self.pdk.name]
        )
        expect(follower.unity_gain_hz, "unity_gain_frequency", "Hz").at_least(
            _MIN_UNITY_GAIN_HZ
        )
        expect(follower.phase_margin_deg, "phase_margin", "deg").at_least(
            _MIN_PHASE_MARGIN_DEG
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
        absorbed = condition.supply_scale * nominal.follower().offset
        bias = self.parameters.bias_current.amperes
        expected = bias * (1 + self.parameters.tail_ratio)
        expect(follower.supply_current, "supply_current", "A").within_relative(
            expected, 0.2
        )
        expect(follower.supply_current, "supply_current_budget", "A").at_most(
            _MAX_SUPPLY_CURRENT
        )
        expect(follower.offset, "systematic_offset", "V").within(
            0, _MAX_SYSTEMATIC_OFFSET
        )
        expect(follower.offset - absorbed, "systematic_drift", "V").within(
            0, _MAX_SYSTEMATIC_DRIFT * self._reference(condition)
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
        expect(curve.high, "output_high", "V").at_least((1 + _OUTPUT_RANGE) * reference)
        expect(curve.low, "output_low", "V").at_most((1 - _OUTPUT_RANGE) * reference)

    @spec()
    def test_area(self, condition: Condition) -> None:
        """The area of the layout that the layout generator draws."""
        expect(self.layout_size().area, "area", "m^2").at_most(
            _MAX_AREA_M2[self.pdk.name]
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
        reference = self._reference(condition)
        expect(3 * float(np.std(offsets, ddof=1)), "offset_3sigma", "V").at_most(
            _MAX_OFFSET_3SIGMA * reference
        )
        expect(abs(float(np.mean(offsets))), "offset_mean", "V").at_most(
            _MAX_SYSTEMATIC_OFFSET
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
        limit, and 11.8 um on gf180mcuD, within it (see README.md)."""
        gradient = gradient_sensitivity(
            [self.measure_gradient(bench.condition, bench) for bench in values]
        )
        budget = _GRADIENT_SHARE * _MAX_OFFSET_3SIGMA * self._reference(condition)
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
