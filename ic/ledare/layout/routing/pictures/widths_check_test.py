"""Wires of a stated width, with arrays of cuts where they meet, a rail of
a stated width and wide metal's spacing (width_cases.py) pass DRC and LVS
on a PDK.

Usage: widths_check_test.py <pdk> <magic rlocation> <netgen rlocation>
       <strmrun rlocation>
"""

from __future__ import annotations

import os
import sys
import tempfile
import textwrap
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ic.ledare.layout import drc_check, dummies, gds, lvs_check
from ic.ledare.layout.layout import Layout
from ic.ledare.layout.routing.pictures import draw, expand
from ic.ledare.layout.routing.pictures.picture import parse
from ic.ledare.layout.routing.pictures.width_cases import CASES, ROUTING, switch
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdks

PDK = MAGIC = NETGEN = KLAYOUT = ""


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
        pdk = pdks.load(PDK)
        tech = Tech(pdk)
        root = Path(os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp())
        for name, case in CASES.items():
            with self.subTest(case=name):
                block = switch(pdk)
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
                drc = drc_check.drc_report(
                    pdk, drawing, directory / "drc", runfile(MAGIC), runfile(KLAYOUT)
                )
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
    PDK, MAGIC, NETGEN, KLAYOUT = sys.argv[1:5]
    del sys.argv[1:5]
    unittest.main()
