"""Specification of the preamplifier, as the input stage of the StrongARM
comparator (ic/blocks/strongarm) in a SAR ADC."""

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
    spec,
)

# The StrongARM's clock period, as its spec has it, in seconds.
_CLOCK_PERIOD_S = {"sky130A": 2e-9, "gf180mcuD": 5e-9}

# The load on each output, in farads: the StrongARM's input, with room for
# the wiring between the two. Its input is the gate of an input transistor,
# whose capacitance is largest while it evaluates, W L Cox and the
# overlaps: 16 x 0.3 um on sky130A, 41 fF, and 12 x 0.5 um on gf180mcuD,
# 29 fF (measured by AC analysis of the StrongARM's schematic with its clock
# high, at tt and 27 C; with it low, 15 and 9 fF).
_LOAD_FARADS = {"sky130A": 50e-15, "gf180mcuD": 40e-15}

# The outputs settle to 1 % of a small step, 4.6 time constants, in half a
# clock period, while the StrongARM resets: 732 MHz on sky130A, 293 MHz on
# gf180mcuD.
_MIN_BANDWIDTH_HZ = {
    pdk: 4.6 / (np.pi * period) for pdk, period in _CLOCK_PERIOD_S.items()
}

# The gain divides the StrongARM's offset and noise, referred to the
# preamplifier's input. The StrongARM's offset grows with its inputs' common
# mode: its spec limits it to 30 mV at half the supply, and on gf180mcuD it
# is 36 mV at 0.72 of the supply, the top of these outputs' common mode.
# With at least 10 dB and the offset limit below, the two together are then
# at most 19 mV, against the StrongARM's 36 mV alone.
_MIN_GAIN_DB = 10.0

# The outputs' common mode, as fractions of the supply: the StrongARM's
# input range, which its spec checks from 0.5 to 0.8 of the supply.
_OUTPUT_COMMON_MODE = (0.5, 0.8)

# The tail mirrors the bias current `tail_ratio` times, so the supply
# current is the bias current times 1 + tail_ratio, unless the tail has too
# little voltage across it to be a current source.
_SUPPLY_CURRENT_TOLERANCE = 0.1

# A large input, as a fraction of the supply, followed by a small one of
# the other sign, as in a SAR conversion: with a fully differential DAC
# whose references are the supply, the inputs differ by up to the supply,
# and a residue near zero follows at most half of it (an input just under
# half the full scale, from which the MSB's step leaves a residue just past
# zero); a longer run of large inputs ends in a smaller one. The small
# input, in volts, is the one the StrongARM's spec resolves, which is also
# how far the outputs must differ at its next decision, half a period
# later.
_LARGE_INPUT = 0.5
_SMALL_INPUT = 5e-3

# Half the StrongARM's limit, 30 mV, so that with the StrongARM's offset
# divided by the gain, the two together are well within the StrongARM's
# alone.
_MAX_OFFSET_3SIGMA = 15e-3
# Without mismatch, the layout's asymmetry; the schematic has none.
_MAX_SYSTEMATIC_OFFSET = 1e-3
# The mean of the Monte Carlo samples is known to the offset's standard
# deviation over the square root of their number, about 0.55 mV.
_MAX_MEAN_OFFSET = 3e-3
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

# The supply current that the preamplifier may draw, in amperes: the
# 168 uA that the parameter file chose for gain and recovery (a 144 uA
# tail from 24 uA of bias), within the 10 % that its check against the
# parameters' bias allows, as the OTAs' 30 uA is held to 33 uA. That check
# says that the tail is a current source; this limit is what the
# preamplifier may cost, which a larger bias would otherwise pass. The
# block has sizes for gf180mcuD only.
_MAX_SUPPLY_CURRENT = {"gf180mcuD": 1.1 * 168e-6}

