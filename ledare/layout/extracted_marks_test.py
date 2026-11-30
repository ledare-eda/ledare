# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The comment format shared by extraction and its readers."""

from __future__ import annotations

import unittest

from ledare.layout import extracted_marks as marks


class ExtractedMarksTest(unittest.TestCase):
    def test_provenance_is_on_the_first_line(self) -> None:
        line = f"* ledare: extracted from the GDS with sha256 {'0' * 64}"
        self.assertEqual(marks.extracted_from(line + "\n.subckt cell a y\n"), "0" * 64)
        self.assertEqual(marks.extracted_from(line), "0" * 64)
        self.assertIsNone(marks.extracted_from("* another comment\n" + line))

    def test_naming_problem_keeps_all_its_lines(self) -> None:
        self.assertEqual(
            marks.naming_error(
                "* ledare: extracted from the GDS with sha256 123\n"
                "* ledare: not named as the schematic: net a is missing\n"
                "* ledare: device X4 at -9820 17420\n"
                "* ledare: not named as the schematic: net b is missing\n"
                ".subckt cell a b\n"
            ),
            "net a is missing\nnet b is missing",
        )

    def test_points_are_read_from_the_netlist(self) -> None:
        spice = (
            f"* ledare: extracted from the GDS with sha256 {'0' * 64}\n"
            "* ledare: device X4 at -9820 17420\n"
            "* ledare: device X10 at 0 5\n"
            "X4 a b c d nfet\n"
        )
        self.assertEqual(
            marks.device_points(spice), {"X4": (-9820, 17420), "X10": (0, 5)}
        )
        with self.assertRaisesRegex(ValueError, "not a device's point"):
            marks.device_points("* ledare: device X4 on -9820 17420\n")

    def test_unmarked_netlists(self) -> None:
        for spice in ("", ".subckt cell a y\nR0 a y 1k\n.ends\n"):
            with self.subTest(spice=spice):
                self.assertIsNone(marks.extracted_from(spice))
                self.assertIsNone(marks.naming_error(spice))
                self.assertEqual(marks.device_points(spice), {})
                self.assertIsNone(marks.estimated_squares(spice))

    def test_own_fill_is_read_from_the_netlist(self) -> None:
        """Its squares, stated areas and open layers, as written; none
        open where the line names none; nothing where there is no line."""
        for found, line in (
            (
                marks.OwnFill(1203, 2, ("m3", "m4")),
                "* ledare: own fill 1203 squares, 2 stated exclusions, open m3 m4\n",
            ),
            (
                marks.OwnFill(0, 0),
                "* ledare: own fill 0 squares, 0 stated exclusions\n",
            ),
            (
                marks.OwnFill(5, 0, ("li", "m1")),
                "* ledare: own fill 5 squares, 0 stated exclusions, open li m1\n",
            ),
        ):
            with self.subTest(found=found):
                self.assertEqual(marks.own_fill(line + ".subckt cell a\n"), found)
        self.assertEqual(
            marks.own_fill_line(1203, 2, ("m3", "m4")),
            "* ledare: own fill 1203 squares, 2 stated exclusions, open m3 m4\n",
        )
        self.assertIsNone(marks.own_fill(".subckt cell a\n.ends\n"))
        with self.assertRaisesRegex(ValueError, "not an own fill's line"):
            marks.own_fill("* ledare: own fill many squares\n")

    def test_estimated_squares_are_read_from_the_netlist(self) -> None:
        line = "* ledare: estimated squares 4 of 6, at most 0.0523416 ohms a terminal\n"
        self.assertEqual(marks.estimated_squares_line(4, 6, 0.0523416), line)
        spice = (
            f"{marks.EXTRACTED_FROM}abc\n* ledare: device X0 at 1 2\n{line}"
            ".subckt cell a y\n.ends\n"
        )
        self.assertEqual(
            marks.estimated_squares(spice), marks.EstimatedSquares(4, 6, 0.0523416)
        )
        for line in ("4 in 6, at most 1 ohms a terminal", "4 of 6"):
            with (
                self.subTest(line=line),
                self.assertRaisesRegex(ValueError, "not a count"),
            ):
                marks.estimated_squares(f"{marks.ESTIMATED_SQUARES}{line}\n")


if __name__ == "__main__":
    unittest.main()
