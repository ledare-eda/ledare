"""DRC of the landings on MIM capacitors' bottom plates that the lowering
accepts (plate_reach_case.py): on gf180mcuD a leg that reaches where the
decks' plate ends, its pads steered 1.2 um past it, and a long leg; on
sky130A a via on the plate itself, its cuts the top plate's space from it.
At origin/main gf180mcuD's landing on the plate drew 25 violations of
MIMTM.1, .2 and .5, which the lowering now refuses (cases/plate_reach_tests.rs)."""

from __future__ import annotations

import os
import sys
import tempfile
import unittest
from pathlib import Path

from ledare.layout import cell_pb2, gds, relaxed_rules
from ledare.layout.geometry import Rect
from ledare.layout.layout import two_cuts
from ledare.layout.routing.lowering.plate_reach_case import build
from ledare.pdk import pdk as pdks
from ledare.signoff.drc import drc_check

PDK = ""

# Each PDK's accepted cases, (leg, held).
CASES = {
    "gf180mcuD": [(460, True), (3000, False)],
    "sky130A": [(0, True)],
}


class PlateReachCheckTest(unittest.TestCase):
    def test_the_accepted_landings_pass_drc(self) -> None:
        pdk = pdks.load(PDK)
        directory = Path(
            os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp()
        )
        for leg, held in CASES[PDK]:
            with self.subTest(leg=leg, held=held):
                case = build(pdk, leg, held)
                drawing = directory / f"leg{leg}_held{int(held)}.gds"
                gds.write(case.layout.cell, case.tech, drawing)
                drc = drc_check.drc_report(
                    pdk, drawing, directory / f"drc_leg{leg}_held{int(held)}"
                )
                self.assertEqual(drc.violations, 0, drc)

    def test_two_cuts_across_below_a_leg_finish_clean(self) -> None:
        """gf180mcuD's 0.46 um leg, held by an object that ends at its foot,
        as a capacitor row's bound does, each via two cuts along x: the
        lowering keeps the vias' pads 1.275 um and the rooms of their end
        pads 1.2 um below where the leg leaves the decks' plate, but G13's
        reading of each cut again with the other's pad asks pads 1.14 um
        from it, which the deck refuses (MIMTM.1 x4 at 4e2e37ed9's parent,
        as the review of !1136 found). G13 draws none of them on m4, each
        outcome saying the plate's space, and the finished cell passes."""
        if PDK != "gf180mcuD":
            self.skipTest("a capacitor that states a reach")
        pdk = pdks.load(PDK)
        directory = Path(
            os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp()
        )
        case = build(
            pdk, 460, held=True, stated=[two_cuts(("v0", "v1"), along="x")], tight=True
        )
        layout, tech = case.layout, case.tech
        # The cell's ports, each pinned on metal of the cell's own: top's on
        # the strap that joins the units' terminals over their top plates,
        # bottom's on the first unit's leg. The units are the cell of a block
        # that it places, whose own pins stand on the units' metal.
        tops = sorted(case.terminals, key=lambda s: s.rect.x0)
        left, right = tops[0], tops[-1]
        width = tech.width(left.layer)
        strap = Rect(left.rect.x0, left.rect.cy, right.rect.x1, left.rect.cy + width)
        layout.cell.add(left.layer, strap, left.net, cell_pb2.Shape.BLOCK)
        layout.cell.pin(left.net, left.layer, strap)
        layout.cell.pin("bottom", case.bottom, case.legs[0])
        cell = layout.finish()
        withheld = [
            o for o in cell.end_pad_outcomes if o.metal == case.bottom and not o.drawn
        ]
        self.assertEqual(len(withheld), 4, cell.end_pad_outcomes)
        for outcome in withheld:
            self.assertEqual(outcome.blocker, relaxed_rules.PLATE_SPACE, outcome)
        drawing = directory / "two_cuts_across.gds"
        gds.write(cell, tech, drawing)
        drc = drc_check.drc_report(pdk, drawing, directory / "drc_two_cuts_across")
        self.assertEqual(drc.violations, 0, drc)


if __name__ == "__main__":
    PDK = sys.argv[1]
    del sys.argv[1]
    unittest.main()
