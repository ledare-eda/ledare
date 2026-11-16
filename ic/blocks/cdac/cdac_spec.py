"""Specification of the capacitor array.

What a use requires, the SAR ADC's budget and the limits on the
nonlinearity, the gain, the spread from mismatch, the capacitance and the
area, are the requirements (`requirements/<pdk>.txtpb` and `requirements/sar_adc.bzl`),
whose comments say where each comes from.
"""

from __future__ import annotations

import numpy as np

from ic.blocks.cdac.cdac_bench import CdacBench, Weights
from ic.blocks.cdac.cdac_pb2 import CdacParameters, CdacRequirements
from ic.ledare import units
from ic.ledare.spec.conditions import Condition
from ic.ledare.spec.spec import (
    MonteCarlo,
    Samples,
    Spec,
    each,
    every,
    expect,
    sigma,
    spec,
)

_SAMPLES = 50


class CdacSpec(
    Spec[CdacParameters, CdacRequirements],
    no_operating_point="capacitors only: no DC current",
    no_activity="its plates switch when its parent drives them",
):
    def _bench(self, condition: Condition) -> CdacBench:
        return CdacBench(self.dut, condition, self.parameters.bits)

    @spec(weights=(_bench, CdacBench.weights.call()))
    def test_linearity(self, condition: Condition, weights: Weights) -> None:
        """DNL and INL from the bits' weights, the gain, and the array's
        capacitance with its top plate's, without mismatch. Corners and
        temperature don't change the ratios: the PDKs' corners vary only
        transistors, and the capacitors' temperature coefficients scale
        every unit alike."""
        required = self.requirements
        # A step's DNL is named by the code that it reaches, from 1, as INL
        # is by its code.
        expect(every(np.abs(weights.dnl()), start=1), "dnl", "LSB").at_most(
            required.max_systematic_lsb
        )
        expect(every(np.abs(weights.inl())), "inl", "LSB").at_most(
            required.max_systematic_lsb
        )
        expect(weights.gain, "gain").at_least(required.min_gain)
        # The stage's amplifier drives the array and the wiring between them
        # as one load, so the array's capacitance, with its top plate's to
        # vss, which comes with it, may be at most that load less the
        # wiring's share.
        capacitance = weights.array + weights.parasitic
        expect(capacitance, "capacitance_budget", "F").at_most(
            required.stage_load.farads - required.wiring_capacitance.farads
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
        expect(size.area, "area", "m^2").at_most(
            self.requirements.max_area.square_meters
        )

    @spec(weights=MonteCarlo((_bench, CdacBench.weights.call()), samples=_SAMPLES))
    def test_mismatch(self, condition: Condition, weights: Samples[Weights]) -> None:
        """The spread of DNL and INL from the capacitors' mismatch at every
        code, over Monte Carlo samples."""
        samples = [(sample.dnl(), sample.inl()) for sample in weights]
        dnl = np.array([dnl for dnl, _ in samples])
        inl = np.array([inl for _, inl in samples])
        # A step's DNL is named by the code that it reaches, from 1.
        spreads = {
            "dnl": every([3 * sigma(dnl[:, k]) for k in range(dnl.shape[1])], start=1),
            "inl": every(3 * sigma(inl[:, k]) for k in range(inl.shape[1])),
        }
        expect(each(spreads), "{}_3sigma", "LSB").at_most(
            self.requirements.max_mismatch_3sigma_lsb
        )
