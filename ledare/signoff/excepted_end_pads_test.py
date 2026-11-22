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

    def test_a_turned_subcells_cuts_are_its_own_statements(self) -> None:
        # A subcell `first` turned a quarter, mirrored or not: its via `va`'s
        # cut, which its scope records in its own frame, is excepted by its
        # statement at `va` where the turn puts it, and its other cut of
        # link by nothing, though the cell states every cut of link: the
        # cell's statement covers its own cut alone. With the scope's turn
        # lost, its named cut stands elsewhere, and its statement excepts
        # nothing.
        tech = Tech(pdk_lib.load(PDK))
        named = Shape("via1", Rect(100, 10, 360, 270), "link")
        other = Shape("via1", Rect(700, 10, 960, 270), "link")
        for turn in (Transform(3000, 1000, 90, True), Transform(3000, 1000, 270)):
            with self.subTest(turn=turn):
                theirs = [
                    dataclasses.replace(s.transformed(turn), scope="first")
                    for s in (named, other)
                ]

                def placed(frame: Transform) -> Cell:
                    cell = Cell("excepted")
                    for shape in (LINE, NAMED, *theirs):
                        cell.add(shape.layer, shape.rect, shape.net, scope=shape.scope)
                    cell.named_cuts = [NamedCut("va", NAMED)]
                    cell.no_end_pads = [
                        RelaxationStatement(("link",), ("m2",), "the cell's every cut")
                    ]
                    cell.subcells = [
                        SubcellScope(
                            "first",
                            frame,
                            Rect(0, 0, 1000, 280),
                            no_end_pads=(
                                RelaxationStatement(
                                    ("link",), ("m2",), "the subcell's via", ("va",)
                                ),
                            ),
                            named_cuts=(NamedCut("va", named),),
                        )
                    ]
                    cell.freeze()
                    return cell

                cell = placed(turn)
                for given in (cell, from_library(cell.library(PDK))):
                    self.assertEqual(
                        excepted(tech, given),
                        [
                            (NAMED.rect, "m2", "the cell's every cut"),
                            (theirs[0].rect, "m2", "the subcell's via"),
                        ],
                    )
                lost = placed(Transform(turn.x, turn.y, 0, turn.mirror))
                self.assertEqual(
                    excepted(tech, lost), [(NAMED.rect, "m2", "the cell's every cut")]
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
    sub.add("m1", Rect(-1500, 90, 370, 370), "n")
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


def _marker(
    output: str, r: Rect, source: int = cell_pb2.Shape.BLOCK
) -> guidelines.Finding:
    """A DMF.5 marker `output` in the cell `top` over `r`."""
    violation = package_report_pb2.Violation()
    violation.places.add(
        cell="top",
        bounds_nm=package_report_pb2.Rect(x0=r.x0, y0=r.y0, x1=r.x1, y1=r.y1),
    )
    return guidelines.Finding(output, (), violation, source)


class WriterTest(unittest.TestCase):
    """What `main.record_end_pads` writes of a cell's end pads, which the
    DMF.5 reader reads."""

    def setUp(self) -> None:
        self.tech = Tech(pdk_lib.load(PDK))

    def _found(self, top: Cell) -> report_pb2.SignoffReport:
        found = report_pb2.SignoffReport(cell="top", pdk=PDK)
        main.record_end_pads(found, self.tech, top)
        return found

    def test_stacked_cuts_are_each_stated(self) -> None:
        # A via1 and a via2 at one box, both of n, whose statement of m2,
        # a metal of each, excepts both: each is recorded.
        top = Cell("top")
        box = Rect(100, 100, 360, 360)
        for layer in ("via1", "via2"):
            top.add(layer, box, "n")
        top.add("m2", Rect(-1500, 90, 370, 370), "n")
        top.no_end_pads = [RelaxationStatement(("n",), ("m2",), "stacked")]
        top.freeze()
        self.assertEqual(
            sorted(s.cut.layer for s in self._found(top).stated_no_end_pads),
            ["via1", "via2"],
        )

    def test_a_stated_contacts_poly_end_is_read(self) -> None:
        # A contact at the end of a narrow poly line, whose statement of
        # poly excepts it: its poly end is recorded, the cell's, and the
        # statement explains a DMF.5 marker of the contact on poly.
        top = Cell("top")
        cut = Rect(-110, -110, 110, 110)
        top.add("contact", cut, "g")
        top.add("poly", Rect(-1500, -150, 250, 150), "g")
        top.no_end_pads = [RelaxationStatement(("g",), ("poly",), "gate head")]
        top.freeze()
        found = self._found(top)
        self.assertEqual(
            [(x.metal, x.along, x.scope) for x in found.end_pad_landings],
            [("poly", "x", "")],
        )
        self.assertEqual(
            guidelines.stated_pad_why(_marker("DMF.5_Contact_Poly2", cut), found),
            "gate head",
        )

    def test_a_cuts_two_ends_on_one_metal_are_each_their_own(self) -> None:
        # Two ends of one cut on m1, along x and along y, which the cell's
        # pass judged apart (`Layout._relax` records each one's direction):
        # the one along x padded, the one along y without room. The marker
        # is the blocker's; the padded end lends the other nothing.
        cut = Shape("via1", Rect(100, 100, 360, 360), "n")
        top = Cell("top")
        top.add(cut.layer, cut.rect, cut.net)
        top.add("m1", Rect(-1500, 90, 370, 370), "n")
        top.add("m1", Rect(90, -1500, 370, 370), "n")
        top.end_pad_outcomes = [
            EndPadOutcome(cut, "m1", True, along="x"),
            EndPadOutcome(cut, "m1", False, "no room", along="y"),
        ]
        top.freeze()
        found = self._found(top)
        self.assertEqual(
            sorted((o.along, o.drawn) for o in found.end_pads),
            [("x", True), ("y", False)],
        )
        marker = _marker("DMF.5_Via1_Metal1", cut.rect, cell_pb2.Shape.GENERATED)
        self.assertEqual(guidelines.measured_pad_blocker(marker, found), "no room")

    def test_an_outcome_takes_the_direction_of_its_drawings_end(self) -> None:
        # An outcome that its cell records with no direction, of a cell
        # that judged one end of its cut on m1: it takes its end's, along x,
        # which the cell's own line draws; at a block's cut whose end the
        # block draws, an outcome of the cell's takes none, borrowing no
        # end of another drawing's.
        cut = Shape("via1", Rect(100, 100, 360, 360), "n")
        top = Cell("top")
        top.add(cut.layer, cut.rect, cut.net)
        top.add("m1", Rect(-1500, 90, 370, 370), "n")
        top.end_pad_outcomes = [EndPadOutcome(cut, "m1", False, "no room")]
        top.freeze()
        (outcome,) = self._found(top).end_pads
        self.assertEqual((outcome.along, outcome.scope), ("x", ""))
        block = Cell("block")
        block.add(cut.layer, cut.rect, cut.net)
        block.add("m1", Rect(-1500, 90, 370, 370), "n")
        block.freeze()
        parent = Cell("top")
        parent.place("X1", block)
        parent.end_pad_outcomes = [EndPadOutcome(cut, "m1", False, "no room")]
        parent.freeze()
        (outcome,) = self._found(parent).end_pads
        self.assertEqual((outcome.along, outcome.scope), ("", ""))

    def test_a_blocks_statement_explains_no_end_that_its_parent_draws(
        self,
    ) -> None:
        # A placed block's via, its m1 landing a square about its cut, which
        # its statement of m1 excepts; the parent's m1 runs into the cut,
        # the only end there, which no statement of the parent's covers.
        # Under the parent, the end is the parent's, and the block's
        # statement doesn't explain a marker of it; under the block, alone,
        # the cut has no end.
        cut = Shape("via1", Rect(100, 100, 360, 360), "n")
        block = Cell("block")
        block.add(cut.layer, cut.rect, cut.net)
        block.add("m1", Rect(70, 70, 390, 390), "n")
        block.no_end_pads = [RelaxationStatement(("n",), ("m1",), "the block's")]
        block.freeze()
        top = Cell("top")
        top.place("X1", block)
        top.add("m1", Rect(-1500, 90, 370, 370), "n")
        top.freeze()
        found = self._found(top)
        self.assertEqual(
            sorted((x.cell, x.along, x.scope) for x in found.end_pad_landings),
            [("top", "x", "")],
        )
        self.assertEqual(
            guidelines.stated_pad_why(_marker("DMF.5_Via1_Metal1", cut.rect), found),
            "",
        )


class UnjudgedEndsTest(unittest.TestCase):
    """The ends of a cut that the sign-off reads among the assembled metal
    at every cut with an outcome, an end that no pass judged among them,
    and an outcome of a block's end as its parent's pass records it."""

    def setUp(self) -> None:
        self.tech = Tech(pdk_lib.load(PDK))
        self.cut = Shape("via1", Rect(100, 100, 360, 360), "n")

    def _found(self, top: Cell) -> report_pb2.SignoffReport:
        found = report_pb2.SignoffReport(cell="top", pdk=PDK)
        main.record_end_pads(found, self.tech, top)
        return found

    def test_an_end_that_no_outcome_judged_needs_its_own_evidence(self) -> None:
        # A block's generated via, its m1 line ending at it along x, which
        # its pass left without a pad for want of room. The parent's m1
        # joins the block's landing beside the cut, without meeting it, and
        # makes an end along y that no pass judged. The block's blocker
        # explains its own end alone: the marker stands unexplained.
        block = Cell("block")
        block.add(self.cut.layer, self.cut.rect, self.cut.net)
        block.add("m1", Rect(-1500, 90, 370, 370), "n")
        block.end_pad_outcomes = [EndPadOutcome(self.cut, "m1", False, "no room")]
        block.freeze()
        top = Cell("top")
        top.place("X1", block)
        top.add("m1", Rect(90, 370, 370, 2000), "n")
        top.freeze()
        found = self._found(top)
        self.assertEqual(
            sorted(
                (x.along, x.scope) for x in found.end_pad_landings if x.cell == "top"
            ),
            [("x", "X1"), ("y", "")],
        )
        marker = _marker("DMF.5_Via1_Metal1", self.cut.rect, cell_pb2.Shape.GENERATED)
        self.assertEqual(guidelines.measured_pad_blocker(marker, found), "")
        alone = Cell("top")
        alone.place("X1", block)
        alone.freeze()
        self.assertEqual(
            guidelines.measured_pad_blocker(marker, self._found(alone)), "no room"
        )

    def test_a_blocks_end_that_its_parent_covers_is_none_of_the_parents(
        self,
    ) -> None:
        # A block's generated via, its m1 line ending at it along x, which
        # its pass left without a pad at its boundary, with no direction
        # and with one. The parent's m1, wider than twice the cut, covers
        # the cut and the line's end, as the dac comparator's m4 covers the
        # capacitor arrays' via3 and via4 ends: under the parent the cut has
        # no end, and the block's outcome stands under the block alone,
        # where DRC of the block reads its end; under the parent no end of
        # it is left that the deck doesn't flag. Where the parent's metal
        # only lands beside the end, the end still reads under the parent.
        for along in ("", "x"):
            with self.subTest(along=along):
                block = Cell("block")
                block.add(self.cut.layer, self.cut.rect, self.cut.net)
                block.add("m1", Rect(-1500, 90, 370, 370), "n")
                block.end_pad_outcomes = [
                    EndPadOutcome(self.cut, "m1", False, "cell boundary", along=along)
                ]
                block.freeze()
                top = Cell("top")
                top.place("X1", block)
                top.add("m1", Rect(-300, -300, 760, 760), "n")
                top.freeze()
                found = self._found(top)
                self.assertEqual(
                    [(o.cell, o.blocker, o.along) for o in found.end_pads],
                    [("block", "cell boundary", "x")],
                )
                self.assertEqual(guidelines.unflagged_ends([], found, "top"), [])
                beside = Cell("top")
                beside.place("X1", block)
                beside.add("m1", Rect(90, 370, 370, 2000), "n")
                beside.freeze()
                self.assertEqual(
                    sorted(
                        (o.cell, o.scope, o.along) for o in self._found(beside).end_pads
                    ),
                    [("block", "", "x"), ("top", "X1", "x")],
                )

    def test_a_blocks_blocker_explains_no_end_that_its_parent_changed(
        self,
    ) -> None:
        # A block's generated via, its m1 line ending at it along x, which
        # its pass left without a pad for want of room, and the parent's
        # widening strip beside the line, out past its far station: the end
        # still reads along x under the parent, but the parent's metal draws
        # it too, an end that the block's pass never judged, so the block's
        # blocker stands under the block alone and explains no marker of the
        # parent's. Beside it, the parent's own via on the block's rail,
        # whose end its pass judged among its own metal: its blocker
        # explains the marker, its strip there or not.
        line = Rect(-1500, 90, 370, 370)
        strip = Rect(-1500, 370, -200, 400)
        marker = _marker("DMF.5_Via1_Metal1", self.cut.rect, cell_pb2.Shape.GENERATED)
        block = Cell("block")
        block.add(self.cut.layer, self.cut.rect, self.cut.net)
        block.add("m1", line, "n")
        block.end_pad_outcomes = [
            EndPadOutcome(self.cut, "m1", False, "no room", along="x")
        ]
        block.freeze()
        top = Cell("top")
        top.place("X1", block)
        top.add("m1", strip, "n")
        top.freeze()
        found = self._found(top)
        self.assertEqual(
            [(o.cell, o.along, o.scope) for o in found.end_pads], [("block", "x", "")]
        )
        self.assertEqual(
            [(x.along, x.scope) for x in found.end_pad_landings if x.cell == "top"],
            [("x", ""), ("x", "X1")],
        )
        self.assertEqual(guidelines.measured_pad_blocker(marker, found), "")
        alone = Cell("top")
        alone.place("X1", block)
        alone.freeze()
        self.assertEqual(
            guidelines.measured_pad_blocker(marker, self._found(alone)), "no room"
        )
        rail = Cell("rail")
        rail.add("m1", line, "n")
        rail.freeze()
        for strips in ((), (strip,)):
            with self.subTest(strips=strips):
                parent = Cell("top")
                parent.place("X1", rail)
                parent.add(self.cut.layer, self.cut.rect, self.cut.net)
                for r in strips:
                    parent.add("m1", r, "n")
                parent.end_pad_outcomes = [
                    EndPadOutcome(self.cut, "m1", False, "metal spacing", along="x")
                ]
                parent.freeze()
                self.assertEqual(
                    guidelines.measured_pad_blocker(marker, self._found(parent)),
                    "metal spacing",
                )

    def test_a_parents_blocker_explains_the_blocks_end_it_judged(self) -> None:
        # The parent's own via on a block's m1 rail, at its end: the parent's
        # pass measured a blocker for the rail's end, and records its
        # direction, as the end is the block's (`Layout._relax`). The
        # writer keeps it, the landing is the block's along x, and the
        # reader takes the blocker for the marker.
        block = Cell("block")
        block.add("m1", Rect(-1500, 90, 370, 370), "n")
        block.freeze()
        top = Cell("top")
        top.place("X1", block)
        top.add(self.cut.layer, self.cut.rect, self.cut.net)
        top.end_pad_outcomes = [
            EndPadOutcome(self.cut, "m1", False, "metal spacing", along="x")
        ]
        top.freeze()
        found = self._found(top)
        self.assertEqual([(o.along, o.scope) for o in found.end_pads], [("x", "")])
        self.assertEqual(
            [(x.along, x.scope) for x in found.end_pad_landings], [("x", "X1")]
        )
        marker = _marker("DMF.5_Via1_Metal1", self.cut.rect, cell_pb2.Shape.GENERATED)
        self.assertEqual(
            guidelines.measured_pad_blocker(marker, found), "metal spacing"
        )
        # So too where the via's drawing is a subcell `held` that places the
        # block, which its placer flattened, placing the block under its own
        # name: the scope records the block as `held`'s
        # (`SubcellScope.instances`), so the rail's end is within the
        # drawing that judged it, as where `held` is a block placed itself.
        outcome = EndPadOutcome(self.cut, "m1", False, "metal spacing", along="x")
        held = Cell("top/held")
        held.place("X1", block)
        held.add(self.cut.layer, self.cut.rect, self.cut.net)
        held.end_pad_outcomes = [outcome]
        held.subcell = True
        held.freeze()
        placer = Cell("top")
        placer.place("held", held)
        subcells_lib.flatten(placer, circuit_pb2.Module())
        placer.freeze()
        self.assertEqual(
            [(s.path, s.instances) for s in placer.subcells], [("held", ("X1",))]
        )
        as_block = Cell("held")
        as_block.place("X1", block)
        as_block.add(self.cut.layer, self.cut.rect, self.cut.net)
        as_block.end_pad_outcomes = [outcome]
        as_block.freeze()
        parent = Cell("top")
        parent.place("held", as_block)
        parent.freeze()
        for name, given in (
            ("flattened", placer),
            ("loaded", from_library(placer.library(PDK))),
            ("a block", parent),
        ):
            with self.subTest(held=name):
                found = self._found(given)
                self.assertIn(
                    ("top", "x", "held"),
                    [(o.cell, o.along, o.scope) for o in found.end_pads],
                )
                self.assertEqual(
                    guidelines.measured_pad_blocker(marker, found), "metal spacing"
                )

    def test_a_nested_subcells_blocker_is_of_its_deepest_placer(self) -> None:
        # The parent-via case two subcells deep: `held` places the block X1
        # and judges its via at the end of X1's rail, and `outer` places
        # `held`, each flattened by its placer, so the cell places X1 under
        # its own name, which both scopes record, and the blocker is
        # `outer/held`'s. The rail's end is within the deepest placer's
        # drawing, so the blocker stands, `outer/held`'s; where a strip of
        # the cell's, or of `outer`'s, beside the rail reaches its far
        # station, neither drawing is within `outer/held`, and the blocker
        # explains no marker.
        line = Rect(-1500, 90, 370, 370)
        strip = Rect(-1500, 370, -200, 400)
        marker = _marker("DMF.5_Via1_Metal1", self.cut.rect, cell_pb2.Shape.GENERATED)
        rail = Cell("rail")
        rail.add("m1", line, "n")
        rail.freeze()

        def nested(by: str) -> Cell:
            held = Cell("top/outer/held")
            held.place("X1", rail)
            held.add(self.cut.layer, self.cut.rect, self.cut.net)
            held.end_pad_outcomes = [
                EndPadOutcome(self.cut, "m1", False, "metal spacing", along="x")
            ]
            held.subcell = True
            held.freeze()
            outer = Cell("top/outer")
            outer.place("held", held)
            subcells_lib.flatten(outer, circuit_pb2.Module())
            if by == "outer":
                outer.add("m1", strip, "n")
            outer.subcell = True
            outer.freeze()
            top = Cell("top")
            top.place("outer", outer)
            subcells_lib.flatten(top, circuit_pb2.Module())
            if by == "top":
                top.add("m1", strip, "n")
            top.freeze()
            return top

        top = nested("")
        self.assertEqual(
            sorted((s.path, s.instances) for s in top.subcells),
            [("outer", ("X1",)), ("outer/held", ("X1",))],
        )
        for name, given in (
            ("flattened", top),
            ("loaded", from_library(top.library(PDK))),
        ):
            with self.subTest(top=name):
                found = self._found(given)
                self.assertEqual(
                    [(o.cell, o.along, o.scope) for o in found.end_pads],
                    [("top", "x", "outer/held")],
                )
                self.assertEqual(
                    guidelines.measured_pad_blocker(marker, found), "metal spacing"
                )
        for by in ("top", "outer"):
            with self.subTest(strip=by):
                found = self._found(nested(by))
                self.assertEqual(list(found.end_pads), [])
                self.assertEqual(guidelines.measured_pad_blocker(marker, found), "")

    def test_an_undirected_blocker_is_of_the_end_that_its_cell_judged(
        self,
    ) -> None:
        # A block's generated via, its m1 line ending at it along x, which
        # its pass left without a pad for want of room, its one end there,
        # so recorded with no direction; and the block's own m1 rail of the
        # net above the cut, which its landing doesn't join. The parent
        # widens the line at its far station past twice the cut, so that no
        # end along x is left, and bridges the landing to the rail short of
        # the rail's far station: under the parent the cut's one end runs
        # along y, the block's rail's, which the block's pass never judged.
        # The blocker is of the end along x, as its cell judged it, so it
        # stands under the block alone and explains no marker of the
        # parent's.
        block = Cell("block")
        block.add(self.cut.layer, self.cut.rect, self.cut.net)
        block.add("m1", Rect(-1500, 90, 370, 370), "n")
        block.add("m1", Rect(90, 700, 370, 2500), "n")
        block.end_pad_outcomes = [EndPadOutcome(self.cut, "m1", False, "no room")]
        block.freeze()
        top = Cell("top")
        top.place("X1", block)
        top.add("m1", Rect(-1500, 90, -100, 700), "n")
        top.add("m1", Rect(90, 370, 370, 700), "n")
        top.freeze()
        found = self._found(top)
        self.assertEqual(
            [(o.cell, o.blocker, o.along) for o in found.end_pads],
            [("block", "no room", "x")],
        )
        self.assertEqual(
            [(x.along, x.scope) for x in found.end_pad_landings if x.cell == "top"],
            [("y", "X1")],
        )
        marker = _marker("DMF.5_Via1_Metal1", self.cut.rect, cell_pb2.Shape.GENERATED)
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
