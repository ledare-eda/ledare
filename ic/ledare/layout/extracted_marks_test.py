"""The comment format shared by extraction and its readers."""

from __future__ import annotations

import unittest

from ic.ledare.layout import extracted_marks as marks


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


if __name__ == "__main__":
    unittest.main()
