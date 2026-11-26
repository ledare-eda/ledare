"""Tests the redundant cuts' check of finished cells (redundant_cuts.py) and
the sign-off report that the action writes with it (signoff/program):
every
connection by one cut, whether or not a second would fit, but on the nets
that a cell states keep single cuts, its answer, which the report lists
apart; on shapes made up for it by sky130A's via1, and the inverter of
Ledare's layout tests drawn on both PDKs, each held to its PDK's answer."""

from __future__ import annotations

import unittest

from ledare.circuit import circuit_pb2
from ledare.layout import subcells
from ledare.layout.cell import Cell, NamedCut, Shape, SingleCutsStatement
from ledare.layout.geometry import Rect, Transform
from ledare.layout.layout import single_cuts
from ledare.layout.routing import segment_cases
from ledare.layout.routing.lowered import apply_lowering
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import signoff as signoff_lib
from ledare.pdk import signoff_pb2
from ledare.schematic.schematic import Block, Netlist, ground, inp, out, supply
from ledare.signoff import diagrams, measuring
from ledare.signoff.redundant_cuts import redundant_cuts

PDKS = ("gf180mcuD", "sky130A")
SKY130 = pdk_lib.load("sky130A")
TECH = Tech(SKY130)
RULES = signoff_lib.load(SKY130).redundant_cuts

# sky130A's via1: its size and space, and the enclosure of it by m1 and by
# m2, the same on its sides and on its ends (via.4a, via.5a, met2.4,
# met2.5).
SIZE, SPACE = TECH.cut("via1").size_nm, TECH.cut("via1").space_nm
SIDES, ENDS = TECH.enclosure("m1", "via1").sides, TECH.enclosure("m1", "via1").ends
assert TECH.enclosure("m2", "via1") == TECH.enclosure("m1", "via1")


def _inverter(pdk: pdk_lib.Pdk) -> tuple[Block, Cell]:
    core = pdk.device_class("core")
    netlist = Netlist()
    w, l = 1000, core.min_length_nm
    netlist.add("MP", core.pmos(w=2 * w, l=l), d="y", g="a", s="vdd", b="vdd")
    netlist.add("MN", core.nmos(w=w, l=l), d="y", g="a", s="vss", b="vss")
    block = netlist.build(
        "inverter", [inp("a"), out("y"), supply("vdd"), ground("vss")]
    )
    return block, diagrams.of_block(block, "inverter.stk", pdk).cell


def _pad(
    length: int,
    cuts: int = 1,
    gap: int = SPACE,
    stated: tuple[SingleCutsStatement, ...] = (),
    named: tuple[str, ...] = (),
) -> Cell:
    """m1 and m2 over each other, `length` long and a via1 and its ends'
    enclosures tall, of net a, with `cuts` via1s from its left end, `gap`
    apart, each enclosed by the ends along x; `stated`, the cell's
    statements of nets that keep single cuts, and `named`, the vias that
    drew its first cuts, in turn, as the cell records them."""
    cell = Cell("pad")
    height = SIZE + 2 * SIDES
    for layer in ("m1", "m2"):
        cell.add(layer, Rect(0, 0, length, height), "a")
    for i in range(cuts):
        x = ENDS + i * (SIZE + gap)
        cut = Rect(x, SIDES, x + SIZE, SIDES + SIZE)
        cell.add("via1", cut, "a")
        if i < len(named):
            cell.named_cuts.append(NamedCut(named[i], Shape("via1", cut, "a")))
    cell.single_cuts = list(stated)
    cell.freeze()
    return cell


def _items(cell: Cell) -> list[str]:
    found, _ = redundant_cuts.findings(cell, circuit_pb2.Package(), TECH, RULES)
    return [f.item for f in found]


