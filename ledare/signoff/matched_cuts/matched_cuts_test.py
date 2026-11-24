"""Tests the matched cuts' check of finished cells (matched_cuts.py): the
metal around a cut on every side, on shapes made up for it; and the cuts
that it holds, of matched transistors and resistors drawn by the rows and
the resistors on gf180mcuD, whose CO.6iii they meet, and drawn as a PDK
that holds no figure draws them, which falls short; the first via1 that
stands on a matched device's strap, with the least metal, which falls
short of Vn.3iii and Vn.4iii, and one at the end of a wire that leaves
the device's metal, but not one on m1 that joins it through m2 alone; an
unmatched device's cuts aren't held; and on sky130A, the mcons between a
matched device's li and its m1, which the rows draw at TCONOVLP's figure,
in a turned row and a mirrored one too, and drawn flush, which falls
short, an unmatched device's beside them as before."""

from __future__ import annotations

import dataclasses
import math
import unittest
from collections.abc import Sequence

from ledare import units_pb2
from ledare.layout import cell_pb2, relaxed_rules
from ledare.layout import fingers as fingers_lib
from ledare.layout.cell import Cell, Shape
from ledare.layout.geometry import Rect
from ledare.layout.layout import Layout, LayoutError, no_matched_enclosures
from ledare.layout.taps.tap_distance_testing import fixture_pdk
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import signoff as signoff_lib
from ledare.pdk.pdk import Pdk
from ledare.schematic.intents import (
    ResistanceCritical,
    Symmetric,
    minimal_match,
    moderate_match,
)
from ledare.schematic.schematic import Block, Netlist, generator, ground, inp, out
from ledare.signoff import answers_reading, diagrams, fixtures, main, report_pb2
from ledare.signoff.matched_cuts import matched_cuts

GF180 = pdk_lib.load("gf180mcuD")
SKY130 = pdk_lib.load("sky130A")
ANSWER = signoff_lib.load(GF180).matched_cuts
SKY130_ANSWER = signoff_lib.load(SKY130).matched_cuts


class EnclosureTest(unittest.TestCase):
    def test_the_least_side_of_one_rectangle(self) -> None:
        cut = Rect(0, 0, 220, 220)
        self.assertEqual(matched_cuts.enclosure(cut, [Rect(-20, -60, 240, 280)]), 20)
        self.assertEqual(matched_cuts.enclosure(cut, [Rect(-120, -120, 340, 340)]), 120)

    def test_a_union_reaches_as_far_as_it_covers_the_whole_side(self) -> None:
        """Two shapes that cover a side between them reach as far as both
        do; one that covers part of a side reaches no further than the
        other."""
        cut = Rect(0, 0, 220, 220)
        whole = [Rect(-120, -120, 340, 110), Rect(-120, 110, 340, 340)]
        self.assertEqual(matched_cuts.enclosure(cut, whole), 120)
        part = [Rect(-120, -120, 340, 340), Rect(-500, -120, 0, 100)]
        self.assertEqual(matched_cuts.enclosure(cut, part), 120)

    def test_a_cut_that_the_metal_doesn_t_cover_is_enclosed_by_none(self) -> None:
        """A cut that the metal doesn't cover is -1, apart from one that it
        covers flush with a side, 0."""
        cut = Rect(0, 0, 220, 220)
        self.assertEqual(matched_cuts.enclosure(cut, [Rect(10, -60, 240, 280)]), -1)
        self.assertEqual(matched_cuts.enclosure(cut, []), -1)
        self.assertEqual(matched_cuts.enclosure(cut, [Rect(0, -60, 240, 280)]), 0)


def _pair(pdk: Pdk, matched: bool, minimal: bool = False, critical: str = "") -> Block:
    """A pair of NMOS, M1 and M2, and an unmatched M3 beside them, moderately
    matched where `matched`, or minimally where `minimal` too; with
    `critical`, that net stated resistance-critical."""
    core = pdk.device_class("core")
    netlist = Netlist()
    w, length = 1000, 2 * core.min_length_nm
    for name, d in (("M1", "d1"), ("M2", "d2"), ("M3", "d3")):
        netlist.add(name, core.nmos(w=w, l=length), d=d, g="g" + d[1], s="b", b="b")
    if matched:
        preset = minimal_match if minimal else moderate_match
        netlist.add_intents(*preset(("M1", "M2")))
    if critical:
        netlist.add_intents(ResistanceCritical(critical))
    ports = [inp(f"g{i}") for i in (1, 2, 3)] + [out(f"d{i}") for i in (1, 2, 3)]
    return netlist.build("pair" if matched else "unmatched", ports)


def _quad(pdk: Pdk) -> Block:
    """Two moderately matched pairs of NMOS, M1 and M2 and M3 and M4, their
    sources on one net, b."""
    core = pdk.device_class("core")
    netlist = Netlist()
    for i in range(1, 5):
        netlist.add(
            f"M{i}",
            core.nmos(w=1000, l=2 * core.min_length_nm),
            d=f"d{i}",
            g=f"g{i}",
            s="b",
            b="b",
        )
    netlist.add_intents(*moderate_match(("M1", "M2")), *moderate_match(("M3", "M4")))
    ports = [inp(f"g{i}") for i in range(1, 5)] + [out(f"d{i}") for i in range(1, 5)]
    return netlist.build("quad", ports)


