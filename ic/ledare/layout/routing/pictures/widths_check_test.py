"""Wires of a stated width, with arrays of cuts where they meet, a rail of
a stated width and wide metal's spacing (width_cases.py) pass DRC and LVS
on a PDK.

Usage: widths_check_test.py <pdk> <magic rlocation> <netgen rlocation>
"""

from __future__ import annotations

import os
import sys
import tempfile
import textwrap
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ic.ledare.layout import dummies, gds
from ic.ledare.layout.layout import Layout
from ic.ledare.layout.routing.pictures import draw, expand
from ic.ledare.layout.routing.pictures.picture import parse
from ic.ledare.layout.routing.pictures.width_cases import CASES, ROUTING, switch
from ic.ledare.layout.taps.tap_distance_testing import fixture_pdk
from ic.ledare.layout.tech import Tech
from ic.ledare.signoff.drc import drc_check
from ic.ledare.signoff.lvs import lvs_check

PDK = MAGIC = NETGEN = ""


def runfile(name: str) -> Path:
    files = runfiles.Create()
    assert files is not None
    value = files.Rlocation(name)
    assert value is not None
    return Path(value)


class WidthsCheckTest(unittest.TestCase):
    def test_the_picture_is_kept_formatted(self) -> None:
        source = textwrap.dedent(ROUTING).strip("\n") + "\n"
        self.assertEqual(parse(ROUTING).formatted(), source)

    def test_widths_pass_drc_and_lvs(self) -> None:
        # The switch's rows are beyond sky130A's 6 um in every case, so they
        # draw it at Magic's 15 um, which its DRC checks (decisions/rows.md,
        # "A fixture of Ledare's whose subject isn't the tap distance ...").
        pdk = fixture_pdk(PDK)
        tech = Tech(pdk)
        root = Path(os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp())
        # Every case, square_small's switch of 6 fingers among them.
        self.assertIn("square_small", CASES)
        for name, case in CASES.items():
            with self.subTest(case=name):
                block = switch(pdk, case.fingers)
                layout = Layout(block, pdk)
                native = case.place(layout)
                expansion = expand(
                    case.routing(),
                    native,
                    name=name,
                    techniques=case.techniques(tech),
                )
                draw(layout, expansion, native)
                cell = layout.finish()
                directory = root / name
                directory.mkdir(parents=True, exist_ok=True)
                drawing = directory / "layout.gds"
                gds.write(cell, tech, drawing)
                drc = drc_check.drc_report(pdk, drawing, directory / "drc")
                self.assertEqual(drc.violations, 0, drc)
                spice = directory / "schematic.spice"
                spice.write_text(
                    dummies.netlist(
                        block.package, dummies.by_module(cell), pdk.descriptor
                    )
                )
                lvs = lvs_check.lvs_report(
                    runfile(MAGIC),
                    runfile(NETGEN),
                    pdk,
                    drawing,
                    spice,
                    directory / "lvs",
                )
                self.assertTrue(lvs.netlists_match and lvs.properties_match, lvs)


if __name__ == "__main__":
    PDK, MAGIC, NETGEN = sys.argv[1:4]
    del sys.argv[1:4]
    unittest.main()
