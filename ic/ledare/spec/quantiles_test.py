"""Tests the quantiles that bound a Monte Carlo statistic, and that the
spec imports them by name (spec.py's `_quantiles`)."""

from __future__ import annotations

import unittest

from ic.ledare.spec import quantiles, spec


class QuantilesTest(unittest.TestCase):
    def test_chi_square_exceeded_with_a_probability(self) -> None:
        # One degree of freedom exceeds 3.84 with probability 0.05.
        self.assertAlmostEqual(
            quantiles.chi_square_exceeded(1, 0.05), 3.841458820694124
        )

    def test_student_t_below_a_probability(self) -> None:
        # One degree of freedom lies below 12.71 with probability 0.975.
        self.assertAlmostEqual(quantiles.student_t(1, 0.975), 12.706204736174698)

    def test_the_spec_imports_these(self) -> None:
        self.assertIs(spec._quantiles(), quantiles)


if __name__ == "__main__":
    unittest.main()
