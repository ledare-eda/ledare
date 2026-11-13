"""Tests the contact coverage's check of finished cells
(contact_coverage.py) and the sign-off report that the action writes with
it (signoff/main.py): each stretch of a shape that no cut reaches, on
shapes made up
for it, and the inverter of Ledare's layout tests drawn on both PDKs, held
to sky130A's licon.12 and li.2, to Ledare's estimate of gf180mcuD's DMF.4
and to figures made up for it; and DMF.4's three layouts of a transistor's
contacts and DFM.10's corner contact, held to that estimate."""

from __future__ import annotations

import unittest

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import inverter_case
from ic.ledare.layout.cell import Cell
from ic.ledare.layout.devices import primitives
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import Layout
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.pdk import signoff as signoff_lib
from ic.ledare.pdk import signoff_pb2
from ic.ledare.schematic.schematic import Block, Netlist, ground, inp, out, supply
from ic.ledare.signoff import main
from ic.ledare.signoff.contact_coverage import contact_coverage

PDKS = ("gf180mcuD", "sky130A")
SKY130 = pdk_lib.load("sky130A")
RULES = signoff_lib.load(SKY130).contact_coverage
GF180 = pdk_lib.load("gf180mcuD")
# gf180mcuD's answer as the sign-off checks' action reads it, filled from
# Ledare's estimate of DMF.4 (gf180mcuD_estimates.txtpb).
ESTIMATED = main.checked_answers(GF180).answers.contact_coverage


def _inverter(pdk: pdk_lib.Pdk) -> tuple[Block, Cell]:
    core = pdk.device_class("core")
    netlist = Netlist()
    w, l = 1000, core.min_length_nm
    netlist.add("MP", core.pmos(w=2 * w, l=l), d="y", g="a", s="vdd", b="vdd")
    netlist.add("MN", core.nmos(w=w, l=l), d="y", g="a", s="vss", b="vss")
    block = netlist.build(
        "inverter", [inp("a"), out("y"), supply("vdd"), ground("vss")]
    )
    layout = Layout(block, pdk)
    inverter_case.draw_inverter(layout)
    return block, layout.finish()


def _answer(diffusion_nm: int, squares: float) -> signoff_pb2.ContactCoverage:
    """sky130A's answer, with figures `diffusion_nm` and `squares` of li."""
    answer = signoff_pb2.ContactCoverage()
    answer.CopyFrom(RULES)
    answer.limits.diffusion_without_contact_nm = diffusion_nm
    del answer.limits.conductors[:]
    answer.limits.conductors.add(layer="li", at_most_squares=squares)
    return answer


class RunsTest(unittest.TestCase):
    """The runs of shapes that no cut reaches, each by its widest stretch."""

    shape = Rect(0, 0, 200, 10_000)

    def _widest(
        self, shapes: list[Rect], cuts: list[Rect], squares: bool = False
    ) -> contact_coverage.Run:
        along = [r.height >= r.width for r in shapes]
        found = contact_coverage.runs(shapes, cuts, along, squares)
        return max(found, key=lambda run: run.squares if squares else run.length)

    def test_between_cuts_and_from_the_ends(self) -> None:
        cuts = [Rect(0, 1000, 200, 1200), Rect(0, 5000, 200, 5200)]
        found = self._widest([self.shape], cuts)
        self.assertEqual(found.length, 4800)
        self.assertEqual((found.x, found.y), (100, 5200 + 2400))
        cuts.append(Rect(0, 3000, 200, 3200))
        self.assertEqual(self._widest([self.shape], cuts).length, 10_000 - 5200)

    def test_a_shape_that_no_cut_reaches_is_one_run(self) -> None:
        away = [Rect(1000, 0, 1200, 200)]
        found = self._widest([self.shape], away, squares=True)
        self.assertEqual(found.length, 10_000)
        self.assertEqual(found.squares, 50)

    def test_cuts_that_overlap_reach_as_one(self) -> None:
        cuts = [Rect(0, 0, 200, 4000), Rect(0, 3000, 200, 6000)]
        self.assertEqual(self._widest([self.shape], cuts).length, 4000)

    def test_a_chain_runs_from_its_nearest_cut(self) -> None:
        """The review's L of li: 8 squares along x, an mcon at its start,
        and 9 along y from its far end, which no cut reaches: 6.5 squares
        from the mcon to the middle of their overlap and 8.5 on to the L's
        end, 15, where each shape alone is within 10."""
        w = 170
        along_x = Rect(0, 0, 8 * w, w)
        along_y = Rect(7 * w, 0, 8 * w, 9 * w)
        mcon = [Rect(0, 0, w, w)]
        found = self._widest([along_x, along_y], mcon, squares=True)
        self.assertAlmostEqual(found.squares, 15)
        alone = [
            self._widest([r], mcon, squares=True).squares for r in (along_x, along_y)
        ]
        self.assertEqual(max(alone), 9)
        # A cut at their overlap ends the run there.
        overlap = Rect(7 * w, 0, 8 * w, w)
        found = self._widest([along_x, along_y], [*mcon, overlap], squares=True)
        self.assertAlmostEqual(found.squares, 8)

    def test_the_review_s_l_falls_short(self) -> None:
        """The L of li in a cell of its own, held to sky130A's li.2."""
        w = 170
        cell = Cell("l_of_li")
        cell.add("li", Rect(0, 0, 8 * w, w), "a")
        cell.add("li", Rect(7 * w, 0, 8 * w, 9 * w), "a")
        cell.add("mcon", Rect(0, 0, w, w), "a")
        cell.freeze()
        found = contact_coverage.findings(
            cell, circuit_pb2.Package(), SKY130.descriptor, RULES
        )
        (li,) = [f for f in found if f.item == "a: li"]
        self.assertAlmostEqual(li.value, 15)
        self.assertGreater(li.ratio, 1)


