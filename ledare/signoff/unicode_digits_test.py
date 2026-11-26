"""Holds the table of the characters that Python reads as digits
(unicode_digits.rs), which the sign-off program orders names by with no
Python, to this Python's: the table that unicode_digits.py writes of its
`unicodedata`, every code point's decimal value and `str.isdigit`, and its
Unicode version, which a Python of another version changes."""

from __future__ import annotations

import unicodedata
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.signoff import unicode_digits


def _table() -> str:
    found = runfiles.Create()
    assert found is not None
    path = found.Rlocation("_main/ledare/signoff/unicode_digits.rs")
    assert path is not None
    return Path(path).read_text()


class TableTest(unittest.TestCase):
    def test_the_table_is_this_python_s(self) -> None:
        self.assertEqual(_table(), unicode_digits.source())

    def test_its_version_is_this_python_s(self) -> None:
        self.assertIn(
            f'pub const UNICODE_VERSION: &str = "{unicodedata.unidata_version}";',
            _table(),
        )

    def test_its_runs_hold_every_digit(self) -> None:
        """Every code point that the runs hold is one that `int` or
        `str.isdigit` reads, and every one that they read is in a run."""
        decimals, digits = unicode_digits.runs()
        held: dict[int, int | None] = {}
        for first, last, value in decimals:
            for k, point in enumerate(range(first, last + 1)):
                held[point] = value + k
        for first, last in digits:
            for point in range(first, last + 1):
                held[point] = None
        wrong = [
            hex(point)
            for point in range(0x110000)
            if (chr(point).isdigit(), unicodedata.decimal(chr(point), None))
            != ((True, held[point]) if point in held else (False, None))
        ]
        self.assertEqual(wrong, [])


if __name__ == "__main__":
    unittest.main()
