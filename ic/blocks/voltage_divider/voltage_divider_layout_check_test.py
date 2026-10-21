"""DRC and LVS for the adopted divider over physical parameter variants."""

from __future__ import annotations

import os
import sys
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ic.blocks.voltage_divider.layout_cases import CASES, params
from ic.blocks.voltage_divider.voltage_divider import voltage_divider
from ic.blocks.voltage_divider.voltage_divider_layout import voltage_divider_layout
from ic.ledare.layout import check, dummies, gds
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdks

PDK = MAGIC = NETGEN = KLAYOUT = ""


def runfile(name: str) -> Path:
    files = runfiles.Create()
    assert files is not None
    value = files.Rlocation(name)
    assert value is not None
    return Path(value)


class DividerCheckTest(unittest.TestCase):
    def test_authored_dividers(self) -> None:
        pdk = pdks.load(PDK)
        root = Path(os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp())
        for name, top, bottom, length in CASES:
            with self.subTest(variant=name):
                p = params(top, bottom, length)
                cell = voltage_divider_layout(p, pdk)
                block = voltage_divider(p, pdk)
                directory = root / name
                directory.mkdir(parents=True, exist_ok=True)
                drawing = directory / "layout.gds"
                spice = directory / "schematic.spice"
                gds.write(cell, Tech(pdk), drawing)
                spice.write_text(
                    dummies.netlist(
                        block.package, dummies.by_module(cell), pdk.descriptor
                    )
                )
                drc = check.drc_report(
                    pdk, drawing, directory / "drc", runfile(MAGIC), runfile(KLAYOUT)
                )
                self.assertEqual(drc.violations, 0, drc)
                lvs = check.lvs_report(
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
