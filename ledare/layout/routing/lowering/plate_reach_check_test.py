"""DRC of the landings on MIM capacitors' bottom plates that the lowering
accepts (plate_reach_case.py): on gf180mcuD a leg that reaches where the
decks' plate ends, its pads steered 1.2 um past it, and a long leg; on
sky130A a via on the plate itself, its cuts the top plate's space from it.
At origin/main gf180mcuD's landing on the plate drew 25 violations of
MIMTM.1, .2 and .5, which the lowering now refuses (plate_reach_test)."""

from __future__ import annotations

import os
import sys
import tempfile
import unittest
from pathlib import Path

from ledare.layout import gds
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


if __name__ == "__main__":
    PDK = sys.argv[1]
    del sys.argv[1]
    unittest.main()
