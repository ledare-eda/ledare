# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A sweep of //ledare/tests/script_layout_test:drawn, a block drawn from
its procedural layout, at sizes that no target declares (`ledare_sweep`,
`:drawn_sizes`): each variant's layout action draws it from the script, as
the block's draws the block, through DRC, LVS and the spec after layout,
which measures each variant's cell. Its two variants take the two branches
of the script's choice by the sizes: four fingers a transistor, whose two
drain contacts it collects, and two, whose one it reaches.

Usage: drawn_sweep_test.py <the rlocations of drawn_sizes_all>...
"""

from __future__ import annotations

import sys
import unittest

from ledare.tests import sweep_record

ARGUMENTS: list[str] = []


class DrawnSweepTest(unittest.TestCase):
    def test_sweep(self) -> None:
        collected, reached = sweep_record.record(ARGUMENTS).variants
        self.assertEqual((collected.name, reached.name), ("collected", "reached"))
        for variant in (collected, reached):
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
        # The wider pair's script draws a larger cell.
        self.assertGreater(
            collected.width_um * collected.height_um,
            reached.width_um * reached.height_um,
        )


if __name__ == "__main__":
    ARGUMENTS = sys.argv[1:]
    del sys.argv[1:]
    unittest.main()
