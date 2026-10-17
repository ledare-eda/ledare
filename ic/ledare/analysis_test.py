"""Tests for measurements on simulation results."""

from __future__ import annotations

import math
import unittest

import numpy as np

from ic.ledare import analysis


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

    def test_value_at_and_db(self) -> None:
        self.assertAlmostEqual(analysis.value_at([0, 1], [0, 10], 0.25), 2.5)
        np.testing.assert_allclose(analysis.db([10, 0.1]), [20, -20])


if __name__ == "__main__":
    unittest.main()
