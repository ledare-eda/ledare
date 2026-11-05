"""Tests of how a check holds a simulated value to a figure (holding.py):
a value's tolerance by its unit and the analysis's reltol, and a value held
to a limit."""

from __future__ import annotations

import math
import unittest

import numpy as np

from ic.ledare.layout.signoff import holding
from ic.ledare.layout.signoff.holding import MA_PER_UM, VOLTS, tolerance
from ic.ledare.sim.tolerances import STATIC_RELTOL, TRANSIENT_RELTOL, VNTOL


class ToleranceTest(unittest.TestCase):
    def test_each_value_adds_its_own(self) -> None:
        """A node's voltage, its reltol of itself and vntol; a difference of
        two nodes', both's; a current per um, its reltol of itself alone."""
        self.assertEqual(tolerance(STATIC_RELTOL, VOLTS, 1.8), 1e-6 * 1.8 + VNTOL)
        # Of a gate at 3.63 V over a source at 0 V: 1e-6 of 3.63 V and two
        # vntols.
        self.assertAlmostEqual(tolerance(STATIC_RELTOL, VOLTS, 3.63, 0.0), 5.63e-6)
        self.assertAlmostEqual(tolerance(TRANSIENT_RELTOL, VOLTS, 1.95, 0.0), 1.952e-3)
        self.assertEqual(tolerance(STATIC_RELTOL, MA_PER_UM, -0.5), 5e-7)

    def test_at_each_time(self) -> None:
        within = tolerance(
            TRANSIENT_RELTOL, VOLTS, np.array([0.0, -1.0]), np.array([2.0, 1.0])
        )
        np.testing.assert_allclose(within, [2e-3 + 2 * VNTOL, 2e-3 + 2 * VNTOL])


class HeldTest(unittest.TestCase):
    def test_over_where_beyond_its_tolerance(self) -> None:
        held = holding.held(0.5005, 0.5, 0.5005 - 1e-3)
        self.assertEqual((held.limit, held.over), (0.5, False))
        self.assertAlmostEqual(held.ratio, 1.001)
        self.assertTrue(holding.held(0.51, 0.5, 0.509).over)

    def test_a_limit_of_nothing(self) -> None:
        self.assertEqual(holding.held(0.2, 0.0, 0.1).ratio, math.inf)
        self.assertEqual(holding.held(0.0, 0.0, -1e-6).ratio, 0.0)


if __name__ == "__main__":
    unittest.main()
