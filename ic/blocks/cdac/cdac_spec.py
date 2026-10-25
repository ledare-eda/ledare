"""Specification of the capacitor array."""

from __future__ import annotations

import numpy as np

from ic.blocks.cdac.cdac_bench import CdacBench
from ic.blocks.cdac.cdac_pb2 import CdacParameters, CdacRequirements
from ic.ledare import units
from ic.ledare.spec.conditions import Condition
from ic.ledare.spec.spec import BenchSamples, MonteCarlo, Spec, expect, spec

# Without mismatch, the nonlinearity is the layout's: its wiring's
# capacitance to the top plate, which adds to some bits more than others.
_MAX_SYSTEMATIC_LSB = 0.05
# The 3-sigma spread from the capacitors' mismatch.
_MAX_MISMATCH_LSB = 0.25
# At most this fraction of a step on the bottom plates is lost to the top
# plate's capacitance to the substrate.
_MIN_GAIN = 0.97
_SAMPLES = 50

# The array has no supply: what it costs is its capacitance, which the
# switched-capacitor stage in front of the converter charges every sample,
# and the SAR's switches every conversion, C V^2 for a full-scale step.
# The stage's amplifier (ic/blocks/folded_cascode, or its alternative
# ic/blocks/miller_ota) drives the array and the wiring between them as
# one load (its requirements' stage_load, from requirements/sar_adc.bzl: 1 pF
# on sky130A, 2 pF on gf180mcuD). So the array's capacitance, with its top
# plate's to vss, which comes with it, may be at most that load less this
# much for the wiring: about 1.2 mm of m3 at the 0.081 fF per um that the
# folded cascode's README measures on gf180mcuD, between blocks that are
# each less than 90 um on a side. Larger units, which match better, pay
# for their capacitance.
_WIRING_FARADS = 100e-15

# No floorplan gives the array room: it is the converter's largest block,
# and the comparator stands in its column (see ic/blocks/README.md, "Area
# and power"). The limit is its cell's area when the limit was set, 37.575
# x 47.63 um on sky130A and 57.58 x 69.38 um on gf180mcuD, with a quarter
# more: a search pays for the area that it adds beside the capacitors, and
# a change of the layout that makes the cell a little larger passes. The
# cell is at least as wide as the column that it gives the comparator and
# the preamplifier (its requirements' min_width, from
# requirements/sar_adc.bzl), which a narrower array would take from them.
_MAX_AREA_M2 = {"sky130A": 1.25 * 1790e-12, "gf180mcuD": 1.25 * 3995e-12}


class CdacSpec(Spec[CdacParameters, CdacRequirements]):
    def _bench(self, condition: Condition) -> CdacBench:
        return CdacBench(self.dut, condition, self.parameters.bits)

    @spec(benches=((_bench, CdacBench.weights.call()),))
    def test_linearity(self, condition: Condition, bench: CdacBench) -> None:
        """DNL and INL from the bits' weights, the gain, and the array's
        capacitance with its top plate's, without mismatch. Corners and
        temperature don't change the ratios: the PDKs' corners vary only
        transistors, and the capacitors' temperature coefficients scale
        every unit alike."""
        weights = bench.weights()
        expect(float(np.abs(weights.dnl()).max()), "dnl", "LSB").at_most(
            _MAX_SYSTEMATIC_LSB
        )
        expect(float(np.abs(weights.inl()).max()), "inl", "LSB").at_most(
            _MAX_SYSTEMATIC_LSB
        )
        expect(weights.gain, "gain").at_least(_MIN_GAIN)
        capacitance = weights.array + weights.parasitic
        expect(capacitance, "capacitance_budget", "F").at_most(
            self.requirements.stage_load.farads - _WIRING_FARADS
        )

    @spec()
    def test_area(self, condition: Condition) -> None:
        """The width and area of the layout that the layout generator
        draws: at least the width of the column that the array gives the
        blocks on its top edge."""
        size = self.layout_size()
        expect(size.width, "width", "m").at_least(
            units.length_m(self.requirements.min_width)
        )
        expect(size.area, "area", "m^2").at_most(_MAX_AREA_M2[self.pdk.name])

    @spec(benches=(MonteCarlo((_bench, CdacBench.weights.call()), samples=_SAMPLES),))
    def test_mismatch(
        self, condition: Condition, benches: BenchSamples[CdacBench]
    ) -> None:
        """The spread of DNL and INL from the capacitors' mismatch, at the
        code where it is largest, over Monte Carlo samples."""

        samples = [(bench.weights().dnl(), bench.weights().inl()) for bench in benches]
        dnl = np.array([dnl for dnl, _ in samples])
        inl = np.array([inl for _, inl in samples])
        expect(3 * float(dnl.std(axis=0, ddof=1).max()), "dnl_3sigma", "LSB").at_most(
            _MAX_MISMATCH_LSB
        )
        expect(3 * float(inl.std(axis=0, ddof=1).max()), "inl_3sigma", "LSB").at_most(
            _MAX_MISMATCH_LSB
        )