class FindingsTest(unittest.TestCase):
    def test_the_items_that_come_nearest_where_none_falls_short(self) -> None:
        """On sky130A, one finding of each figure, a net's diffusion and a
        net's li, its stretch against the figure; the rows contact every
        source and drain along it, and every li strip."""
        block, cell = _inverter(SKY130)
        found = contact_coverage.findings(cell, block.package, SKY130.descriptor, RULES)
        self.assertEqual(
            [(f.unit, f.limit) for f in found], [("um", 5.7), ("squares", 10)]
        )
        diffusion, li = found
        self.assertTrue(diffusion.item.endswith(": diff"), diffusion.item)
        self.assertTrue(li.item.endswith(": li"), li.item)
        for finding in found:
            with self.subTest(finding.item):
                self.assertEqual(finding.hazard, "contact_coverage")
                self.assertLess(finding.ratio, 1)
                self.assertAlmostEqual(finding.ratio, finding.value / finding.limit)
                self.assertTrue(finding.guideline)
                self.assertEqual(finding.source, RULES.source)

    def test_every_item_that_falls_short_worst_first(self) -> None:
        """Held to figures that every shape falls short of, each net's
        diffusion and li is a finding, each figure's worst first."""
        block, cell = _inverter(SKY130)
        found = contact_coverage.findings(
            cell, block.package, SKY130.descriptor, _answer(5, 0.01)
        )
        nets = {s.net for s in cell.shapes if s.layer == "diff" and s.net}
        diffusion = [f for f in found if f.unit == "um"]
        self.assertEqual(
            sorted(f.item for f in diffusion), [f"{n}: diff" for n in sorted(nets)]
        )
        li = [f for f in found if f.unit == "squares"]
        self.assertTrue(li)
        for kind in (diffusion, li):
            self.assertTrue(all(f.ratio > 1 for f in kind))
            self.assertEqual(
                [f.ratio for f in kind], sorted((f.ratio for f in kind), reverse=True)
            )

    def test_a_placed_block_s_nets_are_the_parent_s(self) -> None:
        """The inverter placed as X1: its ports' shapes by the parent's nets
        that the instance joins them to."""
        child, cell = _inverter(SKY130)
        netlist = Netlist()
        netlist.add("X1", child, a="in", y="mid", vdd="vdd", vss="vss")
        parent = netlist.build(
            "parent", [inp("in"), out("mid"), supply("vdd"), ground("vss")]
        )
        top = Cell(parent.name)
        top.place("X1", cell)
        top.freeze()
        found = contact_coverage.findings(
            top, parent.package, SKY130.descriptor, _answer(5, 0.01)
        )
        self.assertIn("mid: diff", [f.item for f in found])
        self.assertNotIn("y: diff", [f.item for f in found])

    def test_a_pdk_that_doesn_t_answer_by_its_figures_finds_nothing(self) -> None:
        block, cell = _inverter(SKY130)
        gf180 = signoff_lib.load(pdk_lib.load("gf180mcuD")).contact_coverage
        self.assertEqual(
            contact_coverage.findings(cell, block.package, SKY130.descriptor, gf180),
            [],
        )

    def test_every_item_where_the_figures_are_ledare_s_estimate(self) -> None:
        """With `every`, as where the figures are Ledare's estimate, every
        net's diffusion and li is a finding, those within the figures too,
        worst first, so that a block's own figure in their place holds
        each."""
        block, cell = _inverter(SKY130)
        found = contact_coverage.findings(
            cell, block.package, SKY130.descriptor, RULES, every=True
        )
        nets = {s.net for s in cell.shapes if s.layer == "diff" and s.net}
        diffusion = [f for f in found if f.unit == "um"]
        self.assertEqual(
            sorted(f.item for f in diffusion), [f"{n}: diff" for n in sorted(nets)]
        )
        self.assertTrue(all(f.ratio < 1 for f in found))
        self.assertEqual(
            [f.ratio for f in diffusion],
            sorted((f.ratio for f in diffusion), reverse=True),
        )
        self.assertGreater(len([f for f in found if f.unit == "squares"]), 1)


