"""Tests the junctions that a block states forward-biased as its layout
draws them (latchup.py): the marker over the runs of diffusion that hold a
stated device's fingers, a mirrored row's run whole, and no other; the
guard ring that a stated device's row must stand in, which `finish`
refuses without; and, where the PDK gives its figures, the second ring
around that ring, its width, contacts and space, and the tap distance of
the other polarity's diffusion near the marked one, on Ledare's own
fixtures."""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

from ledare import units, units_pb2
from ledare.circuit import circuit_pb2
from ledare.layout import child_cells, latchup
from ledare.layout.inverter_case import draw_inverter
from ledare.layout.layout import Layout, LayoutError, layout, ring, row, tap
from ledare.layout.ring_case import nmos, place
from ledare.layout.routing import graph_texts
from ledare.layout.rows import testing
from ledare.layout.rows.declarations import CellRow, RowsError
from ledare.layout.rows.native import NativeRows
from ledare.layout.stick.cases import case_drawing, fixture_goldens
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import pdk_pb2
from ledare.schematic.intents import ForwardBiased
from ledare.schematic.schematic import (
    Netlist,
    generator,
    ground,
    inout,
    inp,
    out,
    supply,
)

# The rows' graphs, kept as text, each with the picture that it was
# written from as its comment: ring_case.py's NMOS between its tap rows,
# and in its two rings.
_UNRINGED = Path(__file__).parent / "testdata" / "latchup_unringed.txtpb"
_DOUBLE = Path(__file__).parent / "testdata" / "latchup_double.txtpb"


def _devices(pdk: pdk_lib.Pdk) -> dict[str, circuit_pb2.Mosfet]:
    """A mirrored pair, M1 and M2, of one finger each, sharing their source
    on vss at the axis, and M3 of two fingers, all NMOS 1 um wide."""
    core = pdk.device_class("core")
    netlist = Netlist()
    one = core.nmos(w=1000, l=core.min_length_nm)
    netlist.add("M1", one, d="a", g="g1", s="vss", b="vss")
    netlist.add("M2", one, d="b", g="g2", s="vss", b="vss")
    netlist.add(
        "M3",
        core.nmos(w=2000, l=core.min_length_nm, fingers=2),
        d="c",
        g="g3",
        s="vss",
        b="vss",
    )
    return testing.devices(netlist)


