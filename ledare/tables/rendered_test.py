# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests of what `rendered_table_test` checks of a table."""

from __future__ import annotations

import unittest

from ledare.tables import rendered

_TABLE = "# Sign-off\n\n| Layout: Unchecked | None |  |\n| Spec: OK | Worst 0.52 |\n"


class RenderedTest(unittest.TestCase):
    def test_whole_lines_and_parts_of_lines(self) -> None:
        self.assertEqual(
            rendered.missing(
                _TABLE, ["| Layout: Unchecked | None |  |"], ["| Spec: OK | Worst"]
            ),
            [],
        )
        self.assertEqual(rendered.missing(_TABLE, [], ["OK | Worst 0.52"]), [])

    def test_a_part_of_a_line_is_no_line(self) -> None:
        self.assertEqual(
            rendered.missing(_TABLE, ["| Layout: Unchecked |"], []),
            ["--line=| Layout: Unchecked |"],
        )

    def test_a_part_is_of_one_line(self) -> None:
        self.assertEqual(
            rendered.missing(_TABLE, [], ["None |  |\n| Spec", "Worst 0.53"]),
            ["--part=None |  |\n| Spec", "--part=Worst 0.53"],
        )


if __name__ == "__main__":
    unittest.main()
