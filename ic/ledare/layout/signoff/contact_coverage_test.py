"""Tests the contact coverage's check of finished cells
(contact_coverage.py) and the sign-off report that the action writes with
it (main.py): each stretch of a shape that no cut reaches, on shapes made up
for it, and the inverter of Ledare's layout tests drawn on both PDKs, held
to sky130A's licon.12 and li.2 and to figures made up for it."""

from __future__ import annotations

import unittest

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import inverter_case
from ic.ledare.layout.cell import Cell
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import Layout
from ic.ledare.layout.signoff import contact_coverage, main
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.pdk import signoff as signoff_lib
from ic.ledare.pdk import signoff_pb2
from ic.ledare.schematic.schematic import Block, Netlist, ground, inp, out, supply

PDKS = ("gf180mcuD", "sky130A")
SKY130 = pdk_lib.load("sky130A")
RULES = signoff_lib.load(SKY130).contact_coverage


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


class ReportTest(unittest.TestCase):
    def test_it_runs_where_the_pdk_answers_by_its_figures(self) -> None:
        """The report of the sign-off checks' action has the check's findings
        and says that it ran on sky130A, which answers licon.12 and li.2;
        gf180mcuD answers the hazard unchecked."""
        for name in PDKS:
            with self.subTest(name):
                pdk = pdk_lib.load(name)
                block, cell = _inverter(pdk)
                found = main.measure(cell.library(pdk.name), block.package, pdk)
                hazards = [f.hazard for f in found.findings]
                ran = name == "sky130A"
                self.assertEqual(hazards.count("contact_coverage"), 2 if ran else 0)
                self.assertEqual("contact_coverage" in found.checked, ran)
                self.assertEqual(
                    "contact_coverage" in [u.hazard for u in found.unchecked],
                    not ran,
                )


if __name__ == "__main__":
    unittest.main()
