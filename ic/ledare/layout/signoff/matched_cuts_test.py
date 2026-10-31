"""Tests the matched cuts' check of finished cells (matched_cuts.py): the
metal around a cut on every side, on shapes made up for it; and the cuts
that it holds, of matched transistors and resistors drawn by the rows and
the resistors on gf180mcuD, whose CO.6iii they meet, and drawn as a PDK
that holds no figure draws them, which falls short; an unmatched device's
cuts aren't held, and sky130A answers the hazard unchecked."""

from __future__ import annotations

import dataclasses
import unittest

from ic.ledare.layout import fingers as fingers_lib
from ic.ledare.layout.cell import Cell
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import Layout, resistors, row, tap
from ic.ledare.layout.signoff import fixtures, main, matched_cuts
from ic.ledare.layout.signoff.tap_distance_testing import fixture_pdk
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.pdk import signoff as signoff_lib
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.intents import moderate_match
from ic.ledare.schematic.schematic import Block, Netlist, inp, out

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
        cut = Rect(0, 0, 220, 220)
        self.assertEqual(matched_cuts.enclosure(cut, [Rect(10, -60, 240, 280)]), 0)
        self.assertEqual(matched_cuts.enclosure(cut, []), 0)


def _pair(pdk: Pdk, matched: bool) -> Block:
    """A pair of NMOS, M1 and M2, and an unmatched M3 beside them, moderately
    matched where `matched`."""
    core = pdk.device_class("core")
    netlist = Netlist()
    w, length = 1000, 2 * core.min_length_nm
    for name, d in (("M1", "d1"), ("M2", "d2"), ("M3", "d3")):
        netlist.add(name, core.nmos(w=w, l=length), d=d, g="g" + d[1], s="b", b="b")
    if matched:
        netlist.add_intents(*moderate_match(("M1", "M2")))
    ports = [inp(f"g{i}") for i in (1, 2, 3)] + [out(f"d{i}") for i in (1, 2, 3)]
    return netlist.build("pair" if matched else "unmatched", ports)


def _drawn(pdk: Pdk, block: Block) -> Cell:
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
        contacts have 20 nm of m1 on their narrowest side, six times short of
        0.12 um, each device's at its worst; unmatched, nothing is held."""
        unheld = fixtures._unheld(fixture_pdk("gf180mcuD"))
        block = _pair(unheld, matched=True)
        cell = _drawn(unheld, block)
        findings = matched_cuts.findings(cell, block.package, Tech(GF180), ANSWER)
        self.assertEqual([f.item for f in findings], ["M1: contact", "M2: contact"])
        for finding in findings:
            self.assertAlmostEqual(finding.value, 0.02)
            self.assertAlmostEqual(finding.ratio, 6)
            self.assertIn("m1 reaches 0.02 um past a contact", finding.context)
        plain = _pair(unheld, matched=False)
        cell = _drawn(unheld, plain)
        self.assertEqual(
            matched_cuts.findings(cell, plain.package, Tech(GF180), ANSWER), []
        )

    def test_sky130a_draws_and_holds_them_as_any_other_s(self) -> None:
        """sky130A answers the hazard unchecked: the rows draw a matched
        pair's contacts as they draw an unmatched one's, and the check finds
        nothing."""
        pdk = fixture_pdk("sky130A")
        matched = _drawn(pdk, _pair(pdk, matched=True))
        plain = _drawn(pdk, _pair(pdk, matched=False))
        self.assertEqual(
            sorted((s.layer, s.rect, s.net) for _, s in matched.flat()),
            sorted((s.layer, s.rect, s.net) for _, s in plain.flat()),
        )
        answer = signoff_lib.load(SKY130).matched_cuts
        self.assertEqual(answer.WhichOneof("answer"), "unchecked")
        block = _pair(pdk, matched=True)
        self.assertEqual(
            matched_cuts.findings(matched, block.package, Tech(SKY130), answer), []
        )


def _resistors(pdk: Pdk, matched: bool) -> tuple[Block, Cell]:
    """Two of the PDK's resistors in a chain, R1 and R2, moderately matched
    where `matched`, drawn in a resistor row, R2 turned, so that the chain's
    middle, m, is both resistors' bottom heads, which an m1 wire joins."""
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
