"""Tests of the mismatch that Monte Carlo samples deal by device."""

from __future__ import annotations

import math
import statistics
import unittest
from statistics import NormalDist

from ic.ledare.sim import mismatch
from ic.ledare.sim.mismatch import Dealer, Draw


class MismatchTest(unittest.TestCase):
    def test_values_depend_on_the_seed_and_the_identity_alone(self) -> None:
        identity = mismatch.unit("DUT/X1/M1", 3, "vth0")
        self.assertEqual(identity, "DUT/X1/M1#3:vth0")
        value = mismatch.normal(7, identity)
        self.assertEqual(value, mismatch.normal(7, identity))
        self.assertNotEqual(value, mismatch.normal(8, identity))
        self.assertNotEqual(value, mismatch.normal(7, "DUT/X1/M1#2:vth0"))

    def test_values_are_standard_normal(self) -> None:
        values = [mismatch.normal(seed, "M1#0:vth0") for seed in range(1, 4001)]
        self.assertAlmostEqual(statistics.fmean(values), 0, delta=0.05)
        self.assertAlmostEqual(statistics.stdev(values), 1, delta=0.03)

    def test_a_device_is_its_units_sum_over_the_root_of_their_number(self) -> None:
        units = tuple(mismatch.unit("M1", i, "vth0") for i in range(4))
        draw = Draw("ledare_mm_0", units)
        expected = sum(mismatch.normal(5, u) for u in units) / 2
        self.assertTrue(math.isclose(draw.value(5), expected, rel_tol=1e-11))
        # Rounded to 12 significant digits, as the deck writes it.
        self.assertEqual(draw.value(5), float(f"{draw.value(5):.12g}"))
        # Still standard normal.
        values = [draw.value(seed) for seed in range(1, 2001)]
        self.assertAlmostEqual(statistics.stdev(values), 1, delta=0.05)

    def test_the_uniform_value_never_reaches_one(self) -> None:
        """At the hash's largest and smallest values, which a 64-bit uniform
        would round to 1.0 and to 0, where the inverse normal raises."""
        top, bottom = (2**52 - 1 + 0.5) / 2**52, 0.5 / 2**52
        self.assertLess(top, 1.0)
        self.assertGreater(bottom, 0.0)
        self.assertTrue(math.isfinite(NormalDist().inv_cdf(top)))
        self.assertTrue(math.isfinite(NormalDist().inv_cdf(bottom)))

    def test_a_dealer_names_each_draw(self) -> None:
        dealer = Dealer()
        self.assertEqual(dealer.deal(["M1#0:vth0"]), "{ledare_mm_0}")
        self.assertEqual(dealer.deal(["M2#0:vth0"]), "{ledare_mm_1}")
        self.assertEqual(
            [d.parameter for d in dealer.draws], ["ledare_mm_0", "ledare_mm_1"]
        )
        with self.assertRaises(ValueError):
            dealer.deal([])


if __name__ == "__main__":
    unittest.main()
