"""Tests of extract_parity.py's comparison: the Python's netlist without
each transistor's diffusion and the estimated squares' mark, which the
Rust adds at step 11c-2; and a failure of the Rust's no parity."""

from __future__ import annotations

import unittest

from ledare.layout import extract_parity

_PYTHON = """\
* ledare: extracted from the GDS with sha256 01
* ledare: device X0 at 1 2
* ledare: estimated squares 1 of 1, at most 0.5 ohms a terminal
* ledare: own fill 0 squares, 0 stated exclusions
.subckt pair a b
X0 a b b b nfet w=1u l=1u nrd=0.1 nrs=0.2 sa=3e-07 sb=4e-07
C0 a b 1f
.ends
"""

_MOSFETS = frozenset({"nfet"})

_RUST = """\
* ledare: extracted from the GDS with sha256 01
* ledare: device X0 at 1 2
* ledare: own fill 0 squares, 0 stated exclusions
.subckt pair a b
X0 a b b b nfet w=1u l=1u
C0 a b 1f
.ends
"""


class CompareTest(unittest.TestCase):
    def test_the_diffusions_are_taken_out_of_the_pythons(self) -> None:
        self.assertEqual(extract_parity.without_diffusions(_PYTHON, _MOSFETS), _RUST)
        self.assertEqual(extract_parity.compare(_PYTHON, _RUST, _MOSFETS), [])

    def test_only_a_cards_last_four_words_in_their_order_are_its_diffusions(
        self,
    ) -> None:
        kept = "X0 a b nrs=1 nrd=2 sa=3 sb=4\nX1 a nrd=1 nrs=2 sa=3\n"
        self.assertEqual(extract_parity.without_diffusions(kept, _MOSFETS), kept)

    def test_a_comment_and_a_cards_end_comment_are_kept(self) -> None:
        # A comment line of the four words, and a card that ends in a
        # comment after its diffusion's words.
        comment = "* nrd=1 nrs=2 sa=3 sb=4 a b c d\n"
        self.assertEqual(extract_parity.without_diffusions(comment, _MOSFETS), comment)
        card = "X0 a b b b nfet w=1u nrd=1 nrs=2 sa=3 sb=4 ; a finger\n"
        self.assertEqual(
            extract_parity.without_diffusions(card, _MOSFETS),
            "X0 a b b b nfet w=1u ; a finger\n",
        )
        # A resistor's card of the four words isn't a transistor's.
        resistor = "R0 a b 5 nrd=1 nrs=2 sa=3 sb=4\n"
        self.assertEqual(
            extract_parity.without_diffusions(resistor, _MOSFETS), resistor
        )
        # Nor an X card of another cell's, a capacitor's (!1502's re-check).
        capacitor = "XC1 a b cap_x w=1u l=2u nrd=1 nrs=2 sa=3 sb=4\n"
        self.assertEqual(
            extract_parity.without_diffusions(capacitor, _MOSFETS), capacitor
        )

    def test_the_mosfet_cells_are_the_pdks(self) -> None:
        self.assertIn("nfet_03v3", extract_parity.mosfet_cells("gf180mcuD"))
        self.assertNotIn(
            "cap_mim_2f0_m4m5_noshield", extract_parity.mosfet_cells("gf180mcuD")
        )

    def test_a_difference_is_named_by_its_line(self) -> None:
        found = extract_parity.compare(
            _PYTHON, _RUST.replace("C0 a b 1f", "C0 a b 2f"), _MOSFETS
        )
        self.assertEqual(len(found), 1)
        self.assertIn("first at line 6 of 8 and 8", found[0])
        self.assertIn("'C0 a b 1f'", found[0])

    def test_a_failure_of_the_rusts_is_no_parity(self) -> None:
        self.assertEqual(
            extract_parity.compare(_PYTHON, b"ToolError: magic failed\n", _MOSFETS),
            ["Rust failed: ToolError: magic failed\n"],
        )


if __name__ == "__main__":
    unittest.main()
