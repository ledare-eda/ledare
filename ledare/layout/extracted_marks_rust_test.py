# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""extracted_marks.py's readers held to what the extraction writes in Rust
(layout/extraction/marks.rs), field for field: each mark written by
//ledare/layout/extraction:marks_lines of fields that the test chooses, and
read back by its reader, with no binding; and the two marks that
extracted_marks.py's `own_fill_line` and `estimated_squares_line` wrote
too, until deletion F, as the lines that they wrote."""

from __future__ import annotations

import subprocess
import unittest

from python.runfiles import runfiles

from ledare.layout import extracted_marks as marks
from ledare.runfiles import own_path

PROGRAM = own_path("ledare/layout/extraction/marks_lines")


def _written(*options: str) -> str:
    """The netlist that the Rust writes of `options`' fields."""
    files = runfiles.Create()
    program = files.Rlocation(PROGRAM) if files is not None else None
    assert program is not None, PROGRAM
    ran = subprocess.run(
        [program, *options], capture_output=True, text=True, check=False
    )
    assert ran.returncode == 0, ran.stderr
    return ran.stdout


class MarksTest(unittest.TestCase):
    def test_every_mark_reads_back_its_fields(self) -> None:
        sha = "0123456789abcdef" * 4
        spice = _written(
            f"--sha={sha}",
            "--unnamed=X3 is no schematic device\nXX1.M2 is not in the extracted netlist",
            "--device=X0,-1795,1718",
            "--device=XX1.M2,250,100",
            "--estimated=4,6,0.05234159876",
            "--own-fill=1203,2,m3,m4",
        )
        self.assertEqual(marks.extracted_from(spice), sha)
        self.assertEqual(
            marks.naming_error(spice),
            "X3 is no schematic device\nXX1.M2 is not in the extracted netlist",
        )
        self.assertEqual(
            marks.device_points(spice), {"X0": (-1795, 1718), "XX1.M2": (250, 100)}
        )
        # Its ohms to six digits, as both write them.
        self.assertEqual(
            marks.estimated_squares(spice), marks.EstimatedSquares(4, 6, 0.0523416)
        )
        self.assertEqual(marks.own_fill(spice), marks.OwnFill(1203, 2, ("m3", "m4")))

    def test_a_netlist_without_the_optional_marks(self) -> None:
        spice = _written("--sha=ab", "--own-fill=0,0")
        self.assertEqual(marks.extracted_from(spice), "ab")
        self.assertIsNone(marks.naming_error(spice))
        self.assertEqual(marks.device_points(spice), {})
        self.assertIsNone(marks.estimated_squares(spice))
        self.assertEqual(marks.own_fill(spice), marks.OwnFill(0, 0))

    def test_the_rusts_writers_write_what_pythons_wrote(self) -> None:
        """The lines that extracted_marks.py's writers wrote of the same
        fields, its ohms to six digits as Python's `g` writes them, and of
        those that extracted_marks_test.py and resting_test.py write as
        literals; each netlist whole, its lines in order."""
        for estimated, total, ohms, squares, stated, opened, written in (
            (
                4,
                6,
                0.05234159876,
                1203,
                2,
                ("m3", "m4"),
                (
                    "* ledare: estimated squares 4 of 6, at most 0.0523416 ohms a "
                    "terminal\n",
                    "* ledare: own fill 1203 squares, 2 stated exclusions, open m3 m4\n",
                ),
            ),
            (
                0,
                6,
                0.0,
                0,
                0,
                (),
                (
                    "* ledare: estimated squares 0 of 6, at most 0 ohms a terminal\n",
                    "* ledare: own fill 0 squares, 0 stated exclusions\n",
                ),
            ),
            (
                1,
                1,
                1234567.0,
                7,
                0,
                ("Metal5",),
                (
                    "* ledare: estimated squares 1 of 1, at most 1.23457e+06 ohms a "
                    "terminal\n",
                    "* ledare: own fill 7 squares, 0 stated exclusions, open Metal5\n",
                ),
            ),
            (
                2,
                6,
                0.0523416,
                120,
                2,
                ("m3", "m4"),
                (
                    "* ledare: estimated squares 2 of 6, at most 0.0523416 ohms a "
                    "terminal\n",
                    "* ledare: own fill 120 squares, 2 stated exclusions, open m3 m4\n",
                ),
            ),
            (
                4,
                6,
                0.0523416,
                5,
                0,
                ("li", "m1"),
                (
                    "* ledare: estimated squares 4 of 6, at most 0.0523416 ohms a "
                    "terminal\n",
                    "* ledare: own fill 5 squares, 0 stated exclusions, open li m1\n",
                ),
            ),
        ):
            with self.subTest(ohms=ohms, squares=squares):
                spice = _written(
                    "--sha=ab",
                    f"--estimated={estimated},{total},{ohms!r}",
                    f"--own-fill={','.join([str(squares), str(stated), *opened])}",
                )
                self.assertEqual(
                    spice.splitlines(keepends=True),
                    [
                        "* ledare: extracted from the GDS with sha256 ab\n",
                        *written,
                        ".subckt top\n",
                        ".ends\n",
                    ],
                )


if __name__ == "__main__":
    unittest.main()
