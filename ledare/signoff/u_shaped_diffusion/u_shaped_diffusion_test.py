"""Tests the U-shaped diffusion's check of cells (u_shaped_diffusion.py)
drawn with the rows on both PDKs: a dummy switch narrower than the switches
on both sides of it, a "~" on each side, draws a U, shallow, which the
check finds, turned up and down, named by the dummy on its floor; a step
between two widths, one "~", draws none; rectangles of a U drawn by hand,
named by their nets where no gate stands on the floor, and a ring, none,
but a U of a ring's outline, its hole ignored; a finding's count of Us,
which a decline pins; the check's run by the PDK's answer; and the Rust
path that the sign-off program reads it through (`_report.Cells`,
signoff/cells/rings.rs) held to the Python's on the same cells."""

from __future__ import annotations

import unittest

from ledare import listing
from ledare.circuit import circuit_pb2
from ledare.layout import fingers as fingers_lib
from ledare.layout.cell import Cell, Shape
from ledare.layout.geometry import Rect
from ledare.layout.tech import TechError
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import signoff as signoff_lib
from ledare.pdk import signoff_pb2
from ledare.schematic.schematic import Block, Netlist, ground, inout
from ledare.signoff import _report, answers_reading, diagrams, measuring, report_pb2
from ledare.signoff.u_shaped_diffusion import u_shaped_diffusion

PDKS = ("gf180mcuD", "sky130A")
GF180 = pdk_lib.load("gf180mcuD")
SH6 = signoff_lib.load(GF180).u_shaped_diffusion


def _block(pdk: pdk_lib.Pdk) -> Block:
    """NMOS switches of one finger 1 um wide, M1 from a to y and M2 from y
    to b, and MD1 between them, a dummy switch on y half as wide."""
    core = pdk.device_class("core")
    netlist = Netlist()
    switch = core.nmos(w=1000, l=core.min_length_nm)
    netlist.add("M1", switch, d="y", g="g1", s="a", b="vss")
    netlist.add(
        "MD1", core.nmos(w=500, l=core.min_length_nm), d="y", g="gd", s="y", b="vss"
    )
    netlist.add("M2", switch, d="y", g="g2", s="b", b="vss")
    ports = [inout(n) for n in ("a", "b", "y", "g1", "g2", "gd")]
    return netlist.build("u_check", [*ports, ground("vss")])


def _drawn(pdk: pdk_lib.Pdk, names: str, up: bool = True) -> tuple[Block, Cell]:
    """The row `names` above the taps of vss, turned `up` or the other way,
    unrouted, as the sign-off checks read a cell: placed from a diagram of
    rows alone."""
    block = _block(pdk)
    sd = "up" if up else "down"
    layout, _ = diagrams.rows(
        block,
        "u_shaped.stk",
        pdk,
        diagrams.frame_of(f'row := row("{names}", sd = "{sd}")', 'vss := rail("vss")'),
    )
    layout.cell.freeze()
    return block, layout.cell


def _hand(shapes: list[Shape]) -> Cell:
    cell = Cell("hand")
    cell.shapes = shapes
    cell.freeze()
    return cell


