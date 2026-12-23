# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests case_drawing.py's `picture`, which writes a picture of rows as a
stick diagram of rows alone: the diagram that it writes, and what it
refuses as rows/testing.py's `rows_of` and `ring` refused it, a tap line
that isn't `tap <net>` and a ring whose ends aren't two rails, the top
above the bottom, rather than writing a diagram without them."""

from __future__ import annotations

import unittest

from ledare.layout.rows.declarations import RowsError
from ledare.layout.stick.cases import case_drawing

_PICTURE = "tap vss\nM1 | M2\nM3\ntap vss"


class PictureTest(unittest.TestCase):
    def test_a_picture_is_written_row_by_row(self) -> None:
        text = case_drawing.picture(
            _PICTURE, alternate=True, dummies={1: 1}, rings=((0, 3),)
        )
        self.assertIn('line1 := rail(net("vss")),', text)
        self.assertIn('line2 := row("M1 | M2", sd = "up", dummies = 1),', text)
        self.assertIn('line3 := row("M3", sd = "down"),', text)
        self.assertIn('line4 := rail(net("vss"), ring = line1),', text)
        self.assertIn("left_end(line1, line2, line3, line4),", text)

    def test_a_tap_line_of_two_nets_is_refused(self) -> None:
        with self.assertRaisesRegex(RowsError, r"^line 1: a tap row is `tap <net>`$"):
            case_drawing.picture("tap vss vdd\nM1\ntap vss")

    def test_a_tap_line_of_no_net_is_refused(self) -> None:
        with self.assertRaisesRegex(RowsError, r"^line 3: a tap row is `tap <net>`$"):
            case_drawing.picture("tap vss\nM1\ntap")

    def test_a_ring_whose_bottom_is_a_row_is_refused(self) -> None:
        with self.assertRaisesRegex(
            RowsError,
            r"^ring0, rows 0 to 1: a ring's top and bottom are rails, "
            r"but row 1 \(line 2\) is a row of transistors$",
        ):
            case_drawing.picture(_PICTURE, rings=((0, 1),))

    def test_a_ring_whose_top_is_a_row_is_refused(self) -> None:
        with self.assertRaisesRegex(RowsError, r"row 1 \(line 2\) is a row of"):
            case_drawing.picture(_PICTURE, rings=((1, 3),))

    def test_a_ring_upside_down_or_past_the_rows_is_refused(self) -> None:
        for rings in (((3, 0),), ((0, 4),), ((0, 0),)):
            with self.subTest(rings=rings):
                with self.assertRaisesRegex(RowsError, "^ring0, rows "):
                    case_drawing.picture(_PICTURE, rings=rings)


if __name__ == "__main__":
    unittest.main()
