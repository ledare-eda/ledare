"""Tests of extract_parity.py's comparison: the same text is parity, a
difference is named by its first line, and a failure of the Rust's is no
parity."""

from __future__ import annotations

import unittest

from ledare.layout import extract_parity

_NETLIST = """\
* ledare: extracted from the GDS with sha256 01
* ledare: device X0 at 1 2
* ledare: estimated squares 1 of 1, at most 0.5 ohms a terminal
* ledare: own fill 0 squares, 0 stated exclusions
.subckt pair a b
X0 a b b b nfet w=1u l=1u nrd=0.1 nrs=0.2 sa=3e-07 sb=4e-07
C0 a b 1f
.ends
"""


class CompareTest(unittest.TestCase):
    def test_the_same_text_is_parity(self) -> None:
        self.assertEqual(extract_parity.compare(_NETLIST, _NETLIST), [])

    def test_a_difference_is_named_by_its_line(self) -> None:
        found = extract_parity.compare(_NETLIST, _NETLIST.replace("nrs=0.2", "nrs=0.3"))
        self.assertEqual(len(found), 1)
        self.assertIn("first at line 6 of 9 and 9", found[0])
        self.assertIn("nrs=0.2", found[0])
        ended = extract_parity.compare(_NETLIST, _NETLIST[: _NETLIST.index("\nC0")])
        self.assertIn("Rust: (ended)", ended[0])

    def test_a_failure_of_the_rusts_is_no_parity(self) -> None:
        self.assertEqual(
            extract_parity.compare(_NETLIST, b"ToolError: magic failed\n"),
            ["Rust failed: ToolError: magic failed\n"],
        )


if __name__ == "__main__":
    unittest.main()
