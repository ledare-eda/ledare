"""Tests the cuts that the sign-off reports as excepted from their end pads
(decisions/routing.md, "The lowering keeps the room of the end pad
..."): a `no_end_pads` by nets and layers covers every cut of its nets on its
metals; one that names the routing's vias (`at`) covers the cuts that those
vias drew alone, as the cell records them (`Cell.named_cuts`), after the
cell's round trip through its library as before it (`main.excepted_end_pads`)."""

from __future__ import annotations

import dataclasses
import unittest

from ledare.layout.cell import (
    Cell,
    NamedCut,
    RelaxationStatement,
    Shape,
    SubcellScope,
    from_library,
)
from ledare.layout.geometry import Rect, Transform
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.signoff import main

PDK = "gf180mcuD"

# An m2 line of `link` over two via1 cuts, the routing's via `va` having
# drawn the left one and no via that a statement names the right one.
LINE = Shape("m2", Rect(0, 0, 2000, 280), "link")
NAMED = Shape("via1", Rect(0, 10, 260, 270), "link")
UNNAMED = Shape("via1", Rect(1700, 10, 1960, 270), "link")


def drawn(*stated: RelaxationStatement) -> Cell:
    """The line and its cuts, with `stated`, finished."""
    cell = Cell("excepted")
    for shape in (LINE, NAMED, UNNAMED):
        cell.add(shape.layer, shape.rect, shape.net)
    cell.named_cuts = [NamedCut("va", NAMED)]
    cell.no_end_pads = list(stated)
    cell.freeze()
    return cell


def excepted(tech: Tech, cell: Cell) -> list[tuple[Rect, str, str]]:
    return [(s.rect, m, why) for s, m, why in main.excepted_end_pads(tech, cell)]


class ExceptedEndPadsTest(unittest.TestCase):
    def test_a_statement_at_vias_excepts_their_cuts_alone(self) -> None:
        tech = Tech(pdk_lib.load(PDK))
        at_va = RelaxationStatement(("link",), ("m2",), "the named via", ("va",))
        whole = RelaxationStatement(("link",), ("m2",), "every cut")
        for name, cell in (
            ("drawn", drawn(at_va)),
            ("loaded", from_library(drawn(at_va).library(PDK))),
        ):
            with self.subTest(cell=name):
                self.assertEqual(
                    excepted(tech, cell), [(NAMED.rect, "m2", "the named via")]
                )
        for cell in (drawn(whole), from_library(drawn(whole).library(PDK))):
            self.assertEqual(
                excepted(tech, cell),
                [(NAMED.rect, "m2", "every cut"), (UNNAMED.rect, "m2", "every cut")],
            )

    def test_each_drawing_excepts_its_own_cuts_alone(self) -> None:
        # The cell's own cut, its via `va`'s, and a flattened subcell
        # `first`'s, its own via also named `va`, each excepted by the
        # statement of the drawing that drew it (`Shape.scope`), whatever
        # the names: the cell's covers none of the subcell's, nor the
        # subcell's the cell's.
        tech = Tech(pdk_lib.load(PDK))
        theirs = Shape("via1", Rect(1700, 1010, 1960, 1270), "link", scope="first")
        cell = Cell("excepted")
        for shape in (LINE, NAMED, theirs):
            cell.add(shape.layer, shape.rect, shape.net, scope=shape.scope)
        cell.named_cuts = [NamedCut("va", NAMED)]
        cell.no_end_pads = [
            RelaxationStatement(("link",), ("m2",), "the cell's via", ("va",))
        ]
        cell.subcells = [
            SubcellScope(
                "first",
                Transform(),
                Rect(1600, 900, 2100, 1400),
                no_end_pads=(
                    RelaxationStatement(
                        ("link",), ("m2",), "the subcell's via", ("va",)
                    ),
                ),
                named_cuts=(NamedCut("va", dataclasses.replace(theirs, scope="")),),
            )
        ]
        cell.freeze()
        for given in (cell, from_library(cell.library(PDK))):
            self.assertEqual(
                excepted(tech, given),
                [
                    (NAMED.rect, "m2", "the cell's via"),
                    (theirs.rect, "m2", "the subcell's via"),
                ],
            )

    def test_a_statement_at_a_via_that_drew_no_cut_excepts_none(self) -> None:
        tech = Tech(pdk_lib.load(PDK))
        at_vb = RelaxationStatement(("link",), ("m2",), "another via", ("vb",))
        self.assertEqual(excepted(tech, from_library(drawn(at_vb).library(PDK))), [])


if __name__ == "__main__":
    unittest.main()
