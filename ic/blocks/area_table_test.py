"""Tests of the README's area updater; area_table_check checks the real table."""

from __future__ import annotations

import unittest

from ic.blocks import area_table
from ic.ledare.layout import golden_pb2

_README = """An introduction.

| Block | Area, sky130A / gf180mcuD | Area limit | Power | Power limit | Why |
|---|---|---|---|---|---|
| example | stale | 100 µm² | 3 µA | 5 µA | A budget. |

An unrelated table:
| example | keep this |
"""


def _golden() -> golden_pb2.GoldenFile:
    golden = golden_pb2.GoldenFile()
    box = golden.entries.add(name="gf180mcuD").drawn.bbox
    box.x0, box.y0, box.x1, box.y1 = -2, 1, 3, 4.3
    return golden


class AreaTableTest(unittest.TestCase):
    def test_uses_bbox_extents_and_preserves_the_rest_of_the_document(self) -> None:
        self.assertEqual(
            area_table.updated(_README, {"example": _golden()}),
            _README.replace("stale", "- / 16 µm²"),
        )

    def test_checks_both_pdks_in_the_document_order(self) -> None:
        golden = _golden()
        box = golden.entries.add(name="sky130A").drawn.bbox
        box.x0, box.y0, box.x1, box.y1 = 0, 0, 2, 3
        self.assertEqual(area_table.areas(golden), "6 / 16 µm²")

    def test_missing_or_extra_sources_do_not_silently_leave_stale_rows(self) -> None:
        for sources in ({}, {"example": _golden(), "other": _golden()}):
            with self.subTest(sources=list(sources)), self.assertRaises(ValueError):
                area_table.updated(_README, sources)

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


if __name__ == "__main__":
    unittest.main()
