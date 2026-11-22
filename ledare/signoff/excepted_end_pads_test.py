"""Tests the cuts that the sign-off reports as excepted from their end pads
(decisions/routing.md, "The lowering keeps the room of the end pad
..."): a `no_end_pads` by nets and layers covers every cut of its nets on its
metals; one that names the routing's vias (`at`) covers the cuts that those
vias drew alone, as the cell records them (`Cell.named_cuts`), after the
cell's round trip through its library as before it (`main.excepted_end_pads`);
and the ends of one cut that a flattened subcell and its placer each judged,
each recorded with its drawing, a statement explaining its own drawing's end
alone (`main.record_end_pads`, `guidelines.stated_pad_why`)."""

from __future__ import annotations

import dataclasses
import unittest

from drc import report_pb2 as package_report_pb2
from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2
from ledare.layout import subcells as subcells_lib
from ledare.layout.cell import (
    Cell,
    EndPadOutcome,
    NamedCut,
    RelaxationStatement,
    Shape,
    SubcellScope,
    from_library,
)
from ledare.layout.geometry import Rect, Transform
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.signoff import main, report_pb2
from ledare.signoff.guidelines import guidelines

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


def _perpendicular(
    drawn: bool, blocker: str, judged: bool = True, lands: bool = True
) -> tuple[Cell, Shape]:
    """A cell that placed a subcell `first` mirrored and flattened it, and
    the subcell's cut where it stands: the subcell drew the cut, its m1
    line ending at it along x, and stated that its end keeps no pad, as its
    outcome records; the cell's own m1 lands on the cut along y, where
    `lands`, its end padded where `drawn`, and otherwise left without a pad
    for `blocker` (subcells_test.py's test_an_end_has_one_outcome_the_cells).
    Where not `judged`, no end-pad pass judged the cut, which neither
    outcome records, as of a cut that a drawing draws by hand."""
    why = "the subcell's measured coupling"
    cut = Shape("via1", Rect(100, 100, 360, 360), "n")
    sub = Cell("top/first")
    sub.add(cut.layer, cut.rect, cut.net)
    sub.add("m1", Rect(0, 0, 460, 460), "n")
    sub.no_end_pads = [RelaxationStatement(("n",), ("m1",), why)]
    if judged:
        sub.end_pad_outcomes = [EndPadOutcome(cut, "m1", False, "", why, along="x")]
    sub.subcell = True
    sub.freeze()
    turn = Transform(5000, 3000, 0, True)
    moved = cut.transformed(turn)
    top = Cell("top")
    r = moved.rect
    if lands:
        top.add("m1", Rect(r.x0, r.y0, r.x1, r.y1 + 2000), "n")
    top.place("first", sub).transform = turn
    if judged and lands:
        top.end_pad_outcomes = [EndPadOutcome(moved, "m1", drawn, blocker, along="y")]
    subcells_lib.flatten(top, circuit_pb2.Module())
    top.freeze()
    return top, moved


class PerpendicularEndsTest(unittest.TestCase):
    """The ends of one cut that two drawings judged, a flattened subcell's
    and its placer's, through the sign-off's report of them
    (`main.record_end_pads`) to the DMF.5 marker's reader
    (`guidelines.stated_pad_why`, `measured_pad_blocker`)."""

    def _read(
        self, drawn: bool, blocker: str, judged: bool = True, lands: bool = True
    ) -> tuple[report_pb2.SignoffReport, guidelines.Finding]:
        tech = Tech(pdk_lib.load(PDK))
        top, moved = _perpendicular(drawn, blocker, judged, lands)
        found = report_pb2.SignoffReport(cell="top", pdk=PDK)
        main.record_end_pads(found, tech, top)
        violation = package_report_pb2.Violation()
        r = moved.rect
        violation.places.add(
            cell="top",
            bounds_nm=package_report_pb2.Rect(x0=r.x0, y0=r.y0, x1=r.x1, y1=r.y1),
        )
        marker = guidelines.Finding(
            "DMF.5_Via1_Metal1", (), violation, cell_pb2.Shape.GENERATED
        )
        return found, marker

    def test_each_end_carries_its_drawing_and_direction(self) -> None:
        found, _ = self._read(True, "")
        self.assertEqual(
            sorted((o.scope, o.along, o.drawn) for o in found.end_pads),
            [("", "y", True), ("first", "x", False)],
        )
        self.assertEqual([s.scope for s in found.stated_no_end_pads], ["first"])
        self.assertEqual(
            sorted((x.scope, x.along) for x in found.end_pad_landings),
            [("", "y"), ("first", "x")],
        )

    def test_the_subcells_statement_explains_its_own_end_alone(self) -> None:
        why = "the subcell's measured coupling"
        found, marker = self._read(True, "")
        self.assertEqual(guidelines.stated_pad_why(marker, found), why)
        found, marker = self._read(False, "metal or cut spacing, or abutment")
        self.assertEqual(guidelines.stated_pad_why(marker, found), "")
        self.assertEqual(
            guidelines.measured_pad_blocker(marker, found),
            "metal or cut spacing, or abutment",
        )
        found, marker = self._read(False, "")
        self.assertEqual(guidelines.stated_pad_why(marker, found), "")
        self.assertEqual(guidelines.measured_pad_blocker(marker, found), "")

    def test_a_cut_that_no_pass_judged_is_its_landings(self) -> None:
        # No outcome at the cut: its landings are its ends. The subcell's
        # statement explains its own line's end where the cell lands no
        # metal there, and not the cell's line's, which has no reason.
        why = "the subcell's measured coupling"
        found, marker = self._read(False, "", judged=False, lands=False)
        self.assertEqual(list(found.end_pads), [])
        self.assertEqual(guidelines.stated_pad_why(marker, found), why)
        found, marker = self._read(False, "", judged=False)
        self.assertEqual(guidelines.stated_pad_why(marker, found), "")
        self.assertEqual(guidelines.measured_pad_blocker(marker, found), "")


class QuarterTurnTest(unittest.TestCase):
    def test_a_block_turned_a_quarter_turns_its_ends_directions(self) -> None:
        # A placed block's cut, its m1 line ending at it along x, its
        # statement and its outcome: under the block they read along x,
        # and under the cell that places it turned a quarter along y, at
        # the block's path.
        tech = Tech(pdk_lib.load(PDK))
        why = "the block's measured coupling"
        cut = Shape("via1", Rect(100, 100, 360, 360), "n")
        block = Cell("block")
        block.add(cut.layer, cut.rect, cut.net)
        block.add("m1", Rect(-2000, 50, 410, 410), "n")
        block.no_end_pads = [RelaxationStatement(("n",), ("m1",), why)]
        block.end_pad_outcomes = [EndPadOutcome(cut, "m1", False, "", why, along="x")]
        block.freeze()
        top = Cell("top")
        top.place("X1", block).transform = Transform(0, 0, 90, False)
        top.freeze()
        found = report_pb2.SignoffReport(cell="top", pdk=PDK)
        main.record_end_pads(found, tech, top)
        self.assertEqual(
            sorted((o.cell, o.scope, o.along) for o in found.end_pads),
            [("block", "", "x"), ("top", "X1", "y")],
        )
        self.assertEqual(
            sorted((x.cell, x.scope, x.along) for x in found.end_pad_landings),
            [("block", "", "x"), ("top", "X1", "y")],
        )


if __name__ == "__main__":
    unittest.main()
