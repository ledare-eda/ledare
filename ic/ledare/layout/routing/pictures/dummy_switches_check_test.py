"""A switch and its dummy switch beside it, sharing its node's diffusion,
at one width and stepped between two (dummy_switch_cases.py), drawn from
pictures, pass `Layout.finish`'s checks of dummy switches and of the
rows' marks, DRC and LVS on a PDK.

Usage: dummy_switches_check_test.py <pdk> <magic rlocation> <netgen rlocation>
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
from ic.ledare.layout.routing.pictures import draw, dummy_switch_cases, expand
from ic.ledare.layout.routing.pictures.picture import parse
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdks

PDK = MAGIC = NETGEN = ""


def runfile(name: str) -> Path:
    files = runfiles.Create()
    assert files is not None
    value = files.Rlocation(name)
    assert value is not None
    return Path(value)


class DummySwitchesCheckTest(unittest.TestCase):
    def test_the_pictures_are_kept_formatted(self) -> None:
        for name, case in dummy_switch_cases.CASES.items():
            with self.subTest(case=name):
                source = textwrap.dedent(case.picture).strip("\n") + "\n"
                self.assertEqual(parse(case.picture).formatted(), source)

    def test_dummy_switches_pass_drc_and_lvs(self) -> None:
        pdk = pdks.load(PDK)
        tech = Tech(pdk)
        root = Path(os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp())
        for name, case in dummy_switch_cases.CASES.items():
            with self.subTest(case=name):
                block = case.block(pdk)
                layout = Layout(block, pdk)
                native = case.place(layout)
                draw(layout, expand(case.routing(), native, name=name), native)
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