def _region(contacts: str, width: int) -> Cell:
    """A transistor's source and drain, each `width` along its gate, beside
    its channel, on gf180mcuD, with their contacts drawn as DMF.4's layouts
    draw them: "corner", one at a corner of each, diagonally opposite, as
    layout-a and DFM.10's T1; "centre", one in the middle of each, as
    layout-b; "column", a column across each at CO.2a's space, centred,
    as layout-c and the rows (`primitives.cuts`); or "pinned", the same
    column from the region's bottom end."""
    tech = Tech(GF180)
    size = tech.cut("contact").size_nm
    end = tech.enclosure("diff", "contact").ends
    side = 500
    channel = Rect(side, 0, side + 280, width)
    cell = Cell(f"dmf4_{contacts}")
    cell.add("diff", channel, "")
    for net, x0 in (("s", 0), ("d", channel.x1)):
        region = Rect(x0, 0, x0 + side, width)
        cell.add("diff", region, net)
        x = region.cx - size // 2
        if contacts == "corner":
            y = width - end - size if net == "s" else end
            cell.add("contact", Rect(x, y, x + size, y + size), net)
        elif contacts == "centre":
            y = width // 2 - size // 2
            cell.add("contact", Rect(x, y, x + size, y + size), net)
        elif contacts == "column":
            inner = Rect(x, end, x + size, width - end)
            for cut in primitives.cuts(tech, "contact", inner, net):
                cell.add(cut.layer, cut.rect, cut.net)
        else:
            pitch = size + tech.cut("contact").space_nm
            for i in range((width - 2 * end - size) // pitch + 1):
                y = end + i * pitch
                cell.add("contact", Rect(x, y, x + size, y + size), net)
    cell.freeze()
    return cell


class Dmf4Test(unittest.TestCase):
    """DMF.4's three layouts of a transistor's contacts, and DFM.10's
    corner contact, held to Ledare's estimate of gf180mcuD's contact
    coverage: the most that a centred column of contacts at CO.2a's space
    leaves, 0.305 um."""

    def _widest(self, contacts: str, width: int) -> dict[str, float]:
        found = contact_coverage.findings(
            _region(contacts, width),
            circuit_pb2.Package(),
            GF180.descriptor,
            ESTIMATED,
            every=True,
        )
        for finding in found:
            self.assertEqual(finding.limit, 0.305)
            self.assertTrue(finding.guideline)
        return {f.item: f.value for f in found}

    def test_the_estimate_is_ledare_s_of_the_sources_and_drains(self) -> None:
        self.assertEqual(ESTIMATED.WhichOneof("answer"), "limits")
        self.assertEqual(ESTIMATED.limits.diffusion_without_contact_nm, 305)
        self.assertFalse(ESTIMATED.limits.conductors)

    def test_a_column_meets_it_and_corner_and_centre_contacts_fall_short(
        self,
    ) -> None:
        """On a region 1 um along its gate, which holds two contacts:
        layout-a's corner contacts leave 0.71 um, layout-b's centred one
        0.39 um, both short, and layout-c's column of two, 0.25 um between
        them, CO.2a's space, meets it."""
        for contacts, widest in (("corner", 0.71), ("centre", 0.39), ("column", 0.25)):
            with self.subTest(contacts):
                self.assertEqual(
                    self._widest(contacts, 1000),
                    {"s: diff": widest, "d: diff": widest},
                )

    def test_a_column_meets_it_on_a_region_of_any_width(self) -> None:
        """A column at CO.2a's space, centred, leaves at most 0.305 um past
        its ends on a region of any width, the most on a region just under
        one that holds another contact, as 0.825 um, which holds one. A
        single contact, centred, sits at 0.305 um on a region of 0.83 um,
        which holds two, and falls short where a second fits with room to
        spare."""
        for width in range(360, 6000, 5):
            with self.subTest(width=width):
                widest = self._widest("column", width)
                self.assertLessEqual(max(widest.values()), 0.305)
        self.assertEqual(max(self._widest("column", 825).values()), 0.305)
        self.assertEqual(set(self._widest("centre", 830).values()), {0.305})
        self.assertGreater(min(self._widest("centre", 840).values()), 0.305)

    def test_it_assumes_the_column_centred(self) -> None:
        """The same column pinned to one end of a region whose leftover
        length is just short of another contact, 1.29 um, which holds two,
        leaves 0.53 um at the other end and falls short, with no room for a
        third; centred, it leaves 0.3 um at each."""
        self.assertEqual(set(self._widest("pinned", 1290).values()), {0.53})
        self.assertEqual(set(self._widest("column", 1290).values()), {0.3})

    def test_a_corner_contact_falls_short_beyond_0p595_um(self) -> None:
        """DFM.10's T1, a contact at a region's corner, falls short on a
        region over 0.595 um along its gate, CO.4's enclosure, the contact
        and the figure."""
        self.assertEqual(set(self._widest("corner", 595).values()), {0.305})
        self.assertEqual(set(self._widest("corner", 600).values()), {0.31})


class ReportTest(unittest.TestCase):
    def test_it_runs_by_the_pdk_s_figures_or_ledare_s_estimate(self) -> None:
        """The report of the sign-off checks' action has the check's findings
        and says that it ran: on sky130A, which answers licon.12 and li.2,
        the item of each that comes nearest; on gf180mcuD, which answers the
        hazard unchecked, against Ledare's estimate of DMF.4, which the
        report names, every net's diffusion, each named by the estimate, so
        that the test can hold each to a block's own figure. The rows'
        column of contacts in each source and drain meets it."""
        for name in PDKS:
            with self.subTest(name):
                pdk = pdk_lib.load(name)
                block, cell = _inverter(pdk)
                found = main.measure(cell.library(pdk.name), block.package, pdk)
                held = [f for f in found.findings if f.hazard == "contact_coverage"]
                self.assertIn("contact_coverage", found.checked)
                self.assertNotIn(
                    "contact_coverage", [u.hazard for u in found.unchecked]
                )
                named = [e for e in found.estimated if e.hazard == "contact_coverage"]
                if name == "sky130A":
                    self.assertEqual([f.unit for f in held], ["um", "squares"])
                    self.assertEqual([f.estimate for f in held], ["", ""])
                    self.assertEqual(named, [])
                    continue
                nets = {s.net for s in cell.shapes if s.layer == "diff" and s.net}
                self.assertEqual(
                    sorted(f.item for f in held), [f"{n}: diff" for n in sorted(nets)]
                )
                self.assertEqual(
                    {(f.estimate, f.limit) for f in held},
                    {("estimated_contact_coverage", 0.305)},
                )
                self.assertTrue(all(f.ratio <= 1 for f in held))
                (entry,) = named
                self.assertEqual(entry.estimate, "estimated_contact_coverage")
                self.assertEqual(entry.firmness, "Ledare's rough estimate")
                self.assertEqual(entry.basis, "the same PDK's figure")
                self.assertEqual(entry.held, len(nets))


if __name__ == "__main__":
    unittest.main()
