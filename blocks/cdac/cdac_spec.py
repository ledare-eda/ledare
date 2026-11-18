"""Specification of the capacitor array.

What a use requires, the SAR ADC's budget and the limits on the
nonlinearity, the gain, the spread from mismatch, the capacitance and the
area, are the requirements (`requirements/<pdk>.txtpb` and `requirements/sar_adc.bzl`),
whose comments say where each comes from.
"""

from __future__ import annotations

from collections.abc import Iterable

import numpy as np

from blocks.cdac.cdac_bench import CdacBench, Weights
from blocks.cdac.cdac_pb2 import CdacParameters, CdacRequirements
from ledare.quantity.quantity import Quantity, value_in
from ledare.spec.conditions import Condition
from ledare.spec.spec import (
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


def _lsb(values: Iterable[float]) -> list[Quantity]:
    """`values`, numbers in LSB, as the bench computes DNL and INL, as
    quantities."""
    return [Quantity(value=float(value), unit="LSB") for value in values]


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
        expect(every(_lsb(np.abs(weights.dnl())), start=1), "dnl").at_most(
            required.max_systematic
        )
        expect(every(_lsb(np.abs(weights.inl()))), "inl").at_most(
            required.max_systematic
        )
        expect(Quantity(value=weights.gain, unit="V/V"), "gain").at_least(
            required.min_gain
        )
        # The stage's amplifier drives the array and the wiring between them
        # as one load, so the array's capacitance, with its top plate's to
        # vss, which comes with it, may be at most that load less the
        # wiring's share.
        capacitance = Quantity(value=weights.array + weights.parasitic, unit="F")
        budget = value_in(required.stage_load, "F") - value_in(
            required.wiring_capacitance, "F"
        )
        expect(capacitance, "capacitance_budget").at_most(
            Quantity(value=budget, unit="F")
        )

    @spec()
    def test_area(self, condition: Condition) -> None:
        """The width and area of the layout that the layout generator
        draws: at least the width of the column that the array gives the
        blocks on its top edge."""
        size = self.layout_size()
        expect(Quantity(value=size.width, unit="m"), "width").at_least(
            self.requirements.min_width
        )
        expect(Quantity(value=size.area, unit="m^2"), "area").at_most(
            self.requirements.max_area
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
            "dnl": every(
                [3 * sigma(_lsb(dnl[:, k])) for k in range(dnl.shape[1])], start=1
            ),
            "inl": every(3 * sigma(_lsb(inl[:, k])) for k in range(inl.shape[1])),
        }
        expect(each(spreads), "{}_3sigma").at_most(
            self.requirements.max_mismatch_3sigma
        )
