# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests for measurements on simulation results."""

from __future__ import annotations

import math
import unittest

import numpy as np

from ledare.spec.measurements import analysis


class AnalysisTest(unittest.TestCase):
    def test_crossings(self) -> None:
        x = np.linspace(0, 2 * math.pi, 1001)
        y = np.sin(x)
        self.assertAlmostEqual(analysis.crossing(x, y, 0.5, "rising"), math.pi / 6, 3)
        falling = analysis.crossings(x, y, 0.5, "falling")
        self.assertEqual(len(falling), 1)
        self.assertAlmostEqual(falling[0], 5 * math.pi / 6, 3)
        with self.assertRaises(ValueError):
            analysis.crossing(x, y, 2.0)

    def test_cutoff_of_first_order_lowpass(self) -> None:
        f = np.logspace(0, 6, 601)
        fc = 1234.0
        h = 10 / (1 + 1j * f / fc)  # gain 10, not 1
        self.assertAlmostEqual(analysis.cutoff_frequency(f, h) / fc, 1, delta=0.01)

    def test_settling_time(self) -> None:
        t = np.linspace(0, 10, 10001)
        y = 1 - np.exp(-t)
        settled = analysis.settling_time(t, y, 1.0, 0.01)
        self.assertAlmostEqual(settled, math.log(100), delta=0.01)
        self.assertEqual(analysis.settling_time(t, np.ones_like(t), 1.0, 0.1), 0.0)
        self.assertEqual(analysis.settling_time(t, t, 1.0, 0.1), math.inf)

    def test_integral(self) -> None:
        x = np.linspace(0, math.pi, 1001)
        self.assertAlmostEqual(analysis.integral(x, np.sin(x), 0, math.pi), 2, 5)
        # The ends between samples are interpolated.
        self.assertAlmostEqual(analysis.integral([0, 1, 2], [0, 2, 4], 0.5, 1.5), 2)
        self.assertAlmostEqual(analysis.integral([0, 1], [3, 3], 0.25, 0.75), 1.5)
        # Of each step, its ends' between samples too.
        np.testing.assert_allclose(
            analysis.step_integrals([0, 1, 2], [0, 2, 4], 0.5, 1.5), [0.75, 1.25]
        )

    def test_driven_charges_of_a_current_that_rings(self) -> None:
        """A current that alternates about its value on every step, as the
        trapezoidal rule rings after an ideal edge, drives its value's
        charge, not half of the ringing's: about 1 uA, about -1 uA, which
        drives nothing, and about nothing."""
        t = np.linspace(0, 1.5e-9, 201)
        ringing = 95e-6 * (-1.0) ** np.arange(len(t))
        for value, charge in ((1e-6, 1.5e-15), (-1e-6, 0.0), (0.0, 0.0)):
            with self.subTest(value=value):
                current = value + ringing
                charges = analysis.driven_charges(t, current, 0, 1.5e-9)
                self.assertEqual(len(charges), 200)
                self.assertAlmostEqual(float(np.sum(charges)), charge, delta=1e-24)
                # The samples more than 0 alone add half of its amplitude.
                self.assertGreater(
                    analysis.integral(t, np.maximum(current, 0), 0, 1.5e-9), 70e-15
                )

    def test_driven_charges_of_a_smooth_current(self) -> None:
        """A current that doesn't ring drives the charge of its samples more
        than 0, and gets no credit for what the circuit gives back: of two
        periods of a sine, the charge of its two positive halves, 2 each."""
        t = np.linspace(0, 4 * math.pi, 801)
        # Its zeros are between samples.
        current = np.sin(t - 0.004)
        driven = float(np.sum(analysis.driven_charges(t, current, 0, 4 * math.pi)))
        self.assertAlmostEqual(driven, 4, delta=4e-4)
        samples = analysis.integral(t, np.maximum(current, 0), 0, 4 * math.pi)
        self.assertAlmostEqual(driven, samples, delta=4e-4)

    def test_regeneration_offset(self) -> None:
        # A latch that regenerates from its input less its offset, with a
        # gain of 3 ahead of it, in cycles of 1 ns that start at 0.5 ns: the
        # difference grows as exp(t / 20 ps) until it saturates at 1 V, and
        # the cycles' inputs are -1, 0 and 1 mV.
        starts = [0.5e-9, 1.5e-9, 2.5e-9]
        inputs = [-1e-3, 0.0, 1e-3]
        t = np.linspace(0, 3e-9, 30001)

        def outputs(offset: float) -> np.ndarray:
            difference = np.zeros_like(t)
            for start, x in zip(starts, inputs):
                inside = (t >= start) & (t < start + 0.5e-9)
                grown = 3 * (x - offset) * np.exp((t[inside] - start) / 20e-12)
                difference[inside] = np.clip(grown, -1, 1)
            return difference

        for offset in (37e-6, -0.6e-3):
            found = analysis.regeneration_offset(
                t, outputs(offset), starts, inputs, 0.05, 0.5e-9
            )
            self.assertAlmostEqual(found, offset, delta=1e-9)
            # Two cycles give the same line.
            found = analysis.regeneration_offset(
                t, outputs(offset), starts[::2], inputs[::2], 0.05, 0.5e-9
            )
            self.assertAlmostEqual(found, offset, delta=1e-9)
        # The time is the earliest at which a cycle's difference reaches the
        # level: at 0.8 mV, the -1 mV cycle's, when the 1 mV cycle's is a
        # ninth of it. At the time when the 1 mV cycle's reached 0.2 V, the
        # -1 mV cycle's would have been 1.8 V, beyond the latch's 1 V.
        found = analysis.regeneration_offset(
            t, outputs(0.8e-3), starts, inputs, 0.2, 0.5e-9
        )
        self.assertAlmostEqual(found, 0.8e-3, delta=1e-9)
        # An offset outside the inputs would be extrapolated.
        with self.assertRaises(ValueError):
            analysis.regeneration_offset(
                t, outputs(1.5e-3), starts, inputs, 0.05, 0.5e-9
            )
        # No cycle's difference reaches 2 V.
        with self.assertRaises(ValueError):
            analysis.regeneration_offset(t, outputs(0.0), starts, inputs, 2.0, 0.5e-9)

    def test_value_at_and_db(self) -> None:
        self.assertAlmostEqual(analysis.value_at([0, 1], [0, 10], 0.25), 2.5)
        np.testing.assert_allclose(analysis.db([10, 0.1]), [20, -20])


if __name__ == "__main__":
    unittest.main()
