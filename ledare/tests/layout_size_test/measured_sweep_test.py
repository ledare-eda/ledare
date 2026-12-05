# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A sweep of //ledare/tests/layout_size_test:measured (`ledare_sweep`,
`:measured_as_is`), whose spec measures nothing but its layout's size: each
variant's spec checks run its tests as the block's run them, planning no
simulation, before layout and after it; the check before layout leaves the
area's test to the check after layout, whose report holds the area of the
variant's cell.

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
        # Before layout, the spec left the area's test to the check after
        # layout, which reads the variant's cell; after it, it measured the
        # cell, and nothing else.
        schematic = variant.schematic
        self.assertEqual(list(schematic.errors), [])
        self.assertEqual(list(schematic.measurements), [])
        self.assertEqual(
            [(left.test, list(left.labels)) for left in schematic.left_to_layout],
            [("test_area", ["area"])],
        )
        extracted = variant.extracted
        self.assertEqual(list(extracted.errors), [])
        self.assertEqual(list(extracted.left_to_layout), [])
        ((area,),) = [[e for e in extracted.expectations if e.label == "area"]]
        self.assertTrue(area.passed)
        self.assertAlmostEqual(
            area.worst.value / (variant.width_um * variant.height_um * 1e-12), 1
        )
        self.assertEqual({m.test for m in extracted.measurements}, {"test_area"})


if __name__ == "__main__":
    ARGUMENTS = sys.argv[1:]
    del sys.argv[1:]
    unittest.main()
