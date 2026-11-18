"""A variant's parameters and requirements, as its parameters library
gives them: per process, its block's built files first, then the variant's
file, then its dict."""

from __future__ import annotations

import unittest

from ic.ledare import units
from ic.ledare.quantity.quantity import value_in
from ic.ledare.variant_test.elsewhere import sized_wide_parameters


class MergeOrderTest(unittest.TestCase):
    def test_parameters(self) -> None:
        p = sized_wide_parameters.parameters("gf180mcuD")
        # The dict's width over the file's 2 um, the file's fingers over the
        # block's one, and the block's length, which neither sets.
        self.assertEqual(units.length_nm(p.w), 3000)
        self.assertEqual(p.fingers, 2)
        self.assertEqual(units.length_nm(p.l), 500)

    def test_requirements(self) -> None:
        r = sized_wide_parameters.requirements("gf180mcuD")
        # The dict's largest area over the file's 60 um^2 and the block's
        # 30 um^2: looser, as a wider transistor takes more; and the file's
        # smallest, which the block doesn't state.
        self.assertEqual(value_in(r.max_area, "m^2"), 50e-12)
        self.assertEqual(value_in(r.min_area, "m^2"), 1e-12)


if __name__ == "__main__":
    unittest.main()
