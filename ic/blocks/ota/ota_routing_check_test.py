"""DRC and LVS for each opt-in OTA output construction on native rows."""

from __future__ import annotations

import os
import sys
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ic.blocks.ota.ota import ota
from ic.blocks.ota.ota_pb2 import OtaParams
from ic.blocks.ota.ota_routing_layout import (
    ota_branch_layout,
    ota_m4_layout,
    ota_trunk_layout,
)
from ic.ledare import parameters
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


class OtaRoutingCheckTest(unittest.TestCase):
    def test_authored_otas(self) -> None:
        pdk = pdks.load(PDK)
        root = Path(os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp())
        p = parameters.parse(
            runfile(f"_main/ic/blocks/ota/params/{PDK}.textproto").read_text(),
            OtaParams,
        )
        for name, generator in (
            ("trunk", ota_trunk_layout),
            ("branch", ota_branch_layout),
            ("m4", ota_m4_layout),
        ):
            with self.subTest(variant=name):
                cell = generator(p, pdk)
                block = ota(p, pdk)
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