class FindingsTest(unittest.TestCase):
    def test_a_narrower_group_between_two_draws_a_u(self) -> None:
        """MD1 between M1 and M2, a "~" on each side: one U, its floor MD1's
        diffusion, its mouth as wide as MD1's gate and the regions either
        side of it, its walls half a micron, the widths' difference."""
        for name in PDKS:
            for up in (True, False):
                with self.subTest(name, up=up):
                    block, cell = _drawn(pdk_lib.load(name), "M1 ~ MD1 ~ M2", up)
                    (u,) = u_shaped_diffusion.us(cell.shapes)
                    self.assertEqual(u.walls, (500, 500))
                    least = pdk_lib.load(name).device_class("core").min_length_nm
                    self.assertGreater(u.mouth, least)
                    found = u_shaped_diffusion.findings(
                        cell, SH6, fingers=fingers_lib.fingers(cell, block.package)
                    )
                    (finding,) = found
                    self.assertEqual(finding.item, "MD1")
                    self.assertEqual(
                        (finding.hazard, finding.source),
                        ("u_shaped_diffusion", SH6.source),
                    )
                    self.assertTrue(finding.guideline)
                    self.assertFalse(finding.limit)
                    self.assertIn("a U of COMP with a mouth", finding.context)
                    self.assertIn("0.5 and 0.5 um deep", finding.context)
                    self.assertIn("SH.6", finding.context)

    def test_a_step_between_two_widths_draws_none(self) -> None:
        for name in PDKS:
            with self.subTest(name):
                block, cell = _drawn(pdk_lib.load(name), "M1 ~ MD1 M2")
                self.assertEqual(u_shaped_diffusion.us(cell.shapes), [])
                self.assertEqual(
                    u_shaped_diffusion.findings(
                        cell, SH6, fingers=fingers_lib.fingers(cell, block.package)
                    ),
                    [],
                )

    def test_rectangles_drawn_by_hand(self) -> None:
        """A U of three rectangles on a net, its walls 600 and 200 nm deep,
        named by the net, as no gate stands on its floor; the same closed
        into a ring, none; an L, none."""
        u = [
            Shape("diff", Rect(0, 0, 3000, 1000), "n"),
            Shape("diff", Rect(0, 1000, 1000, 1200), "n"),
            Shape("tap", Rect(2000, 1000, 3000, 1600), "m"),
        ]
        (found,) = u_shaped_diffusion.us(u)
        self.assertEqual(found.walls, (600, 200))
        self.assertEqual(found.mouth, 1000)
        (finding,) = u_shaped_diffusion.findings(_hand(u), SH6)
        self.assertEqual(finding.item, "n")
        ring = [*u, Shape("diff", Rect(0, 1200, 3000, 2000), "n")]
        self.assertEqual(u_shaped_diffusion.us(ring), [])
        letter = [u[0], Shape("diff", Rect(0, 1000, 1000, 1500), "n")]
        self.assertEqual(u_shaped_diffusion.us(letter), [])

    def test_a_hole_hides_no_u_of_the_outline(self) -> None:
        """A ring of taps, its hole 1 um square, and on the outside of its
        top a notch 1 um wide and 0.2 um deep: the U of the outline, the
        hole ignored on its own."""
        ring = [
            Shape("tap", Rect(0, 0, 4000, 1000), "n"),
            Shape("tap", Rect(0, 1000, 1000, 2000), "n"),
            Shape("tap", Rect(2000, 1000, 4000, 2000), "n"),
            Shape("tap", Rect(0, 2000, 4000, 2800), "n"),
            Shape("tap", Rect(0, 2800, 1500, 3000), "n"),
            Shape("tap", Rect(2500, 2800, 4000, 3000), "n"),
        ]
        (found,) = u_shaped_diffusion.us(ring)
        self.assertEqual((found.mouth, found.walls), (1000, (200, 200)))
        (finding,) = u_shaped_diffusion.findings(_hand(ring), SH6)
        self.assertEqual((finding.item, finding.value), ("n", 1))

    def test_a_decline_is_of_as_many_us_as_it_states(self) -> None:
        """Two Us on one net, each named by it, are one finding of two Us,
        which a decline of one U refuses and one of two accepts; one U
        more under a declined item fails the decline."""
        one = [
            Shape("diff", Rect(0, 0, 3000, 1000), "n"),
            Shape("diff", Rect(0, 1000, 1000, 1200), "n"),
            Shape("diff", Rect(2000, 1000, 3000, 1200), "n"),
        ]
        two = [*one, *(Shape(s.layer, s.rect.moved(5000, 0), s.net) for s in one)]
        for shapes, count in ((one, 1), (two, 2)):
            with self.subTest(count=count):
                found = u_shaped_diffusion.findings(_hand(shapes), SH6)
                self.assertEqual([(f.item, f.value) for f in found], [("n", count)])
                report = report_pb2.SignoffReport(
                    cell="hand", pdk="gf180mcuD", findings=found
                )
                for pinned in (1, 2):
                    known = {
                        "u_shaped_diffusion": {"n": listing.Entry("a test's", pinned)}
                    }
                    problems = answers_reading.signoff_problems(report, known)
                    if pinned == count:
                        self.assertEqual(problems, [])
                    else:
                        (problem,) = problems
                        self.assertIn(
                            f"has {count} U{'s' if count > 1 else ''}, not the "
                            f"{pinned} that its guideline_decline pins",
                            problem,
                        )

    def test_it_runs_by_the_pdk_s_answer(self) -> None:
        """gf180mcuD answers it by SH.6, which the sign-off checks' action
        runs; sky130A unchecked, which it lists without a finding."""
        for name in PDKS:
            with self.subTest(name):
                pdk = pdk_lib.load(name)
                block, cell = _drawn(pdk, "M1 ~ MD1 ~ M2")
                found = measuring.measure(cell.library(pdk.name), block.package, pdk)
                items = [
                    f.item for f in found.findings if f.hazard == "u_shaped_diffusion"
                ]
                if signoff_lib.load(pdk).u_shaped_diffusion.HasField("limits"):
                    self.assertIn("u_shaped_diffusion", found.checked)
                    self.assertEqual(items, ["MD1"])
                else:
                    self.assertEqual(items, [])
                    self.assertIn(
                        "u_shaped_diffusion", [u.hazard for u in found.unchecked]
                    )
        unchecked = signoff_pb2.UShapedDiffusion()
        unchecked.unchecked.reason = "a test's"
        block, cell = _drawn(GF180, "M1 ~ MD1 ~ M2")
        self.assertEqual(u_shaped_diffusion.findings(cell, unchecked), [])


