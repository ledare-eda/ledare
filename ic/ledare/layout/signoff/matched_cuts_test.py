"""Tests the matched cuts' check of finished cells (matched_cuts.py): the
metal around a cut on every side, on shapes made up for it; and the cuts
that it holds, of matched transistors and resistors drawn by the rows and
the resistors on gf180mcuD, whose CO.6iii they meet, and drawn as a PDK
that holds no figure draws them, which falls short; the first via1 that
stands on a matched device's strap, with the least metal, which falls
short of Vn.3iii and Vn.4iii, and one at the end of a wire that leaves
the device's metal, but not one on m1 that joins it through m2 alone; an
unmatched device's cuts aren't held, and sky130A
answers the hazard unchecked."""

from __future__ import annotations

import dataclasses
import unittest

from ic.ledare import units_pb2
from ic.ledare.layout import fingers as fingers_lib
from ic.ledare.layout import relaxed_rules
from ic.ledare.layout.cell import Cell
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import Layout, layout, resistors, row, tap
from ic.ledare.layout.signoff import fixtures, main, matched_cuts
from ic.ledare.layout.signoff.tap_distance_testing import fixture_pdk
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.pdk import signoff as signoff_lib
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.intents import minimal_match, moderate_match
from ic.ledare.schematic.schematic import Block, Netlist, generator, ground, inp, out

GF180 = pdk_lib.load("gf180mcuD")
SKY130 = pdk_lib.load("sky130A")
ANSWER = signoff_lib.load(GF180).matched_cuts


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


def _pair(pdk: Pdk, matched: bool, minimal: bool = False) -> Block:
    """A pair of NMOS, M1 and M2, and an unmatched M3 beside them, moderately
    matched where `matched`, or minimally where `minimal` too."""
    core = pdk.device_class("core")
    netlist = Netlist()
    w, length = 1000, 2 * core.min_length_nm
    for name, d in (("M1", "d1"), ("M2", "d2"), ("M3", "d3")):
        netlist.add(name, core.nmos(w=w, l=length), d=d, g="g" + d[1], s="b", b="b")
    if matched:
        preset = minimal_match if minimal else moderate_match
        netlist.add_intents(*preset(("M1", "M2")))
    ports = [inp(f"g{i}") for i in (1, 2, 3)] + [out(f"d{i}") for i in (1, 2, 3)]
    return netlist.build("pair" if matched else "unmatched", ports)