class MarksTest(unittest.TestCase):
    def test_a_stated_device_s_run_is_marked_whole(self) -> None:
        """M1 stated: the mirrored row's run, which M2 shares at the axis,
        is marked at zero overlap, M3's row not."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                devices = _devices(tech.pdk)
                placed = testing.place(
                    tech,
                    (
                        *ring(
                            tap("vss", name="top"),
                            row("M1 | M2", name="pair", sd="up"),
                            tap("vss", name="middle"),
                            name="guard",
                        ),
                        row("M3", name="other", sd="down"),
                        tap("vss", name="bottom"),
                    ),
                    devices,
                )
                found = latchup.marks(placed.shapes, devices, {"M1"}, "latchup_mk")
                pair = next(r for r in placed.rows if r.declaration.name == "pair")
                other = next(r for r in placed.rows if r.declaration.name == "other")
                runs = sorted(
                    s.rect
                    for s in placed.shapes
                    if s.layer == "diff" and s.rect.overlaps(pair.active)
                )
                self.assertEqual(sorted(m.rect for m in found), runs)
                self.assertEqual({m.layer for m in found}, {"latchup_mk"})
                self.assertFalse(any(m.rect.overlaps(other.active) for m in found))
                self.assertEqual(
                    latchup.marks(placed.shapes, devices, set(), "latchup_mk"), []
                )
                self.assertEqual(latchup.unringed(placed, {"M1", "M2"}), [])
                (problem,) = latchup.unringed(placed, {"M3"})
                self.assertIn("M3 is stated forward-biased", problem)
                self.assertIn("'other' stands in no guard ring", problem)


class FinishTest(unittest.TestCase):
    def test_finish_refuses_a_stated_device_without_a_ring(self) -> None:
        """The ring case's NMOS, its drain stated forward-biased, drawn from
        its ring's graph with its tap rows unjoined: `finish` refuses it. On
        gf180mcuD, where the graph draws the rows without their ring too
        (on sky130A its columns need the ring's width)."""
        for name in ("gf180mcuD",):
            with self.subTest(name):
                pdk = pdk_lib.load(name)
                layout = Layout(nmos(pdk, stated=True), pdk)
                # Its rows, a stick diagram of rows alone placed as the
                # drawing step places them, and the graph lowered on them.
                case_drawing.rows(layout, "latchup_unringed.stk")
                graph_texts.drawn(layout, _UNRINGED)
                with self.assertRaises(LayoutError) as raised:
                    layout.finish()
                self.assertIn("'row' stands in no guard ring", str(raised.exception))


def _beside(pdk: pdk_lib.Pdk) -> dict[str, circuit_pb2.Mosfet]:
    """M1, an NMOS of two fingers 1 um wide, whose junctions the tests
    state, and MP, a PMOS of one finger 2 um wide, from b to vdd."""
    core = pdk.device_class("core")
    netlist = Netlist()
    netlist.add(
        "M1",
        core.nmos(w=2000, l=core.min_length_nm, fingers=2),
        d="a",
        g="g",
        s="vss",
        b="vss",
    )
    netlist.add(
        "MP", core.pmos(w=2000, l=core.min_length_nm), d="b", g="g", s="vdd", b="vdd"
    )
    return testing.devices(netlist)


def _double(*above: CellRow) -> tuple[CellRow, ...]:
    """`above` over M1's ring in a second ring, of n-well taps on vdd."""
    return (
        *above,
        *ring(
            tap("vdd", name="otop"),
            *ring(
                tap("vss", name="ringtop"),
                row("M1", name="row", sd="down"),
                tap("vss", name="bottom"),
                name="guard",
            ),
            tap("vdd", name="obot"),
            name="second",
        ),
    )


class SecondRingTest(unittest.TestCase):
    """On gf180mcuD, whose descriptor gives the second ring's figures."""

    def setUp(self) -> None:
        self.tech = testing.tech("gf180mcuD")
        self.figures = self.tech.rules.second_ring
        self.devices = _beside(self.tech.pdk)

    def _placed(self, *rows: CellRow) -> NativeRows:
        return testing.place(self.tech, rows, self.devices)

    def _found(self, placed: NativeRows, figures: pdk_pb2.SecondRing) -> list[str]:
        return latchup.second_rings(
            placed.shapes, placed, self.devices, {"M1"}, figures
        )

    def test_the_rows_draw_it_at_the_pdk_s_width(self) -> None:
        """The second ring's taps and columns at 2 um, as many rows of
        contacts in them as fit, more than 5 % of its area, its space from
        the marked run well within 15 um: no problem."""
        placed = self._placed(*_double())
        second = next(r for r in placed.rings if r.name == "second")
        self.assertEqual(second.around, "guard")
        self.assertEqual({c.width for c in second.columns}, {2000})
        rows = {r.declaration.name: r for r in placed.rows}
        self.assertEqual({rows[n].active.height for n in second.taps}, {2000})
        self.assertEqual(self._found(placed, self.figures), [])

    def test_its_figures_are_held_on_the_finished_cell(self) -> None:
        """Figures that the drawn ring falls short of: each says so."""
        placed = self._placed(*_double())
        figures = pdk_pb2.SecondRing()
        figures.CopyFrom(self.figures)
        figures.width_nm = 2500
        figures.contact_ratio = 0.9
        figures.space_nm = 500
        found = self._found(placed, figures)
        self.assertEqual(len(found), 3, found)
        self.assertIn("is 2 um wide on a side, where", found[0])
        self.assertIn("its contacts are", found[1])
        self.assertIn("ask more than 90 %", found[1])
        self.assertIn("M1's marked diffusion in row 'row' stands", found[2])

    def test_a_ring_in_no_second_ring_is_refused(self) -> None:
        placed = self._placed(
            *ring(
                tap("vss", name="ringtop"),
                row("M1", name="row", sd="down"),
                tap("vss", name="bottom"),
                name="guard",
            )
        )
        (found,) = self._found(placed, self.figures)
        self.assertIn(
            "the ring 'guard' around its row 'row' stands in no second", found
        )

    def test_a_pmos_near_the_marked_nmos_needs_taps_on_both_sides(self) -> None:
        """MP, 2 um wide, above the second ring, whose top tap is its only
        tap: its far edge is more than 2 um from the n-well's taps (IO.1 b),
        and the message says to tap both sides; with a tap above it too,
        within."""
        one = self._near(self._placed(*_double(row("MP", name="p", sd="up"))))
        self.assertEqual(len(one), 1, one)
        self.assertIn("within 15 um of a marked NMOS's diffusion", one[0])
        self.assertIn("a tap on each side of its fingers", one[0])
        both = self._placed(
            *_double(tap("vdd", name="ptop"), row("MP", name="p", sd="up"))
        )
        self.assertEqual(self._near(both), [])

    def _near(self, placed: NativeRows) -> list[str]:
        """`near_taps` of `placed`, M1's runs marked as `finish` marks them."""
        layer = self.tech.rules.latchup_mark
        marked = latchup.marks(placed.shapes, self.devices, {"M1"}, layer)
        return latchup.near_taps([*placed.shapes, *marked], layer, self.figures)

    def test_an_annulus_is_refused_where_the_deck_allows_no_hole(self) -> None:
        """sky130A's deck allows no hole in an n-well but over a deep
        n-well (nwell.6): the n-well's ring around the substrate's is
        refused, naming it; the substrate's around a well's is drawn."""
        tech = testing.tech("sky130A")
        devices = _beside(tech.pdk)
        with self.assertRaises(RowsError) as raised:
            testing.place(tech, _double(), devices)
        self.assertIn("(nwell.6)", str(raised.exception))
        placed = testing.place(
            tech,
            ring(
                tap("vss", name="otop"),
                *ring(
                    tap("vdd", name="ringtop"),
                    row("MP", name="row", sd="down"),
                    tap("vdd", name="bottom"),
                    name="guard",
                ),
                tap("vss", name="obot"),
                name="second",
            ),
            devices,
        )
        self.assertEqual(
            [(r.name, r.kind, r.around) for r in placed.rings],
            [("guard", "ntap", ""), ("second", "ptap", "guard")],
        )


class SplitTest(unittest.TestCase):
    def test_every_row_that_holds_a_stated_device_is_held(self) -> None:
        """M1's two fingers in two rows, each in a ring of its own, the
        first in a second ring and the second in none: the second's is
        named, its marked run held to no other row's rings."""
        tech = testing.tech("gf180mcuD")
        devices = _beside(tech.pdk)
        placed = testing.place(
            tech,
            (
                *_double(),
                *ring(
                    tap("vss", name="top2"),
                    row("M1", name="row2", sd="down"),
                    tap("vss", name="bottom2"),
                    name="guard2",
                ),
            ),
            devices,
        )
        found = latchup.second_rings(
            placed.shapes, placed, devices, {"M1"}, tech.rules.second_ring
        )
        self.assertEqual(len(found), 1, found)
        self.assertIn("the ring 'guard2' around its row 'row2' stands in no", found[0])
        alone = testing.place(
            tech,
            (*_double(), row("M1", name="row2", sd="down"), tap("vss", name="bottom2")),
            devices,
        )
        (unringed,) = latchup.unringed(alone, {"M1"})
        self.assertIn("its row 'row2' stands in no guard ring", unringed)


_RINGED = [supply("vdd"), inout("g"), ground("vss")]


@generator(parameters=units_pb2.Length, ports=_RINGED)
def marked(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """ring_case.py's NMOS, doubly ringed: an NMOS of two fingers 1 um
    wide, its drain on vdd stated forward-biased."""
    core = pdk.device_class("core")
    m1 = core.nmos(w=units.um(2), l=core.min_length_nm, fingers=2)
    netlist.add("M1", m1, d="vdd", g="g", s="vss", b="vss")
    netlist.add_intents(ForwardBiased("M1", "d", "a test's"))


@layout(schematic=marked)
def marked_layout(p: units_pb2.Length, layout: Layout) -> None:
    """In its two rings, routed from `_DOUBLE`."""
    place(layout, "vss", outer="vdd")
    graph_texts.drawn(layout, _DOUBLE)


_INVERTER = [inp("a"), out("y"), supply("vdd"), ground("vss")]


@generator(parameters=units_pb2.Length, ports=_INVERTER)
def inverter(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """inverter_case's inverter, its PMOS of one finger 2 um wide, its tap
    row above it alone."""
    core = pdk.device_class("core")
    length = core.min_length_nm
    netlist.add("MP", core.pmos(w=2000, l=length), d="y", g="a", s="vdd", b="vdd")
    netlist.add("MN", core.nmos(w=1000, l=length), d="y", g="a", s="vss", b="vss")


@layout(schematic=inverter)
def inverter_layout(p: units_pb2.Length, layout: Layout) -> None:
    draw_inverter(layout)


@generator(parameters=units_pb2.Length, ports=[*_RINGED, inp("a"), out("y")])
def children(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """The marked NMOS and the inverter, each a child."""
    netlist.add("X1", marked(p, pdk), vdd="vdd", g="g", vss="vss")
    netlist.add("X2", inverter(p, pdk), a="a", y="y", vdd="vdd", vss="vss")


@layout(schematic=children)
def children_layout(p: units_pb2.Length, layout: Layout) -> None:
    """The children side by side, their bottoms level, 2 um apart, as their
    own layouts drew them, unrouted, which `finish` refuses for its opens
    too."""
    first, second = (
        layout.cell.place(
            name,
            layout.children.cell(name, layout.schematic.instance(name), layout.pdk),
        )
        for name in ("X1", "X2")
    )
    second.place(left=first.bbox.x1 + 2000, bottom=first.bbox.y0)


@generator(parameters=units_pb2.Length, ports=[*_RINGED, inp("a"), out("y")])
def beside(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """The marked NMOS the parent's own, the inverter its child."""
    core = pdk.device_class("core")
    m1 = core.nmos(w=units.um(2), l=core.min_length_nm, fingers=2)
    netlist.add("M1", m1, d="vdd", g="g", s="vss", b="vss")
    netlist.add_intents(ForwardBiased("M1", "d", "a test's"))
    netlist.add("X2", inverter(p, pdk), a="a", y="y", vdd="vdd", vss="vss")


@layout(schematic=beside)
def beside_layout(p: units_pb2.Length, layout: Layout) -> None:
    """The parent's rows, in their two rings, routed from `_DOUBLE`, and
    the inverter beside them, unrouted between them."""
    place(layout, "vss", outer="vdd")
    graph_texts.drawn(layout, _DOUBLE)
    child = layout.cell.place(
        "X2", layout.children.cell("X2", layout.schematic.instance("X2"), layout.pdk)
    )
    right = max(s.rect.x1 for s in layout.cell.shapes)
    child.move(right + 2000, 0)


class HierarchyTest(unittest.TestCase):
    """The tap distance near a marked diffusion on the assembled cell, on
    gf180mcuD: the inverter's PMOS, tapped above alone, beside a marked
    NMOS, a child's or the parent's own, falls short of IO.1 (b)'s 2 um,
    which neither child finds alone."""

    def test_each_child_passes_alone(self) -> None:
        pdk = pdk_lib.load("gf180mcuD")
        marked_layout(units.um(1), pdk)
        inverter_layout(units.um(1), pdk)

    def test_a_marked_child_beside_another_child(self) -> None:
        pdk = pdk_lib.load("gf180mcuD")
        with self.assertRaises(LayoutError) as raised:
            child_cells.draw(
                children_layout, units.um(1), pdk, [marked_layout, inverter_layout]
            )
        self.assertIn("within 15 um of a marked NMOS", str(raised.exception))
        self.assertIn("the diffusion on vdd, y from", str(raised.exception))

    def test_a_parent_s_marked_row_beside_a_child(self) -> None:
        pdk = pdk_lib.load("gf180mcuD")
        with self.assertRaises(LayoutError) as raised:
            child_cells.draw(beside_layout, units.um(1), pdk, [inverter_layout])
        self.assertIn("within 15 um of a marked NMOS", str(raised.exception))


if __name__ == "__main__":
    rest = fixture_goldens.configured(sys.argv[1:])
    unittest.main(argv=[sys.argv[0], *rest])