# A flattened subcell's placements: turned 180, mirrored, and turned a
# quarter, mirrored or not.
_SUBCELL_TURNS = (
    Transform(5000, 3000, 180, False),
    Transform(5000, 3000, 0, True),
    Transform(5000, 3000, 90, True),
    Transform(5000, 3000, 270, False),
)


class ConnectionsTest(unittest.TestCase):
    """Which connections are by one cut, by sky130A's via1."""

    def test_one_cut_is_held_whether_or_not_two_fit(self) -> None:
        """A pad long enough for two cuts and one a grid step too short for
        them each have a single cut, which the check holds alike."""
        enough = 2 * ENDS + 2 * SIZE + SPACE
        self.assertEqual(_items(_pad(enough)), ["a: via1"])
        self.assertEqual(_items(_pad(enough - 5)), ["a: via1"])

    def test_a_pad_that_has_two_already(self) -> None:
        """A connection by two cuts is redundant already, however long."""
        self.assertEqual(_items(_pad(10_000, cuts=2)), [])

    def test_a_piece_of_touching_shapes_is_one_conductor(self) -> None:
        """Two m2 shapes that touch are one piece, and two via1s between it
        and one m1 one connection, which needs no other."""
        length = 4000
        cell = Cell("touching")
        height = SIZE + 2 * SIDES
        cell.add("m1", Rect(0, 0, length, height), "a")
        cell.add("m2", Rect(0, 0, length // 2, height), "a")
        cell.add("m2", Rect(length // 2, 0, length, height), "a")
        for x in (ENDS, length - ENDS - SIZE):
            cell.add("via1", Rect(x, SIDES, x + SIZE, SIDES + SIZE), "a")
        cell.freeze()
        self.assertEqual(_items(cell), [])

    def test_a_cut_that_lands_on_nothing_is_no_connection(self) -> None:
        cell = Cell("unlanded")
        cell.add("m1", Rect(0, 0, 2000, 300), "a")
        cell.add("via1", Rect(ENDS, SIDES, ENDS + SIZE, SIDES + SIZE), "a")
        cell.freeze()
        self.assertEqual(_items(cell), [])

    def test_shapes_of_two_nets_that_touch_are_two_pieces(self) -> None:
        """Two pads of two nets that touch, each m1 under m2 with one via1,
        are two connections, not one by two cuts: a conductor's piece is
        one net's."""
        length = 2 * ENDS + 2 * SIZE + SPACE
        cell = Cell("touching_nets")
        height = SIZE + 2 * SIDES
        for net, x in (("a", 0), ("b", length)):
            for layer in ("m1", "m2"):
                cell.add(layer, Rect(x, 0, x + length, height), net)
            cut = x + ENDS
            cell.add("via1", Rect(cut, SIDES, cut + SIZE, SIDES + SIZE), net)
        cell.freeze()
        self.assertEqual(_items(cell), ["a: via1", "b: via1"])


class FindingsTest(unittest.TestCase):
    def test_an_item_per_net_and_cut_at_its_first(self) -> None:
        """Two pads of one net, each a connection by one via1: one finding,
        at the lower pad's cut, that counts both."""
        cell = Cell("two")
        height = SIZE + 2 * SIDES
        for y in (0, 2000):
            for layer in ("m1", "m2"):
                cell.add(layer, Rect(0, y, 1000, y + height), "a")
            cell.add("via1", Rect(ENDS, y + SIDES, ENDS + SIZE, y + SIDES + SIZE), "a")
        cell.freeze()
        found, stated = redundant_cuts.findings(
            cell, circuit_pb2.Package(), TECH, RULES
        )
        self.assertEqual(stated, [])
        (finding,) = found
        self.assertEqual(finding.hazard, "redundant_cuts")
        self.assertEqual(finding.item, "a: via1")
        self.assertEqual((finding.value, finding.limit, finding.ratio), (0, 0, 0))
        self.assertAlmostEqual(finding.y_um, (SIDES + SIZE / 2) / 1000)
        self.assertIn("2 connections by one via1", finding.context)
        self.assertTrue(finding.guideline)
        self.assertEqual(finding.source, RULES.source)

    def test_a_stated_net_s_single_cuts_are_its_answer(self) -> None:
        """A cell that states its net keeps single cuts has no finding of
        it: the report lists the net and the cut's layer apart, with how
        many and the reason."""
        cell = _pad(1000, stated=(SingleCutsStatement(("a",), "a reason"),))
        found, stated = redundant_cuts.findings(
            cell, circuit_pb2.Package(), TECH, RULES
        )
        self.assertEqual(found, [])
        (answer,) = stated
        self.assertEqual(
            (answer.item, answer.cuts, answer.why), ("a: via1", 1, "a reason")
        )

    def test_a_statement_holds_in_the_cell_that_makes_it(self) -> None:
        """A placed cell's statement answers for its own single cuts, which
        its parent's flat reading finds by the parent's net; another net's
        is held."""
        child = _pad(1000, stated=(SingleCutsStatement(("a",), "the child's reason"),))
        parent = Cell("parent")
        parent.place("X1", child)
        height = SIZE + 2 * SIDES
        for layer in ("m1", "m2"):
            parent.add(layer, Rect(0, 2000, 1000, 2000 + height), "b")
        parent.add(
            "via1", Rect(ENDS, 2000 + SIDES, ENDS + SIZE, 2000 + SIDES + SIZE), "b"
        )
        parent.freeze()
        found, stated = redundant_cuts.findings(
            parent, circuit_pb2.Package(), TECH, RULES
        )
        self.assertEqual([f.item for f in found], ["b: via1"])
        self.assertEqual([s.why for s in stated], ["the child's reason"])

    def test_a_named_via_s_cut_is_its_answer_where_it_is_placed(self) -> None:
        """A statement that names the vias that keep one cut answers for the
        cuts that the cell records those vias drew, wherever its parent
        places it, turned and mirrored, with the via's name; a cut that
        another via drew, which it doesn't name, is held."""
        child = _pad(
            1000,
            stated=(SingleCutsStatement(("a",), "the child's reason", ("v",)),),
            named=("v",),
        )
        parent = Cell("parent")
        parent.place("X1", child).orient(rotation=90, mirror=True).move(5000, 7000)
        parent.freeze()
        found, stated = redundant_cuts.findings(
            parent, circuit_pb2.Package(), TECH, RULES
        )
        self.assertEqual(found, [])
        (answer,) = stated
        self.assertEqual(
            (answer.item, answer.cuts, answer.why, list(answer.at)),
            # The child's net, which no parent's net joins, by its path.
            ("X1/a: via1", 1, "the child's reason", ["v"]),
        )
        other = _pad(
            1000,
            stated=(SingleCutsStatement(("a",), "a reason", ("w",)),),
            named=("v",),
        )
        self.assertEqual(_items(other), ["a: via1"])

    def test_a_flattened_subcells_statement_covers_its_own_cuts_alone(
        self,
    ) -> None:
        """A subcell's statement that net a keeps single cuts at every
        connection, flattened into the cell that places it, turned 180 or
        mirrored, or turned a quarter, mirrored or not, answers for the cut
        that its own drawing drew alone (`Shape.scope`), not for the cell's;
        the cell's own statement of a answers for its own alone."""
        height = SIZE + 2 * SIDES
        for turn in _SUBCELL_TURNS:
            for own in ((), (SingleCutsStatement(("a",), "the cell's"),)):
                with self.subTest(turn=turn, own=bool(own)):
                    sub = _pad(
                        1000, stated=(SingleCutsStatement(("a",), "the subcell's"),)
                    )
                    sub.subcell = True
                    top = Cell("pad")
                    for layer in ("m1", "m2"):
                        top.add(layer, Rect(0, 8000, 1000, 8000 + height), "a")
                    top.add(
                        "via1",
                        Rect(ENDS, 8000 + SIDES, ENDS + SIZE, 8000 + SIDES + SIZE),
                        "a",
                    )
                    top.single_cuts = list(own)
                    top.place("first", sub).transform = turn
                    subcells.flatten(top, circuit_pb2.Module())
                    top.freeze()
                    found, stated = redundant_cuts.findings(
                        top, circuit_pb2.Package(), TECH, RULES
                    )
                    self.assertEqual(
                        [f.item for f in found], [] if own else ["a: via1"]
                    )
                    self.assertEqual(
                        sorted((s.item, s.cuts, s.why, list(s.at)) for s in stated),
                        sorted(
                            [("a: via1", 1, "the subcell's", [])]
                            + [("a: via1", 1, "the cell's", [])] * bool(own)
                        ),
                    )

    def test_a_vias_name_is_its_own_drawings(self) -> None:
        """The cell's own via named `first/v` and the subcell `first`'s via
        named `v`: each statement that names its via answers for its own
        drawing's cut alone, by its scope, never by the name's spelling,
        wherever the subcell stands, turned 180, or a quarter, mirrored or
        not, its cut found where its placement puts it; and a via of the
        cell's own named `v:1` is an answer's via as any is."""
        for turn in _SUBCELL_TURNS:
            with self.subTest(turn=turn):
                self._vias_named(turn)

    def _vias_named(self, turn: Transform) -> None:
        """`test_a_vias_name_is_its_own_drawings` with the subcell placed
        by `turn`."""
        height = SIZE + 2 * SIDES
        sub = _pad(
            1000,
            stated=(SingleCutsStatement(("a",), "the subcell's via", ("v",)),),
            named=("v",),
        )
        sub.subcell = True
        top = Cell("pad")
        for y, name in ((8000, "first/v"), (12000, "v:1")):
            for layer in ("m1", "m2"):
                top.add(layer, Rect(0, y, 1000, y + height), "a")
            cut = top.add(
                "via1", Rect(ENDS, y + SIDES, ENDS + SIZE, y + SIDES + SIZE), "a"
            )
            top.named_cuts.append(NamedCut(name, cut))
        top.single_cuts = [
            SingleCutsStatement(("a",), "the cell's via", ("first/v",)),
            SingleCutsStatement(("a",), "the cell's other via", ("v:1",)),
        ]
        top.place("first", sub).transform = turn
        subcells.flatten(top, circuit_pb2.Module())
        top.freeze()
        found, stated = redundant_cuts.findings(top, circuit_pb2.Package(), TECH, RULES)
        self.assertEqual(found, [])
        self.assertEqual(
            sorted((s.why, s.cuts, list(s.at)) for s in stated),
            [
                ("the cell's other via", 1, ["v:1"]),
                ("the cell's via", 1, ["first/v"]),
                ("the subcell's via", 1, ["first/v"]),
            ],
        )
        # The subcell's statement of v names no cut of the cell's: with the
        # cell's statement of its own `first/v` gone, its cut is held.
        bare = Cell("pad")
        for layer in ("m1", "m2"):
            bare.add(layer, Rect(0, 8000, 1000, 8000 + height), "a")
        cut = bare.add(
            "via1", Rect(ENDS, 8000 + SIDES, ENDS + SIZE, 8000 + SIDES + SIZE), "a"
        )
        bare.named_cuts.append(NamedCut("first/v", cut))
        sub = _pad(
            1000,
            stated=(SingleCutsStatement(("a",), "the subcell's via", ("v",)),),
            named=("v",),
        )
        sub.subcell = True
        bare.place("first", sub).transform = turn
        subcells.flatten(bare, circuit_pb2.Module())
        bare.freeze()
        found, stated = redundant_cuts.findings(
            bare, circuit_pb2.Package(), TECH, RULES
        )
        self.assertEqual([f.item for f in found], ["a: via1"])
        self.assertEqual([s.why for s in stated], ["the subcell's via"])

    def test_a_pdk_that_doesn_t_answer_by_its_cuts_finds_nothing(self) -> None:
        unchecked = signoff_pb2.RedundantCuts()
        unchecked.unchecked.reason = "made up"
        self.assertEqual(
            redundant_cuts.findings(
                _pad(10_000), circuit_pb2.Package(), TECH, unchecked
            ),
            ([], []),
        )


class NamedViasTest(unittest.TestCase):
    """A statement that names the routing's vias that keep one cut (`at`),
    lowered, finished and read from the cell's data as the sign-off checks'
    action reads it: the check accepts the single cuts that those vias drew,
    and holds any other single cut on its nets (`segment_cases.three_vias`,
    whose pads' vias a second cut's pad fits neither way)."""

    def test_the_named_vias_cuts_alone_are_its_answer(self) -> None:
        for name in PDKS:
            pdk = pdk_lib.load(name)
            for at, held in ((("vp", "vq"), []), (("vp",), ["link: via1"])):
                with self.subTest(name, at=at):
                    prepared, graph = segment_cases.three_vias(pdk)
                    layout = prepared.layout
                    layout.state(single_cuts("link", at=at, why="a reason"))
                    apply_lowering(layout, graph, prepared.pins, prepared.objects)
                    cell = layout.finish()
                    found = measuring.measure(
                        cell.library(pdk.name), prepared.block.package, pdk
                    )
                    findings = [
                        f
                        for f in found.findings
                        if f.hazard == "redundant_cuts" and f.item.startswith("link")
                    ]
                    self.assertEqual([f.item for f in findings], held)
                    if held:
                        # vq's one cut, on its pad, beyond vp's.
                        (finding,) = findings
                        self.assertIn("a connection by one", finding.context)
                        pad = prepared.pins["q"].rect
                        self.assertTrue(
                            pad.x0 <= round(finding.x_um * 1000) <= pad.x1
                            and pad.y0 <= round(finding.y_um * 1000) <= pad.y1,
                            (finding, pad),
                        )
                    self.assertEqual(
                        [(s.item, s.cuts, s.why, list(s.at)) for s in found.stated],
                        [("link: via1", len(at), "a reason", list(at))],
                    )


class ReportTest(unittest.TestCase):
    def test_it_runs_on_both_pdks(self) -> None:
        """The report of the sign-off checks' action says that the check ran
        on both PDKs, which answer it by the cuts that they hold, sky130A by
        x.18 and gf180mcuD by its notes, and that the inverter of Ledare's
        layout tests, its rows' heads two cuts and its lowering's vias two
        where it has room, holds its single cuts on the nets that its
        drawing states keep them, or none."""
        for name in PDKS:
            with self.subTest(name):
                pdk = pdk_lib.load(name)
                block, cell = _inverter(pdk)
                found = measuring.measure(cell.library(pdk.name), block.package, pdk)
                self.assertIn("redundant_cuts", found.checked)
                self.assertNotIn("redundant_cuts", [u.hazard for u in found.unchecked])
                stated = {s.item.partition(":")[0] for s in found.stated}
                held = [f.item for f in found.findings if f.hazard == "redundant_cuts"]
                self.assertEqual(held, [], (held, stated))


class SurrogateTest(unittest.TestCase):
    def test_an_unlanded_cut_whose_net_isnt_utf8_is_never_read(self) -> None:
        """A via1 on no conductor, its net a lone surrogate: no connection,
        so its net is never named, as the Python before the crate read it."""
        cell = Cell("odd")
        cell.shapes = [Shape("via1", Rect(0, 0, SIZE, SIZE), "\ud800")]
        cell.freeze()
        self.assertEqual(
            redundant_cuts.findings(cell, circuit_pb2.Package(), TECH, RULES), ([], [])
        )


if __name__ == "__main__":
    unittest.main()
