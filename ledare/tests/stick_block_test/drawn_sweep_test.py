# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A sweep of //ledare/tests/stick_block_test:drawn, a diagram block, at
widths that no target declares (`ledare_sweep`, `:drawn_widths`): each
variant's layout action draws it from the diagram, as the block's draws the
block, through DRC, LVS and the spec after layout, which measures each
variant's cell.

Usage: drawn_sweep_test.py <the rlocations of drawn_widths_all>...
"""

from __future__ import annotations

import sys
import unittest

from ledare.tests import sweep_record

ARGUMENTS: list[str] = []


class DrawnSweepTest(unittest.TestCase):
    def test_sweep(self) -> None:
        narrow, wide = sweep_record.record(ARGUMENTS).variants
        self.assertEqual((narrow.name, wide.name), ("narrow", "wide"))
        for variant in (narrow, wide):
            self.assertEqual(variant.error, "", variant.name)
            self.assertEqual(dict(variant.check_errors), {}, variant.name)
            self.assertEqual(variant.drc.violations, 0, variant.name)
            self.assertTrue(
                variant.lvs.netlists_match and variant.lvs.properties_match,
                variant.name,
            )
            # The spec measured the variant's cell after layout; before
            # it, it left the area's test to the check after layout.
            self.assertEqual(
                [left.test for left in variant.schematic.left_to_layout],
                ["test_area"],
                variant.name,
            )
            ((area,),) = [
                [e for e in variant.extracted.expectations if e.label == "area"]
            ]
            self.assertTrue(area.passed, variant.name)
            self.assertAlmostEqual(
                area.worst.value / (variant.width_um * variant.height_um * 1e-12),
                1,
            )
        # The wider transistor's diagram draws a larger cell.
        self.assertGreater(
            wide.width_um * wide.height_um, narrow.width_um * narrow.height_um
        )


if __name__ == "__main__":
    ARGUMENTS = sys.argv[1:]
    del sys.argv[1:]
    unittest.main()
