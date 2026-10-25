"""A variant's parameters and requirements, as BUILD passes them: per
process, its block's built files first, then the variant's file, then its
dict."""

from __future__ import annotations

import unittest

from ic.ledare import built, units
from ic.ledare.variant_test.sized_pb2 import SizedParameters, SizedRequirements

_PARAMETER_FILES = built.parameter_files()
_REQUIREMENT_FILES = built.requirement_files()


class MergeOrderTest(unittest.TestCase):
    def test_parameters(self) -> None:
        p = _PARAMETER_FILES.read("gf180mcuD", SizedParameters)
        # The dict's width over the file's 2 um, the file's fingers over the
        # block's one, and the block's length, which neither sets.
        self.assertEqual(units.length_nm(p.w), 3000)
        self.assertEqual(p.fingers, 2)
        self.assertEqual(units.length_nm(p.l), 500)

    def test_requirements(self) -> None:
        r = _REQUIREMENT_FILES.read("gf180mcuD", SizedRequirements)
        # The dict's largest area over the file's 60 um^2 and the block's
        # 30 um^2: looser, as a wider transistor takes more; and the file's
        # smallest, which the block doesn't state.
        self.assertEqual(r.max_area.square_meters, 50e-12)
        self.assertEqual(r.min_area.square_meters, 1e-12)


if __name__ == "__main__":
    unittest.main()