def _drawn(
    pdk: Pdk,
    block: Block,
    via: str = "",
    rows: str = "M1 M2 M3",
    declined: Sequence[str] | None = None,
    declined_too: Sequence[str] = (),
) -> Cell:
    """`block`'s row, `rows`, over its tap, its sources strapped to the rail
    and its other terminals pins; with `declined`, the matched devices that
    it names stated to keep their cuts' least enclosures first, every one
    where it names none (`no_matched_enclosures`), and those of
    `declined_too` in a second statement: the rows placed from a diagram
    of rows alone, the straps, vias and pins written into the cell. With
    `via` "strap", a via1 to m2 stands on M1's drain strap, at its window's
    middle, its pads the layers' own (`primitives.via`): the least metal, 0.1 um of m1 on its narrowest side and
    10 nm of m2. With "past", one at the end of an m1 wire that leaves M1's
    head 1 um beyond the row. With "apart", one on M1's head and one 1 um
    beyond the row, joined by m2 alone. With "rail", one on the ground's
    tap rail, which the sources' m1 joins. With "chain", one at the end of
    two m1 wires that leave M1's head, up and then left."""
    stated = []
    if declined is not None:
        stated.append(no_matched_enclosures(declined, why="a test's"))
    if declined_too:
        stated.append(no_matched_enclosures(declined_too, why="another test's"))
    layout, native = diagrams.rows(
        block,
        "row_over_tap.stk",
        pdk,
        diagrams.frame_of(f'nmos := row("{rows}", sd = "down")', 'ground := rail("b")'),
        stated,
    )
    tech = Tech(pdk)
    width = tech.width("m1")
    rail = native.pins["ground.rail"].rect
    drawn: list[Shape] = []
    for key, shape in native.pins.items():
        net = key.split(".")[1]
        if key.startswith("nmos.b.sd."):
            x = shape.rect.cx
            drawn += diagrams.wire(
                tech, "b", "m1", (x, shape.rect.y1 - width // 2), (x, rail.cy)
            )
        elif net != "b" and not key.startswith("ground."):
            layout.cell.pin(net, "m1", shape.rect)
    if via == "strap":
        (window,) = [s.rect for k, s in native.pins.items() if k.startswith("nmos.d1.")]
        drawn += diagrams.via(tech, "d1", window.cx, window.cy, "m1", "m2")
    elif via == "past":
        (window,) = [s.rect for k, s in native.pins.items() if k.startswith("nmos.g1.")]
        end = window.y1 + 1000
        drawn += diagrams.wire(
            tech, "g1", "m1", (window.cx, window.y1 - width // 2), (window.cx, end)
        )
        drawn += diagrams.via(tech, "g1", window.cx, end, "m1", "m2")
    elif via == "rail":
        # Half a um in from the rail's end, clear of the sources' straps: a
        # um in, its m1 pad, taller than the rail, stood 15 nm from M1's
        # source strap, a notch that finish finds (connectivity.notches).
        rail_rect = native.pins["ground.rail"].rect
        drawn += diagrams.via(tech, "b", rail_rect.x0 + 500, rail_rect.cy, "m1", "m2")
    elif via == "chain":
        (window,) = [s.rect for k, s in native.pins.items() if k.startswith("nmos.g1.")]
        up = window.y1 + 1000
        drawn += diagrams.wire(
            tech, "g1", "m1", (window.cx, window.y1 - width // 2), (window.cx, up)
        )
        drawn += diagrams.wire(
            tech, "g1", "m1", (window.cx, up), (window.cx - 1500, up)
        )
        drawn += diagrams.via(tech, "g1", window.cx - 1500, up, "m1", "m2")
    elif via == "apart":
        (window,) = [s.rect for k, s in native.pins.items() if k.startswith("nmos.g1.")]
        end = window.y1 + 1000
        drawn += diagrams.via(tech, "g1", window.cx, window.cy, "m1", "m2")
        drawn += diagrams.wire(
            tech, "g1", "m2", (window.cx, window.cy), (window.cx, end)
        )
        drawn += diagrams.via(tech, "g1", window.cx, end, "m1", "m2")
    diagrams.add(layout, drawn)
    return layout.finish()


_PAIR_PORTS = [inp("g1"), inp("g2"), out("d1"), out("d2"), ground("b")]


@generator(parameters=units_pb2.Length, ports=_PAIR_PORTS)
def pair_block(p: units_pb2.Length, pdk: Pdk, netlist: Netlist) -> None:
    """A moderately matched pair of NMOS, M1 and M2."""
    core = pdk.device_class("core")
    length = 2 * core.min_length_nm
    for name, d in (("M1", "d1"), ("M2", "d2")):
        netlist.add(name, core.nmos(w=1000, l=length), d=d, g="g" + d[1], s="b", b="b")
    netlist.add_intents(*moderate_match(("M1", "M2")))


def pair_cell(p: units_pb2.Length, pdk: Pdk, declined: bool = False) -> Cell:
    """The pair's row over its tap, its sources strapped to the rail and
    its other terminals pins, leaving m1 and m2 open, where its parents
    join its rails on m1 and land vias on its pins; with `declined`, its
    pair stated to keep its cuts' least enclosures."""
    block = pair_block(p, pdk)
    stated = [no_matched_enclosures(why="a child's")] if declined else []
    layout, native = diagrams.rows(
        block,
        "pair.stk",
        pdk,
        diagrams.frame_of('nmos := row("M1 M2", sd = "down")', 'ground := rail("b")'),
        stated,
    )
    layout.leave_open(
        "m1", "m2", why="its parents join its rails and land vias on its pins"
    )
    tech = Tech(pdk)
    width = tech.width("m1")
    rail = native.pins["ground.rail"].rect
    for key, shape in native.pins.items():
        net = key.split(".")[1]
        if key.startswith("nmos.b.sd."):
            x = shape.rect.cx
            diagrams.add(
                layout,
                diagrams.wire(
                    tech, "b", "m1", (x, shape.rect.y1 - width // 2), (x, rail.cy)
                ),
            )
        elif net != "b" and not key.startswith("ground."):
            layout.cell.pin(net, "m1", shape.rect)
    layout.cell.pin("b", "m1", rail)
    return layout.finish()


_TWO_PAIRS_PORTS = [
    *(inp(f"g{i}") for i in range(1, 5)),
    *(out(f"d{i}") for i in range(1, 5)),
    ground("b"),
]

# Each child's nets in the parent that places two (`two_pairs_block`).
_TWO_PAIRS = {
    "X1": {"g1": "g1", "g2": "g2", "d1": "d1", "d2": "d2", "b": "b"},
    "X2": {"g1": "g3", "g2": "g4", "d1": "d3", "d2": "d4", "b": "b"},
}


@generator(parameters=units_pb2.Length, ports=_TWO_PAIRS_PORTS)
def two_pairs_block(p: units_pb2.Length, pdk: Pdk, netlist: Netlist) -> None:
    """The pair placed twice, as X1 and X2."""
    for name, nets in _TWO_PAIRS.items():
        netlist.add(name, pair_block(p, pdk), **nets)


def two_pairs_cell(p: units_pb2.Length, pdk: Pdk) -> Cell:
    """X1 and X2 side by side, 2 um apart, each the pair's cell stating its
    pair's least enclosures, their pins the parent's, and their rails
    joined on m1: written into the parent's cell, which is finished."""
    child = pair_cell(p, pdk, declined=True)
    layout = Layout(two_pairs_block(p, pdk), pdk)
    tech = Tech(pdk)
    rails = []
    drawn: list[Shape] = []
    x = 0
    for name, nets in _TWO_PAIRS.items():
        placed = layout.cell.place(name, child)
        placed.move(x - placed.cell.bbox.x0, 0)
        x += placed.cell.bbox.width + 2000
        for pin in placed.cell.pins:
            rect = placed.transform.rect(pin.rect)
            net = nets[pin.net]
            if net == "b":
                rails.append(rect)
                continue
            drawn.append(Shape(pin.layer, rect, net, cell_pb2.Shape.BLOCK))
            layout.cell.pin(net, pin.layer, rect)
    width = tech.width("m1")
    y = rails[0].y0 + width // 2
    drawn += diagrams.wire(
        tech, "b", "m1", (rails[0].x1 - width // 2, y), (rails[1].x0 + width // 2, y)
    )
    drawn.append(Shape("m1", rails[0], "b", cell_pb2.Shape.BLOCK))
    diagrams.add(layout, drawn)
    layout.cell.pin("b", "m1", rails[0])
    return layout.finish()


@generator(parameters=units_pb2.Length, ports=_PAIR_PORTS)
def parent_block(p: units_pb2.Length, pdk: Pdk, netlist: Netlist) -> None:
    """The pair placed as X1."""
    netlist.add("X1", pair_block(p, pdk), g1="g1", g2="g2", d1="d1", d2="d2", b="b")


def parent_cell(p: units_pb2.Length, pdk: Pdk) -> Cell:
    """X1, the pair's cell, at the origin, its pins the parent's, on metal
    of the parent's over them, and a via1 on X1's d1 drawn in the parent,
    its pads the layers' own: written into the parent's cell, which is
    finished."""
    layout = Layout(parent_block(p, pdk), pdk)
    tech = Tech(pdk)
    x1 = layout.cell.place("X1", pair_cell(p, pdk))
    for pin in x1.cell.pins:
        rect = x1.transform.rect(pin.rect)
        layout.cell.add(pin.layer, rect, pin.net, cell_pb2.Shape.BLOCK)
        layout.cell.pin(pin.net, pin.layer, rect)
        if pin.net == "d1":
            diagrams.add(layout, diagrams.via(tech, "d1", rect.cx, rect.cy, "m1", "m2"))
    return layout.finish()


class TransistorsTest(unittest.TestCase):
    def test_the_rows_enclose_a_matched_pair_s_contacts_by_the_figure(
        self,
    ) -> None:
        """On gf180mcuD, the rows draw 0.12 um of m1 around every contact of
        the matched pair, on its sources and drains and on its gates; the
        check holds them and none falls short, its nearest item at the
        figure, which may equal it."""
        block = _pair(fixture_pdk("gf180mcuD"), matched=True)
        cell = _drawn(fixture_pdk("gf180mcuD"), block)
        fingers = fingers_lib.fingers(cell, block.package)
        held = matched_cuts.cuts(cell, block.package, Tech(GF180), fingers)
        self.assertEqual({c.device for c in held}, {"M1", "M2"})
        self.assertTrue(held)
        findings = matched_cuts.findings(cell, block.package, Tech(GF180), ANSWER)
        (nearest,) = findings
        self.assertAlmostEqual(nearest.value, 0.12)
        self.assertAlmostEqual(nearest.ratio, 1)
        self.assertTrue(nearest.may_equal)
        report = main.measure(cell.library("gf180mcuD"), block.package, GF180)
        self.assertIn("matched_cuts", report.checked)

    def test_each_device_s_gates_are_held_with_its_sources_and_drains(
        self,
    ) -> None:
        """A matched device's head's contacts are among its cuts, on poly,
        beside its sources' and drains' on diffusion; the unmatched M3's
        aren't."""
        block = _pair(fixture_pdk("gf180mcuD"), matched=True)
        cell = _drawn(fixture_pdk("gf180mcuD"), block)
        fingers = fingers_lib.fingers(cell, block.package)
        held = matched_cuts.cuts(cell, block.package, Tech(GF180), fingers)
        nets = {c.net for c in held}
        self.assertTrue({"g1", "g2", "d1", "d2", "b"} <= nets, nets)
        self.assertNotIn("g3", nets)
        self.assertNotIn("d3", nets)

    def test_the_least_metal_falls_short_and_an_unmatched_pair_isn_t_held(
        self,
    ) -> None:
        """Drawn as a PDK that holds no figure draws them, the matched pair's
        contacts have 5 nm of m1 on their narrowest side, CO.6's least,
        above and below the two contacts of each gate's head, 24 times short
        of 0.12 um, each device's at its worst; unmatched, nothing is
        held."""
        unheld = fixtures._unheld(fixture_pdk("gf180mcuD"))
        block = _pair(unheld, matched=True)
        cell = _drawn(unheld, block)
        findings = matched_cuts.findings(cell, block.package, Tech(GF180), ANSWER)
        self.assertEqual([f.item for f in findings], ["M1: contact", "M2: contact"])
        for finding in findings:
            self.assertAlmostEqual(finding.value, 0.005)
            self.assertAlmostEqual(finding.ratio, 24)
            self.assertIn("m1 reaches 0.005 um past a contact", finding.context)
        plain = _pair(unheld, matched=False)
        cell = _drawn(unheld, plain)
        self.assertEqual(
            matched_cuts.findings(cell, plain.package, Tech(GF180), ANSWER), []
        )

    def test_a_strap_s_first_via1_with_the_least_metal_falls_short(self) -> None:
        """A via1 on M1's drain strap, its pads the layers' own, is among the
        matched pair's cuts: m1 reaches 0.1 um past it, the matched strap's
        0.46 um about a 0.26 um cut, and m2 10 nm, Vn.4iii's figure 12 times
        it, M1's via1 the worst item, which G13 leaves at the least, as M2
        has no via1 relaxed alike; the same pair unmatched holds none of its
        cuts."""
        pdk = fixture_pdk("gf180mcuD")
        block = _pair(pdk, matched=True)
        cell = _drawn(pdk, block, via="strap")
        fingers = fingers_lib.fingers(cell, block.package)
        held = matched_cuts.cuts(cell, block.package, Tech(GF180), fingers)
        (via,) = [c for c in held if c.layer == "via1"]
        self.assertEqual((via.device, via.net), ("M1", "d1"))
        findings = matched_cuts.findings(cell, block.package, Tech(GF180), ANSWER)
        (worst,) = findings
        self.assertEqual(worst.item, "M1: via1")
        self.assertAlmostEqual(worst.value, 0.01)
        self.assertAlmostEqual(worst.ratio, 12)
        self.assertIn("m2 reaches 0.01 um past a via1", worst.context)
        self.assertIn(
            ("m2", relaxed_rules.MATCHED_PAD),
            [(line.line.layer, line.why) for line in cell.g13_lines],
        )
        plain = _pair(pdk, matched=False)
        cell = _drawn(pdk, plain, via="strap")
        self.assertEqual(
            matched_cuts.findings(cell, plain.package, Tech(GF180), ANSWER), []
        )

    def test_a_via1_that_a_wire_leaves_the_device_s_metal_for_is_held(
        self,
    ) -> None:
        """A via1 at the end of an m1 wire that leaves M1's head beyond the
        row stands on the m1 that joins the device's contacts, and is held
        as one on the head is: its pads the layers' own, it falls short."""
        pdk = fixture_pdk("gf180mcuD")
        block = _pair(pdk, matched=True)
        cell = _drawn(pdk, block, via="past")
        fingers = fingers_lib.fingers(cell, block.package)
        held = matched_cuts.cuts(cell, block.package, Tech(GF180), fingers)
        (via,) = [c for c in held if c.layer == "via1"]
        self.assertEqual((via.device, via.net), ("M1", "g1"))
        worst = matched_cuts.findings(cell, block.package, Tech(GF180), ANSWER)[0]
        self.assertEqual(worst.item, "M1: via1")
        self.assertGreater(worst.ratio, 1)

    def test_a_via1_on_m1_that_joins_the_device_through_m2_isn_t_held(
        self,
    ) -> None:
        """Of two via1s of M1's gate joined by m2, the one on its head is
        held, and the one on m1 of the net that doesn't join the head
        there isn't."""
        pdk = fixture_pdk("gf180mcuD")
        block = _pair(pdk, matched=True)
        cell = _drawn(pdk, block, via="apart")
        fingers = fingers_lib.fingers(cell, block.package)
        held = matched_cuts.cuts(cell, block.package, Tech(GF180), fingers)
        drawn = sorted(
            (s.rect for _, s in cell.flat() if s.layer == "via1" and s.net == "g1"),
            key=lambda r: r.cy,
        )
        self.assertEqual(len(drawn), 2)
        self.assertEqual([c.rect for c in held if c.layer == "via1"], drawn[:1])

    def test_a_via1_on_a_shared_rail_is_held_once_by_the_first_device(
        self,
    ) -> None:
        """A via1 on the tap's rail, which the m1 of every source joins, M3's
        too, is held once, as the first matched device's by name, M1's."""
        pdk = fixture_pdk("gf180mcuD")
        block = _pair(pdk, matched=True)
        cell = _drawn(pdk, block, via="rail")
        fingers = fingers_lib.fingers(cell, block.package)
        held = matched_cuts.cuts(cell, block.package, Tech(GF180), fingers)
        (via,) = [c for c in held if c.layer == "via1"]
        self.assertEqual((via.device, via.net), ("M1", "b"))

    def test_a_via1_through_a_chain_of_m1_is_held(self) -> None:
        """A via1 at the end of two m1 wires that leave M1's head is held:
        the m1 joins the head through every shape on the way."""
        pdk = fixture_pdk("gf180mcuD")
        block = _pair(pdk, matched=True)
        cell = _drawn(pdk, block, via="chain")
        fingers = fingers_lib.fingers(cell, block.package)
        held = matched_cuts.cuts(cell, block.package, Tech(GF180), fingers)
        (via,) = [c for c in held if c.layer == "via1"]
        self.assertEqual((via.device, via.net), ("M1", "g1"))

    def test_a_parent_s_via1_on_a_child_s_matched_strap_is_held(self) -> None:
        """A via1 that a parent draws on its child's matched drain strap is
        the child's device's first via, named by its path, X1:M1."""
        pdk = fixture_pdk("gf180mcuD")
        params = units_pb2.Length(um=1)
        block = parent_block(params, pdk)
        cell = parent_cell(params, pdk)
        fingers = fingers_lib.fingers(cell, block.package)
        held = matched_cuts.cuts(cell, block.package, Tech(GF180), fingers)
        (via,) = [c for c in held if c.layer == "via1"]
        self.assertEqual((via.device, via.net), ("X1:M1", "d1"))

    def test_sky130a_draws_li_over_a_matched_pair_s_mcons_by_the_figure(
        self,
    ) -> None:
        """On sky130A, whose answer holds the mcons between a matched
        device's li and its m1 to TCONOVLP's 0.12 um, the rows draw li that
        far past every mcon of the matched pair, on its sources and drains
        and on its heads, and the check holds them, none short, its nearest
        at the figure; the licons and the via1s have no figure there. The
        pair is matched minimally, as the rows turn a moderate one's M1
        (rows/planning.rs's `parallel`), which the next test draws."""
        pdk = fixture_pdk("sky130A")
        block = _pair(pdk, matched=True, minimal=True)
        cell = _drawn(pdk, block)
        fingers = fingers_lib.fingers(cell, block.package)
        held = matched_cuts.cuts(cell, block.package, Tech(SKY130), fingers)
        mcons = [c for c in held if c.layer == "mcon"]
        self.assertEqual({c.device for c in mcons}, {"M1", "M2"})
        self.assertTrue({"g1", "g2", "d1", "d2", "b"} <= {c.net for c in mcons})
        (nearest,) = matched_cuts.findings(
            cell, block.package, Tech(SKY130), SKY130_ANSWER
        )
        self.assertRegex(nearest.item, r"^M[12]: mcon$")
        self.assertAlmostEqual(nearest.value, 0.12)
        self.assertAlmostEqual(nearest.ratio, 1)
        self.assertEqual(nearest.guideline, SKY130_ANSWER.guideline)

    def test_sky130a_mirrored_and_turned_rows_draw_the_figure(self) -> None:
        """A moderately matched pair, whose M1 the rows turn, and a
        symmetric pair in a mirrored row, at the least length, where a
        matched region's li, 0.41 um wide, needs a longer region between
        gates and an end region's contact further from its gate: each
        draws, its connections whole, and none of its mcons falls short."""
        pdk = fixture_pdk("sky130A")
        core = pdk.device_class("core")
        turned = _pair(pdk, matched=True)
        netlist = Netlist()
        for name, d in (("M1", "d1"), ("M2", "d2")):
            netlist.add(
                name,
                core.nmos(w=1000, l=core.min_length_nm, fingers=2),
                d=d,
                g="g" + d[1],
                s="b",
                b="b",
            )
        netlist.add_intents(Symmetric(("M1", "M2")), *moderate_match(("M1", "M2")))
        mirrored = netlist.build(
            "mirrored", [inp("g1"), inp("g2"), out("d1"), out("d2")]
        )
        for block, rows in ((turned, "M1 M2 M3"), (mirrored, "M1 | M2")):
            with self.subTest(rows=rows):
                cell = _drawn(pdk, block, rows=rows)
                findings = matched_cuts.findings(
                    cell, block.package, Tech(SKY130), SKY130_ANSWER
                )
                self.assertEqual([f.ratio for f in findings if f.ratio > 1], [])
                self.assertEqual(len(findings), 1)

    def test_sky130a_draws_an_unmatched_device_s_mcons_as_before(self) -> None:
        """Beside the matched pair, the unmatched M3's drain keeps its strap
        and its mcons as the pair drawn unmatched has them, along the row
        alone, flush with its li, as ct.4 allows; the check doesn't hold
        them."""
        pdk = fixture_pdk("sky130A")
        matched = _pair(pdk, matched=True, minimal=True)
        drawn = _drawn(pdk, matched)
        plain = _drawn(pdk, _pair(pdk, matched=False))

        def drain(cell: Cell) -> list[tuple[str, Rect]]:
            shapes = [(s.layer, s.rect) for _, s in cell.flat() if s.net == "d3"]
            x = min(rect.x0 for _, rect in shapes)
            return sorted((layer, rect.moved(-x, 0)) for layer, rect in shapes)

        self.assertEqual(drain(drawn), drain(plain))
        fingers = fingers_lib.fingers(drawn, matched.package)
        held = matched_cuts.cuts(drawn, matched.package, Tech(SKY130), fingers)
        self.assertFalse({"d3", "g3"} & {c.net for c in held})

    def test_sky130a_mcons_flush_with_their_li_fall_short(self) -> None:
        """Drawn as a PDK that holds no figure draws them, the matched
        pair's mcons are flush with their li, ct.4's 0, which the check
        finds short of TCONOVLP, each device's mcons an item; unmatched,
        nothing is held."""
        unheld = fixtures._unheld(fixture_pdk("sky130A"))
        block = _pair(unheld, matched=True, minimal=True)
        cell = _drawn(unheld, block)
        findings = matched_cuts.findings(
            cell, block.package, Tech(SKY130), SKY130_ANSWER
        )
        self.assertEqual([f.item for f in findings], ["M1: mcon", "M2: mcon"])
        for finding in findings:
            self.assertEqual(finding.value, 0)
            self.assertEqual(finding.ratio, math.inf)
            self.assertIn("li reaches 0 um past a mcon", finding.context)
        plain = _pair(unheld, matched=False)
        cell = _drawn(unheld, plain)
        self.assertEqual(
            matched_cuts.findings(cell, plain.package, Tech(SKY130), SKY130_ANSWER),
            [],
        )


class DeclinedTest(unittest.TestCase):
    """A block that states its matched devices' least enclosures
    (`no_matched_enclosures`) declines the matched cuts' guideline there."""

    def _shapes(self, cell: Cell) -> list[tuple[str, Rect, str]]:
        return sorted((s.layer, s.rect, s.net) for _, s in cell.flat())

    def test_a_declined_pair_is_drawn_as_any_other_and_stated(self) -> None:
        """On sky130A, the matched pair that the block states keeps its
        least enclosures, named or as every matched device, is drawn as the
        same pair unmatched is, and the check finds none of its cuts but
        states them, each device's mcons, flush with their li, with the
        statement's reason, which the sign-off test takes as the block's
        answer."""
        pdk = fixture_pdk("sky130A")
        plain = self._shapes(_drawn(pdk, _pair(pdk, matched=False)))
        block = _pair(pdk, matched=True, minimal=True)
        for declined in (("M1", "M2"), ()):
            with self.subTest(declined=declined):
                cell = _drawn(pdk, block, declined=declined)
                self.assertEqual(self._shapes(cell), plain)
                self.assertEqual(
                    matched_cuts.findings(
                        cell, block.package, Tech(SKY130), SKY130_ANSWER
                    ),
                    [],
                )
                stated = matched_cuts.stated(
                    cell, block.package, Tech(SKY130), SKY130_ANSWER
                )
                (record,) = stated
                self.assertEqual(
                    (record.path, list(record.devices), record.why),
                    ("", ["M1", "M2"], "a test's"),
                )
                self.assertGreater(record.cuts, 0)
                report = main.measure(cell.library(pdk.name), block.package, pdk)
                self.assertEqual(list(report.stated_matched_cuts), stated)
                problems = answers_reading.signoff_problems(report, {})
                self.assertEqual([p for p in problems if "matched_cuts" in p], [])

    def test_a_statement_that_declines_nothing_fails(self) -> None:
        """The sign-off test refuses each statement on its own that waives
        no cut, as a listing that names nothing that falls short: of two
        with the same reason, in two placed blocks, the one that waives none
        though the other waives three; and one that names no device."""
        report = report_pb2.SignoffReport(cell="toy", pdk="sky130A")
        for path, cuts in (("X1", 0), ("X2", 3)):
            report.stated_matched_cuts.add(
                path=path,
                devices=[f"{path}:M1", f"{path}:M2"],
                cuts=cuts,
                why="a test's",
            )
        report.stated_matched_cuts.add(why="nothing named")
        stale, empty = answers_reading.signoff_problems(report, {})
        self.assertIn("no_matched_enclosures of X1 (X1:M1, X1:M2) waives no", stale)
        self.assertIn("(no matched device) waives no cut", empty)

    def test_each_placed_block_s_statement_is_its_own(self) -> None:
        """Two placed blocks that each state their pair's least enclosures
        are two statements, each with its instance path, its devices and the
        cuts that it waives, which the parent's check finds none of."""
        pdk = fixture_pdk("sky130A")
        params = units_pb2.Length(um=1)
        block = two_pairs_block(params, pdk)
        cell = two_pairs_cell(params, pdk)
        stated = matched_cuts.stated(cell, block.package, Tech(SKY130), SKY130_ANSWER)
        self.assertEqual(
            [(s.path, list(s.devices), s.why) for s in stated],
            [
                ("X1", ["X1:M1", "X1:M2"], "a child's"),
                ("X2", ["X2:M1", "X2:M2"], "a child's"),
            ],
        )
        self.assertEqual(stated[0].cuts, stated[1].cuts)
        self.assertGreater(stated[0].cuts, 0)
        self.assertEqual(
            matched_cuts.findings(cell, block.package, Tech(SKY130), SKY130_ANSWER),
            [],
        )

    def test_a_cut_that_another_group_shares_stays_its_own(self) -> None:
        """On gf180mcuD, two matched groups whose sources' metal one rail
        joins, M1 and M2 and M3 and M4: where the block declines M1 and M2, a
        via1 on the rail with the layers' own pads, which serves both groups,
        stays M3's, the first of its devices that keep the guideline, and
        falls short; where it declines both groups, the via is waived with
        their own cuts, each cut counted once."""
        pdk = fixture_pdk("gf180mcuD")
        block = _quad(pdk)
        cell = _drawn(pdk, block, via="rail", rows="M1 M2 M3 M4", declined=("M1", "M2"))
        fingers = fingers_lib.fingers(cell, block.package)
        held = matched_cuts.cuts(cell, block.package, Tech(GF180), fingers)
        (via,) = [c for c in held if c.layer == "via1"]
        self.assertEqual(via.owners, ("M1", "M2", "M3", "M4"))
        findings = matched_cuts.findings(cell, block.package, Tech(GF180), ANSWER)
        self.assertIn("M3: via1", [f.item for f in findings])
        self.assertFalse([f for f in findings if f.item.startswith(("M1:", "M2:"))])
        (record,) = matched_cuts.stated(cell, block.package, Tech(GF180), ANSWER)
        self.assertEqual(list(record.devices), ["M1", "M2"])
        whole = _drawn(pdk, block, via="rail", rows="M1 M2 M3 M4", declined=())
        self.assertEqual(
            matched_cuts.findings(whole, block.package, Tech(GF180), ANSWER), []
        )
        (both,) = matched_cuts.stated(whole, block.package, Tech(GF180), ANSWER)
        short = {
            (c.layer, c.rect)
            for c, _, figure, value in matched_cuts._measured(
                whole, block.package, Tech(GF180), ANSWER, None, None
            )
            if value < figure
        }
        self.assertEqual(both.cuts, len(short))

    def test_a_cut_that_two_statements_waive_counts_for_both(self) -> None:
        """On gf180mcuD, the two groups whose sources the rail joins,
        declined in two statements, M1 and M2 and M3 and M4: the via1 on
        the rail, waived only as both stand, counts for each, so that the
        sign-off test refuses neither where it is the only cut that falls
        short, and is the one cut that the two count twice."""
        pdk = fixture_pdk("gf180mcuD")
        block = _quad(pdk)
        cell = _drawn(
            pdk,
            block,
            via="rail",
            rows="M1 M2 M3 M4",
            declined=("M1", "M2"),
            declined_too=("M3", "M4"),
        )
        fingers = fingers_lib.fingers(cell, block.package)
        held = matched_cuts.cuts(cell, block.package, Tech(GF180), fingers)
        (via,) = [c for c in held if c.layer == "via1"]
        stated = matched_cuts.stated(
            cell, block.package, Tech(GF180), ANSWER, fingers=fingers, held=[via]
        )
        self.assertEqual(
            [(list(s.devices), s.cuts) for s in stated],
            [(["M1", "M2"], 1), (["M3", "M4"], 1)],
        )
        report = report_pb2.SignoffReport(cell="quad", pdk="gf180mcuD")
        report.stated_matched_cuts.extend(stated)
        self.assertEqual(
            [
                p
                for p in answers_reading.signoff_problems(report, {})
                if "matched_cuts" in p
            ],
            [],
        )
        self.assertEqual(
            matched_cuts.findings(cell, block.package, Tech(GF180), ANSWER), []
        )
        whole = matched_cuts.stated(cell, block.package, Tech(GF180), ANSWER)
        short = {
            (c.layer, c.rect)
            for c, _, figure, value in matched_cuts._measured(
                cell, block.package, Tech(GF180), ANSWER, None, None
            )
            if value < figure
        }
        self.assertEqual(sum(s.cuts for s in whole), len(short) + 1)

    def test_what_it_can_t_state_is_refused(self) -> None:
        """A matched group named in part, as a group's members' cuts are
        drawn alike; a device that is no matched one; a statement after the
        rows, which draw by it; and on a PDK that holds no figure for a
        matched device's cuts, as it declines nothing there."""
        pdk = fixture_pdk("sky130A")
        block = _pair(pdk, matched=True, minimal=True)
        for declined, wrong in (
            (("M1",), "names M1 of the matched group M1, M2 but not M2"),
            (("M3",), "M3 is no matched transistor or resistor"),
        ):
            with (
                self.subTest(declined=declined),
                self.assertRaisesRegex(LayoutError, wrong),
            ):
                _drawn(pdk, block, declined=declined)
        late, _ = diagrams.rows(
            block,
            "late.stk",
            pdk,
            diagrams.frame_of(
                'nmos := row("M1 M2 M3", sd = "down")', 'ground := rail("b")'
            ),
        )
        with self.assertRaisesRegex(LayoutError, "before anything is drawn"):
            late.state(no_matched_enclosures(why="a test's"))
        unheld = fixtures._unheld(pdk)
        with self.assertRaisesRegex(LayoutError, "nothing to decline"):
            _drawn(unheld, _pair(unheld, matched=True, minimal=True), declined=())
        with self.assertRaisesRegex(
            LayoutError, "has no matched transistor or resistor"
        ):
            _drawn(pdk, _pair(pdk, matched=False), declined=())


# The chain's resistor row, R2 turned a half, as a diagram of rows alone.
_CHAIN = """layout(
    frames = [
        frame(
            columns = [left_end(chain, body), right_end(chain, body)],
            rows = [chain := resistors("R1 R2", body := rail("b"), turned = ["R2"])],
        ),
    ],
)
"""


def _resistors(
    pdk: Pdk, matched: bool, via: bool = False, critical: str = ""
) -> tuple[Block, Cell]:
    """Two of the PDK's resistors in a chain, R1 and R2, moderately matched
    where `matched`, drawn in a resistor row placed from a diagram of rows
    alone (`_CHAIN`), R2 turned a half, so that the chain's
    middle, m, is both resistors' bottom heads, which an m1 wire joins;
    with `via`, a via1 on R1's head a, its pads the layers' own; with
    `critical`, that net stated resistance-critical."""
    netlist = Netlist()
    unit = pdk.resistor_class("poly_high").resistor(l=5000)
    netlist.add("R1", unit, a="a", b="m", body="b")
    netlist.add("R2", unit, a="m", b="z", body="b")
    if matched:
        netlist.add_intents(*moderate_match(("R1", "R2")))
    if critical:
        netlist.add_intents(ResistanceCritical(critical))
    block = netlist.build(
        "chain" if matched else "plain_chain",
        [inp("a"), out("m"), out("z"), inp("b")],
    )
    layout, native = diagrams.rows(
        block,
        "chain.stk",
        pdk,
        _CHAIN,
    )
    pins = native.pins
    tech = Tech(pdk)
    layout.cell.pin("a", "m1", pins["chain.R1.a"].rect)
    layout.cell.pin("z", "m1", pins["chain.R2.b"].rect)
    left, right = pins["chain.R1.b"].rect, pins["chain.R2.a"].rect
    y = (left.y0 + left.y1) // 2
    drawn = diagrams.wire(tech, "m", "m1", (left.cx, y), (right.cx, y))
    layout.cell.pin("m", "m1", left)
    layout.cell.pin("b", "m1", pins["chain.rail"].rect)
    if via:
        head = pins["chain.R1.a"].rect
        drawn += diagrams.via(tech, "a", head.cx, head.cy, "m1", "m2")
    diagrams.add(layout, drawn)
    return block, layout.finish()


class ResistorsTest(unittest.TestCase):
    def test_a_matched_resistor_s_heads_are_held(self) -> None:
        """On gf180mcuD, the heads of a matched pair of resistors have
        0.12 um of m1 around their contacts, which the check holds, each
        device's two heads; drawn as a PDK that holds no figure draws them,
        they fall short; unmatched, nothing is held."""
        block, cell = _resistors(GF180, matched=True)
        held = matched_cuts.cuts(cell, block.package, Tech(GF180), [])
        self.assertEqual({c.device for c in held}, {"R1", "R2"})
        self.assertEqual({c.net for c in held if c.device == "R1"}, {"a", "m"})
        (nearest,) = matched_cuts.findings(cell, block.package, Tech(GF180), ANSWER)
        self.assertGreaterEqual(nearest.value, 0.12 - 1e-9)
        unheld = fixtures._unheld(GF180)
        block, cell = _resistors(unheld, matched=True)
        findings = matched_cuts.findings(cell, block.package, Tech(GF180), ANSWER)
        self.assertEqual([f.item for f in findings], ["R1: contact", "R2: contact"])
        block, cell = _resistors(unheld, matched=False)
        self.assertEqual(
            matched_cuts.findings(cell, block.package, Tech(GF180), ANSWER), []
        )

    def test_sky130a_draws_li_over_a_matched_resistor_s_mcons(self) -> None:
        """On sky130A, a matched resistor's head draws its li 0.12 um past
        each mcon, wider than the licon slot under it, which held none at
        the figure, and the check holds them; drawn as a PDK that holds no
        figure draws them, li reaches 10 nm past them, short."""
        block, cell = _resistors(SKY130, matched=True)
        held = matched_cuts.cuts(cell, block.package, Tech(SKY130), [])
        mcons = [c for c in held if c.layer == "mcon"]
        self.assertEqual({c.device for c in mcons}, {"R1", "R2"})
        (nearest,) = matched_cuts.findings(
            cell, block.package, Tech(SKY130), SKY130_ANSWER
        )
        self.assertAlmostEqual(nearest.value, 0.12)
        block, cell = _resistors(fixtures._unheld(SKY130), matched=True)
        findings = matched_cuts.findings(
            cell, block.package, Tech(SKY130), SKY130_ANSWER
        )
        self.assertEqual([f.item for f in findings], ["R1: mcon", "R2: mcon"])
        for finding in findings:
            self.assertAlmostEqual(finding.value, 0.01)

    def test_a_matched_resistor_s_head_s_first_via1_is_held(self) -> None:
        """A via1 on R1's head a is held as R1's first via, short of the
        figure with the layers' own pads."""
        block, cell = _resistors(GF180, matched=True, via=True)
        held = matched_cuts.cuts(cell, block.package, Tech(GF180), [])
        (via,) = [c for c in held if c.layer == "via1"]
        self.assertEqual((via.device, via.net), ("R1", "a"))
        findings = matched_cuts.findings(cell, block.package, Tech(GF180), ANSWER)
        self.assertIn("R1: via1", [f.item for f in findings])

    def test_a_matched_resistor_whose_strip_isn_t_found_is_an_error(self) -> None:
        """A matched resistor whose strip the check doesn't find, here R1's,
        its head on a moved to another net, as a resistor drawn as strips in
        series would have a head on their joint, is an error, which the
        sign-off checks' action reports, rather than a resistor left out."""
        block, cell = _resistors(GF180, matched=True)
        (module,) = (m for m in block.package.modules if m.name == block.name)
        (r1,) = (d for d in module.netlist.devices if d.name == "R1")
        (rule,) = (
            r for r in Tech(GF180).rules.resistors if r.cell == r1.pdk_resistor.cell
        )
        cell.shapes = [
            dataclasses.replace(shape, net="q")
            if shape.layer == rule.head and shape.net == "a"
            else shape
            for shape in cell.shapes
        ]
        with self.assertRaisesRegex(
            matched_cuts.StripError,
            r"R1: no \w+ strip of \w+ whose heads are on a and m",
        ) as caught:
            matched_cuts.findings(cell, block.package, Tech(GF180), ANSWER)
        self.assertEqual(len(caught.exception.problems), 1)
        report = main.measure(cell.library("gf180mcuD"), block.package, GF180)
        (error,) = (e for e in report.errors if e.hazard == matched_cuts.HAZARD)
        self.assertIn("R1: no", error.reason)
        self.assertNotIn(matched_cuts.HAZARD, report.checked)


class ResistanceCriticalTest(unittest.TestCase):
    """A device that carries a net that the block states resistance-critical
    is drawn and held as a matched device is, on both PDKs."""

    def test_a_transistor_on_the_net_is_drawn_and_held_as_a_matched_one(
        self,
    ) -> None:
        """M3's drain, d3, stated resistance-critical: the rows draw its
        cuts by the PDK's figure, as a matched device's, its gates' too,
        and the check holds them, none short; M1 and M2, unmatched and on
        no such net, aren't held. Drawn as a PDK that holds no figure draws
        them, M3's fall short."""
        for pdk, tech, answer, cut in (
            (fixture_pdk("gf180mcuD"), Tech(GF180), ANSWER, "contact"),
            (fixture_pdk("sky130A"), Tech(SKY130), SKY130_ANSWER, "mcon"),
        ):
            with self.subTest(pdk=pdk.name):
                block = _pair(pdk, matched=False, critical="d3")
                cell = _drawn(pdk, block)
                fingers = fingers_lib.fingers(cell, block.package)
                held = matched_cuts.cuts(cell, block.package, tech, fingers)
                self.assertEqual({c.device for c in held}, {"M3"})
                self.assertTrue({"d3", "g3"} <= {c.net for c in held})
                (nearest,) = matched_cuts.findings(cell, block.package, tech, answer)
                self.assertEqual(nearest.item, f"M3: {cut}")
                self.assertAlmostEqual(nearest.value, 0.12)
                unheld = fixtures._unheld(pdk)
                block = _pair(unheld, matched=False, critical="d3")
                findings = matched_cuts.findings(
                    _drawn(unheld, block), block.package, tech, answer
                )
                self.assertEqual([f.item for f in findings], [f"M3: {cut}"])
                self.assertGreater(findings[0].ratio, 1)

    def test_a_resistor_with_an_end_on_the_net_is_drawn_and_held(self) -> None:
        """R1's end a stated resistance-critical: its heads are drawn by the
        figure and held, both of them, as a matched resistor's; R2, with no
        end on a, isn't."""
        for pdk, cut, answer in (
            (GF180, "contact", ANSWER),
            (SKY130, "mcon", SKY130_ANSWER),
        ):
            with self.subTest(pdk=pdk.name):
                block, cell = _resistors(pdk, matched=False, critical="a")
                held = matched_cuts.cuts(cell, block.package, Tech(pdk), [])
                self.assertEqual({c.device for c in held}, {"R1"})
                self.assertEqual({c.net for c in held if c.layer == cut}, {"a", "m"})
                (nearest,) = matched_cuts.findings(
                    cell, block.package, Tech(pdk), answer
                )
                self.assertGreaterEqual(nearest.value, 0.12 - 1e-9)


if __name__ == "__main__":
    unittest.main()