def _drawn(pdk: Pdk, block: Block, via: str = "") -> Cell:
    """`block`'s row over its tap, its sources strapped to the rail and its
    other terminals pins. With `via` "strap", a via1 to m2 stands on M1's
    drain strap, at its window's middle, its pads the layers' own
    (`Layout.via`): the least metal, 0.1 um of m1 on its narrowest side and
    10 nm of m2. With "past", one at the end of an m1 wire that leaves M1's
    head 1 um beyond the row. With "apart", one on M1's head and one 1 um
    beyond the row, joined by m2 alone. With "rail", one on the ground's
    tap rail, which the sources' m1 joins. With "chain", one at the end of
    two m1 wires that leave M1's head, up and then left."""
    layout = Layout(block, pdk)
    native = layout.place_rows(
        row("M1 M2 M3", name="nmos", sd="down"), tap("b", name="ground")
    )
    width = Tech(pdk).width("m1")
    rail = native.pins["ground.rail"].rect
    for key, shape in native.pins.items():
        net = key.split(".")[1]
        if key.startswith("nmos.b.sd."):
            x = shape.rect.cx
            layout.wire("b", "m1", (x, shape.rect.y1 - width // 2), (x, rail.cy))
        elif net != "b" and not key.startswith("ground."):
            layout.pin(net, "m1", shape.rect)
    if via == "strap":
        (window,) = [s.rect for k, s in native.pins.items() if k.startswith("nmos.d1.")]
        layout.via("d1", window.cx, window.cy, "m1", "m2")
    elif via == "past":
        (window,) = [s.rect for k, s in native.pins.items() if k.startswith("nmos.g1.")]
        end = window.y1 + 1000
        layout.wire("g1", "m1", (window.cx, window.y1 - width // 2), (window.cx, end))
        layout.via("g1", window.cx, end, "m1", "m2")
    elif via == "rail":
        # Half a um in from the rail's end, clear of the sources' straps: a
        # um in, its m1 pad, taller than the rail, stood 15 nm from M1's
        # source strap, a notch that finish finds (connectivity.notches).
        rail_rect = native.pins["ground.rail"].rect
        layout.via("b", rail_rect.x0 + 500, rail_rect.cy, "m1", "m2")
    elif via == "chain":
        (window,) = [s.rect for k, s in native.pins.items() if k.startswith("nmos.g1.")]
        up = window.y1 + 1000
        layout.wire("g1", "m1", (window.cx, window.y1 - width // 2), (window.cx, up))
        layout.wire("g1", "m1", (window.cx, up), (window.cx - 1500, up))
        layout.via("g1", window.cx - 1500, up, "m1", "m2")
    elif via == "apart":
        (window,) = [s.rect for k, s in native.pins.items() if k.startswith("nmos.g1.")]
        end = window.y1 + 1000
        layout.via("g1", window.cx, window.cy, "m1", "m2")
        layout.wire("g1", "m2", (window.cx, window.cy), (window.cx, end))
        layout.via("g1", window.cx, end, "m1", "m2")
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


@layout(schematic=pair_block)
def pair_block_layout(p: units_pb2.Length, layout: Layout) -> None:
    """The pair's row over its tap, its sources strapped to the rail and
    its other terminals pins."""
    native = layout.place_rows(
        row("M1 M2", name="nmos", sd="down"), tap("b", name="ground")
    )
    width = Tech(layout.pdk).width("m1")
    rail = native.pins["ground.rail"].rect
    for key, shape in native.pins.items():
        net = key.split(".")[1]
        if key.startswith("nmos.b.sd."):
            x = shape.rect.cx
            layout.wire("b", "m1", (x, shape.rect.y1 - width // 2), (x, rail.cy))
        elif net != "b" and not key.startswith("ground."):
            layout.pin(net, "m1", shape.rect)
    layout.pin("b", "m1", rail)


@generator(parameters=units_pb2.Length, ports=_PAIR_PORTS)
def parent_block(p: units_pb2.Length, pdk: Pdk, netlist: Netlist) -> None:
    """The pair placed as X1."""
    netlist.add("X1", pair_block(p, pdk), g1="g1", g2="g2", d1="d1", d2="d2", b="b")


@layout(schematic=parent_block)
def parent_block_layout(p: units_pb2.Length, layout: Layout) -> None:
    """X1 at the origin, its pins the parent's, on metal of the parent's
    over them, and a via1 on X1's d1 drawn in the parent, its pads the
    layers' own."""
    x1 = layout.instance("X1", pair_block_layout)
    for pin in x1.cell.pins:
        rect = x1.transform.rect(pin.rect)
        layout.add(pin.layer, rect, pin.net)
        layout.pin(pin.net, pin.layer, rect)
        if pin.net == "d1":
            layout.via("d1", rect.cx, rect.cy, "m1", "m2")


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
        cell = parent_block_layout(params, pdk)
        fingers = fingers_lib.fingers(cell, block.package)
        held = matched_cuts.cuts(cell, block.package, Tech(GF180), fingers)
        (via,) = [c for c in held if c.layer == "via1"]
        self.assertEqual((via.device, via.net), ("X1:M1", "d1"))

    def test_sky130a_draws_and_holds_them_as_any_other_s(self) -> None:
        """sky130A answers the hazard unchecked: the rows draw a matched
        pair's contacts as they draw an unmatched one's, and the check finds
        nothing. The pair is matched minimally, as the rows turn a
        moderate one's M1 to have its source on the side of M2's, which
        moves the source that it shares from between M1 and M2 to between
        M2 and M3 (rows/planning.py, `_parallel`)."""
        pdk = fixture_pdk("sky130A")
        matched = _drawn(pdk, _pair(pdk, matched=True, minimal=True))
        plain = _drawn(pdk, _pair(pdk, matched=False))
        self.assertEqual(
            sorted((s.layer, s.rect, s.net) for _, s in matched.flat()),
            sorted((s.layer, s.rect, s.net) for _, s in plain.flat()),
        )
        answer = signoff_lib.load(SKY130).matched_cuts
        self.assertEqual(answer.WhichOneof("answer"), "unchecked")
        block = _pair(pdk, matched=True, minimal=True)
        self.assertEqual(
            matched_cuts.findings(matched, block.package, Tech(SKY130), answer), []
        )


def _resistors(pdk: Pdk, matched: bool, via: bool = False) -> tuple[Block, Cell]:
    """Two of the PDK's resistors in a chain, R1 and R2, moderately matched
    where `matched`, drawn in a resistor row, R2 turned, so that the chain's
    middle, m, is both resistors' bottom heads, which an m1 wire joins;
    with `via`, a via1 on R1's head a, its pads the layers' own."""
    netlist = Netlist()
    unit = pdk.resistor_class("poly_high").resistor(l=5000)
    netlist.add("R1", unit, a="a", b="m", body="b")
    netlist.add("R2", unit, a="m", b="z", body="b")
    if matched:
        netlist.add_intents(*moderate_match(("R1", "R2")))
    block = netlist.build(
        "chain" if matched else "plain_chain",
        [inp("a"), out("m"), out("z"), inp("b")],
    )
    layout = Layout(block, pdk)
    native = layout.place_rows(resistors("R1 R2", name="chain", flipped=("R2",)))
    pins = native.pins
    layout.pin("a", "m1", pins["chain.R1.a"].rect)
    layout.pin("z", "m1", pins["chain.R2.b"].rect)
    left, right = pins["chain.R1.b"].rect, pins["chain.R2.a"].rect
    y = (left.y0 + left.y1) // 2
    layout.wire("m", "m1", (left.cx, y), (right.cx, y))
    layout.pin("m", "m1", left)
    layout.pin("b", "m1", pins["chain.rail"].rect)
    if via:
        head = pins["chain.R1.a"].rect
        layout.via("a", head.cx, head.cy, "m1", "m2")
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


if __name__ == "__main__":
    unittest.main()
