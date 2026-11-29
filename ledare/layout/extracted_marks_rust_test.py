# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""extracted_marks.py's readers held to what the extraction writes in Rust
(layout/extraction/marks.rs), field for field: each mark written by
//ledare/layout/extraction:marks_lines of fields that the test chooses, and
read back by its reader, with no binding; and the two marks that Python
writes too, `own_fill_line` and `estimated_squares_line`, the same bytes as
the Rust's."""

from __future__ import annotations

import subprocess
import unittest

from python.runfiles import runfiles

from ledare.layout import extracted_marks as marks

PROGRAM = "_main/ledare/layout/extraction/marks_lines"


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

    def test_pythons_writers_are_the_rusts(self) -> None:
        for estimated, total, ohms, squares, stated, opened in (
            (4, 6, 0.05234159876, 1203, 2, ("m3", "m4")),
            (0, 6, 0.0, 0, 0, ()),
            (1, 1, 1234567.0, 7, 0, ("Metal5",)),
        ):
            with self.subTest(ohms=ohms):
                spice = _written(
                    "--sha=ab",
                    f"--estimated={estimated},{total},{ohms!r}",
                    f"--own-fill={','.join([str(squares), str(stated), *opened])}",
                )
                lines = spice.splitlines(keepends=True)
                self.assertIn(
                    marks.estimated_squares_line(estimated, total, ohms), lines
                )
                self.assertIn(marks.own_fill_line(squares, stated, opened), lines)


if __name__ == "__main__":
    unittest.main()