# In a SAR ADC, the capacitor array's top plates join the preamplifier's
# inputs, and its outputs the comparator's, which stands on the array's
# top edge (ic/blocks/strongarm, "Pins"): so the preamplifier stands
# between them, in the array's column, no wider than the column (its
# requirements' max_width, from ic/blocks/cdac/requirements/sar_adc.bzl: 57.58
# um on gf180mcuD), which the array's spec holds the array to at least. No
# floorplan gives the preamplifier more room than that. The limit on its
# area is its cell's area when the limit was set, 22.50 x 28.37 um, with a
# quarter more: a search pays for the area that it adds, and a change of
# the rows engine that makes cells a little larger passes.
_MAX_AREA_M2 = {"gf180mcuD": 1.25 * 638e-12}


class PreampSpec(Spec[PreampParameters, PreampRequirements]):
    def _bench(self, condition: Condition) -> PreampBench:
        """With the inputs at half the supply, the common mode of the
        capacitor DAC's top plates in a SAR ADC."""
        return PreampBench(
            self.dut,
            condition,
            self.parameters.bias_current.amperes,
            condition.vdd / 2,
            _LOAD_FARADS[self.pdk.name],
        )

    def operating_point(self, condition: Condition) -> Block:
        """The inputs equal, at half the supply, as test_operating_point
        simulates the preamplifier: where the symmetry test compares the
        drops in the wiring of its pair and loads."""
        return self._bench(condition).testbench()

    @spec(pvt, benches=((_bench, PreampBench.measure.call()),))
    def test_frequency_response(self, condition: Condition, bench: PreampBench) -> None:
        """Differential gain and bandwidth, driving the load."""
        measured = bench.measure()
        expect(measured.gain_db, "gain", "dB").at_least(_MIN_GAIN_DB)
        expect(measured.bandwidth_hz, "bandwidth", "Hz").at_least(
            _MIN_BANDWIDTH_HZ[self.pdk.name]
        )

    @spec(pvt, benches=((_bench, PreampBench.measure.call()),))
    def test_operating_point(self, condition: Condition, bench: PreampBench) -> None:
        """The outputs' common mode, the supply current, and the offset
        without mismatch."""
        measured = bench.measure()
        low, high = _OUTPUT_COMMON_MODE
        expect(measured.output_common_mode, "output_common_mode", "V").between(
            low * condition.vdd, high * condition.vdd
        )
        bias = self.parameters.bias_current.amperes
        expect(measured.supply_current, "supply_current", "A").within_relative(
            bias * (1 + self.parameters.tail_ratio), _SUPPLY_CURRENT_TOLERANCE
        )
        expect(measured.supply_current, "supply_current_budget", "A").at_most(
            _MAX_SUPPLY_CURRENT[self.pdk.name]
        )
        expect(measured.offset, "systematic_offset", "V").within(
            0, _MAX_SYSTEMATIC_OFFSET
        )

    @spec()
    def test_area(self, condition: Condition) -> None:
        """The width and area of the layout that the layout generator
        draws."""
        size = self.layout_size()
        expect(size.width, "width", "m").at_most(
            units.length_m(self.requirements.max_width)
        )
        expect(size.area, "area", "m^2").at_most(_MAX_AREA_M2[self.pdk.name])

    def _recovery_bench(self, condition: Condition) -> BenchUse[PreampBench]:
        return use(
            self._bench(condition),
            PreampBench.recovery.call(
                _CLOCK_PERIOD_S[self.pdk.name],
                _LARGE_INPUT * condition.vdd,
                _SMALL_INPUT,
            ),
        )

    @spec(pvt, benches=(_recovery_bench,))
    def test_recovery(self, condition: Condition, bench: PreampBench) -> None:
        """After a large input for a clock period, a small one of the other
        sign still reaches the StrongARM at its next decision."""
        difference = bench.recovery(
            _CLOCK_PERIOD_S[self.pdk.name],
            _LARGE_INPUT * condition.vdd,
            _SMALL_INPUT,
        )
        expect(difference, "output_after_large_input", "V").at_least(_SMALL_INPUT)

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
        expect(3 * float(np.std(offsets, ddof=1)), "offset_3sigma", "V").at_most(
            _MAX_OFFSET_3SIGMA
        )
        expect(abs(float(np.mean(offsets))), "offset_mean", "V").at_most(
            _MAX_MEAN_OFFSET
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
        budget = _GRADIENT_SHARE * _MAX_OFFSET_3SIGMA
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
