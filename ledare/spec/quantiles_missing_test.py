"""Tests that a program without scipy's quantiles, which bound a Monte
Carlo statistic, is told what to depend on when it bounds one (spec.py's
`_quantiles`)."""

from __future__ import annotations

import unittest

from ledare.quantity.quantity import Quantity
from ledare.spec import spec


class QuantilesMissingTest(unittest.TestCase):
    def test_bounding_a_statistic_names_the_dependency(self) -> None:
        with self.assertRaisesRegex(
            ModuleNotFoundError, "depend on //ledare/spec:quantiles"
        ):
            spec.sigma([Quantity(value=x, unit="V") for x in (1.0, 2.0, 3.0)])


if __name__ == "__main__":
    unittest.main()
