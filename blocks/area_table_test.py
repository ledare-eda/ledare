# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Tests of the blocks' area table, which renders the goldens' areas."""

from __future__ import annotations

import unittest

from blocks import area_table
from ledare.layout import golden_pb2


def _golden() -> golden_pb2.GoldenFile:
    golden = golden_pb2.GoldenFile()
    box = golden.entries.add(name="gf180mcuD").drawn.bbox
    box.x0, box.y0, box.x1, box.y1 = -2, 1, 3, 4.3
    return golden


class AreaTableTest(unittest.TestCase):
    def test_a_row_a_block_in_the_goldens_order(self) -> None:
        both = _golden()
        box = both.entries.add(name="sky130A").drawn.bbox
        box.x0, box.y0, box.x1, box.y1 = 0, 0, 2, 3
        text = area_table.table({"one": _golden(), "both": both}, "//blocks:t")
        self.assertTrue(text.startswith("<!-- Rendered by `bazel run //blocks:t`. -->"))
        self.assertTrue(
            text.endswith(
                "| Block | Area, sky130A / gf180mcuD |\n"
                "|---|---|\n"
                "| one | - / 16 µm² |\n"
                "| both | 6 / 16 µm² |\n"
            ),
            text,
        )

    def test_uses_bbox_extents_with_a_dash_for_an_unsupported_pdk(self) -> None:
        self.assertEqual(area_table.areas(_golden()), "- / 16 µm²")

    def test_a_failed_layout_is_not_an_unsupported_pdk(self) -> None:
        golden = _golden()
        golden.entries.add(name="sky130A", error="LayoutError: cannot draw")
        with self.assertRaisesRegex(ValueError, "sky130A: no drawn"):
            area_table.areas(golden)

    def test_missing_coordinates_and_duplicate_entries_are_errors(self) -> None:
        golden = _golden()
        golden.entries[0].drawn.bbox.ClearField("x0")
        with self.assertRaisesRegex(ValueError, "incomplete"):
            area_table.areas(golden)
        golden = _golden()
        golden.entries.add().CopyFrom(golden.entries[0])
        with self.assertRaisesRegex(ValueError, "duplicate"):
            area_table.areas(golden)

    def test_a_golden_without_entries_is_an_error(self) -> None:
        with self.assertRaisesRegex(ValueError, "no entries"):
            area_table.areas(golden_pb2.GoldenFile())


if __name__ == "__main__":
    unittest.main()
