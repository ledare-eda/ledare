# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A sweep of //ledare/tests/layout_size_test:measured (`ledare_sweep`,
`:measured_as_is`), whose spec measures nothing but its layout's size: each
variant's spec checks run its tests as the block's run them, planning no
simulation, before layout and after it, and each report holds the area of
the variant's cell.

Usage: measured_sweep_test.py <the rlocations of measured_as_is_all>...
"""

from __future__ import annotations

import sys
import unittest

from ledare.tests import sweep_record

ARGUMENTS: list[str] = []


class MeasuredSweepTest(unittest.TestCase):
    def test_sweep(self) -> None:
        (variant,) = sweep_record.record(ARGUMENTS).variants
        self.assertEqual((variant.name, variant.error), ("as_is", ""))
        self.assertEqual(dict(variant.check_errors), {})
        # The spec measured the variant's cell, before layout and after,
        # and nothing else.
        for spec_report in (variant.schematic, variant.extracted):
            self.assertEqual(list(spec_report.errors), [])
            ((area,),) = [[e for e in spec_report.expectations if e.label == "area"]]
            self.assertTrue(area.passed)
            self.assertAlmostEqual(
                area.worst.value / (variant.width_um * variant.height_um * 1e-12), 1
            )
            self.assertEqual({m.test for m in spec_report.measurements}, {"test_area"})


if __name__ == "__main__":
    ARGUMENTS = sys.argv[1:]
    del sys.argv[1:]
    unittest.main()
