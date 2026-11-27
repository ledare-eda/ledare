"""Tests ties.py: two figures tied, and places listed from the largest
down, each next the first of those tied with the largest left."""

from __future__ import annotations

import unittest

from ledare.signoff.electromigration import ties


class TiesTest(unittest.TestCase):
    def test_the_order_of_places(self) -> None:
        """From the largest down, each next the first by position of those
        tied with the largest left; a figure that isn't finite ties only
        with itself."""
        value = [0.5, 1.0 - 5e-8, 1.0, 0.9, 0.5 + 5e-8, 0.2, float("inf")]
        self.assertEqual(ties.ordered(range(6), value, 0.0), [1, 2, 3, 0, 4, 5])
        self.assertEqual(ties.ordered([6, 2, 1], value, 0.0), [6, 1, 2])
        self.assertEqual(ties.ordered([], value, 0.0), [])
        self.assertTrue(ties.tied(1e-15, 3e-15, 1e-12))
        self.assertFalse(ties.tied(float("nan"), float("nan"), 1.0))

    def test_a_nan_is_ordered_as_base_ordered_it(self) -> None:
        """A NaN, which orders against none, lists as base's sort listed it,
        from the largest down where it can compare, else in the order given:
        no position is left out, where the ties' heap found none tied with
        a NaN."""
        nan = float("nan")
        for value in ([nan, 0.9], [0.9, nan], [0.5, nan, 0.9], [nan, nan]):
            ks = list(range(len(value)))
            with self.subTest(value):
                self.assertEqual(
                    ties.ordered(ks, value, 0.0),
                    sorted(ks, key=lambda k: -value[k]),
                )

    def test_the_noise_of_a_net(self) -> None:
        """A net's rounding is 1e-7 of its largest figure's size."""
        self.assertEqual(ties.noise(2.0), 2e-7)
        self.assertEqual(ties.noise(0.0), 0.0)


if __name__ == "__main__":
    unittest.main()
