"""Tests reading a picture's lines (`picture`)."""

from __future__ import annotations

import unittest

from ic.ledare.layout import rows
from ic.ledare.layout.rows import Line, RowsError


class ParseTest(unittest.TestCase):
    def test_rows_from_the_top(self) -> None:
        picture = "\n".join(
            [
                "# A comment.",
                "tap vdd  # the supply",
                "M1 M2",
                "",
                "  M3 M5 | M6 M4",
                "tap vss",
            ]
        )
        self.assertEqual(
            rows.parse(picture),
            [
                Line(2, tap="vdd"),
                Line(3, ("M1", "M2")),
                Line(5, ("M3", "M5"), ("M6", "M4")),
                Line(6, tap="vss"),
            ],
        )

    def test_names_are_split_on_any_whitespace(self) -> None:
        """Names lined up in columns, as in the overview's picture, with
        spaces or tabs."""
        picture = "M7 M5 | M6 M8\nM9    | M10\n\tM3\t|  M4  \ntap\tvss"
        self.assertEqual(
            rows.parse(picture),
            [
                Line(1, ("M7", "M5"), ("M6", "M8")),
                Line(2, ("M9",), ("M10",)),
                Line(3, ("M3",), ("M4",)),
                Line(4, tap="vss"),
            ],
        )

    def test_a_comment_runs_from_a_hash_to_the_end_of_its_line(self) -> None:
        """Whatever follows `#` is ignored, axis and names alike, even with
        no space before it."""
        picture = "M1 # M2 | M3\nM4#M5\ntap vdd# | the supply"
        self.assertEqual(
            rows.parse(picture),
            [Line(1, ("M1",)), Line(2, ("M4",)), Line(3, tap="vdd")],
        )

    def test_errors_name_the_line(self) -> None:
        cases = {
            "tap": "line 3: a tap row is `tap <net>`",
            "tap vdd vss": "line 3: a tap row is `tap <net>`",
            "M1 | M2 | M3": "line 3: a row has at most one `|`",
            "M1 M2 | M3": r"line 3: the two sides of `\|` must have as many names \(2 and 1\)",
            "|": "line 3: a row needs transistors",
        }
        for line, message in cases.items():
            with self.subTest(line):
                with self.assertRaisesRegex(RowsError, message):
                    rows.parse(f"M1\n\n{line}\nM2")

    def test_lines_are_numbered_as_written(self) -> None:
        """Counting comments and blank lines, which aren't rows. A comment
        can leave a tap row without its net, and an axis with names on one
        side only makes sides of unequal length; each error is the whole
        message."""
        cases = {
            "tap # vdd": "line 3: a tap row is `tap <net>`",
            "M1 | M2 |": "line 3: a row has at most one `|`",
            "M1 |": r"line 3: the two sides of `\|` must have as many names \(1 and 0\)",
            "| M2": r"line 3: the two sides of `\|` must have as many names \(0 and 1\)",
        }
        for line, message in cases.items():
            with self.subTest(line):
                with self.assertRaisesRegex(RowsError, f"^{message}$"):
                    rows.parse(f"# the rows\n\n{line}\nM2")

    def test_a_picture_needs_rows(self) -> None:
        with self.assertRaisesRegex(RowsError, "the picture has no rows"):
            rows.parse("\n  # only a comment\n")

    def test_an_empty_picture_has_no_rows(self) -> None:
        for picture in ("", "\n\n"):
            with self.subTest(picture):
                with self.assertRaisesRegex(RowsError, "^the picture has no rows$"):
                    rows.parse(picture)


if __name__ == "__main__":
    unittest.main()
