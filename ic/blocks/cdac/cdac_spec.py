"""Specification of the capacitor array."""

from __future__ import annotations

import numpy as np

from ic.blocks.cdac.cdac_bench import CdacBench, Weights
from ic.blocks.cdac.cdac_pb2 import CdacParams
from ic.ledare.spec.conditions import Condition
from ic.ledare.spec.spec import Spec, evaluate, expect, spec

# Without mismatch, the nonlinearity is the layout's: its wiring's
# capacitance to the top plate, which adds to some bits more than others.
_MAX_SYSTEMATIC_LSB = 0.05
# The 3-sigma spread from the capacitors' mismatch.
_MAX_MISMATCH_LSB = 0.25
# At most this fraction of a step on the bottom plates is lost to the top
# plate's capacitance to the substrate.
_MIN_GAIN = 0.97
_SAMPLES = 50


class CdacSpec(Spec[CdacParams]):
    def _weights(self, condition: Condition) -> Weights:
        return CdacBench(self.dut, condition, self.params.bits).weights()

    @spec()
    def test_linearity(self, condition: Condition) -> None:
        """DNL and INL from the bits' weights, and the gain, without
        mismatch. Corners and temperature don't change the ratios: the
        PDKs' corners vary only transistors, and the capacitors' temperature
        coefficients scale every unit alike."""
        weights = self._weights(condition)
        expect(float(np.abs(weights.dnl()).max()), "dnl", "LSB").at_most(
            _MAX_SYSTEMATIC_LSB
        )
        expect(float(np.abs(weights.inl()).max()), "inl", "LSB").at_most(
            _MAX_SYSTEMATIC_LSB
        )
        expect(weights.gain, "gain").at_least(_MIN_GAIN)

    @spec()
    def test_mismatch(self, condition: Condition) -> None:
        """The spread of DNL and INL from the capacitors' mismatch, at the
        code where it is largest, over Monte Carlo samples."""

        def nonlinearity(sample: Condition) -> tuple[np.ndarray, np.ndarray]:
            weights = self._weights(sample)
            return weights.dnl(), weights.inl()

        samples = evaluate(nonlinearity, condition.monte_carlo(_SAMPLES))
        dnl = np.array([dnl for dnl, _ in samples])
        inl = np.array([inl for _, inl in samples])
        expect(3 * float(dnl.std(axis=0, ddof=1).max()), "dnl_3sigma", "LSB").at_most(
            _MAX_MISMATCH_LSB
        )
        expect(3 * float(inl.std(axis=0, ddof=1).max()), "inl_3sigma", "LSB").at_most(
            _MAX_MISMATCH_LSB
        )