class RustPathTest(unittest.TestCase):
    def test_the_cells_in_rust_find_as_the_python(self) -> None:
        """The Us and the pieces held of the rows drawn, turned up and down,
        with their own fingers, and of rectangles drawn by hand, whose
        circuit has no device, through `_report.Cells`, as the Python finds
        them."""
        hand = circuit_pb2.Package(top="hand")
        hand.modules.add(name="hand").netlist.SetInParent()
        u = [
            Shape("diff", Rect(0, 0, 3000, 1000), "n"),
            Shape("diff", Rect(0, 1000, 1000, 1200), "n"),
            Shape("tap", Rect(2000, 1000, 3000, 1600), "m"),
        ]
        cases: list[tuple[str, Cell, circuit_pb2.Package, pdk_lib.Pdk]] = [
            ("u", _hand(u), hand, GF180),
            (
                "ring",
                _hand([*u, Shape("diff", Rect(0, 1200, 3000, 2000), "n")]),
                hand,
                GF180,
            ),
        ]
        for name in PDKS:
            pdk = pdk_lib.load(name)
            for row, up in (
                ("M1 ~ MD1 ~ M2", True),
                ("M1 ~ MD1 ~ M2", False),
                ("M1 ~ MD1 M2", True),
            ):
                block, cell = _drawn(pdk, row, up)
                cases.append((f"{name} {row} {up}", cell, block.package, pdk))
        for label, cell, package, pdk in cases:
            with self.subTest(label):
                cells = _report.Cells(
                    cell.library(pdk.name).SerializeToString(),
                    package.SerializeToString(),
                    pdk.descriptor.SerializeToString(),
                    TechError,
                )
                found = [
                    report_pb2.SignoffFinding.FromString(f)
                    for f in cells.u_shaped_diffusion(SH6.SerializeToString())
                ]
                own = fingers_lib.fingers(cell, package)
                self.assertEqual(
                    found, u_shaped_diffusion.findings(cell, SH6, fingers=own)
                )
                self.assertEqual(cells.u_shaped_held(), u_shaped_diffusion.held(cell))

    def test_the_cells_in_rust_give_their_items_in_order(self) -> None:
        """Three Us of one count each, on nets drawn z, a and aa: the
        binding gives their findings a, aa, z, as the Python orders its
        items (!1269's review)."""
        one = [
            Shape("diff", Rect(0, 0, 3000, 1000), "n"),
            Shape("diff", Rect(0, 1000, 1000, 1200), "n"),
            Shape("diff", Rect(2000, 1000, 3000, 1200), "n"),
        ]
        shapes = [
            Shape(s.layer, s.rect.moved(5000 * k, 0), net)
            for k, net in enumerate(("z", "a", "aa"))
            for s in one
        ]
        cell = _hand(shapes)
        hand = circuit_pb2.Package(top="hand")
        hand.modules.add(name="hand").netlist.SetInParent()
        cells = _report.Cells(
            cell.library(GF180.name).SerializeToString(),
            hand.SerializeToString(),
            GF180.descriptor.SerializeToString(),
            TechError,
        )
        found = [
            report_pb2.SignoffFinding.FromString(f)
            for f in cells.u_shaped_diffusion(SH6.SerializeToString())
        ]
        self.assertEqual(
            [(f.item, f.value) for f in found], [("a", 1), ("aa", 1), ("z", 1)]
        )
        self.assertEqual(found, u_shaped_diffusion.findings(cell, SH6))


class SurrogateTest(unittest.TestCase):
    def test_a_net_that_isnt_utf8_on_another_layer_is_never_read(self) -> None:
        """A lone surrogate in the net of an m1 shape, which the check never
        reads, as the Python before the crate read only COMP's."""
        other = _hand([Shape("m1", Rect(0, 0, 1, 1), "\ud800")])
        self.assertEqual(u_shaped_diffusion.held(other), 0)
        self.assertEqual(u_shaped_diffusion.us(other.shapes), [])
        self.assertEqual(u_shaped_diffusion.findings(other, SH6), [])


if __name__ == "__main__":
    unittest.main()
