"""DRC and LVS for the drawn bank on its PDK's nominal parameters."""

from __future__ import annotations

import os
import sys
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ic.blocks.mirror_bank.mirror_bank import mirror_bank
from ic.blocks.mirror_bank.mirror_bank_pb2 import MirrorBankParams
from ic.blocks.mirror_bank.mirror_bank_picture import mirror_bank_picture_layout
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


class BankPictureCheckTest(unittest.TestCase):
    def test_drawn_bank_passes_drc_and_lvs(self) -> None:
        pdk = pdks.load(PDK)
        text = runfile(
            f"_main/ic/blocks/mirror_bank/params/{PDK}.textproto"
        ).read_text()
        root = Path(os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp())
        for name in ("nominal",):
            with self.subTest(variant=name):
                p = parameters.parse(text, MirrorBankParams)
                cell = mirror_bank_picture_layout(p, pdk)
                block = mirror_bank(p, pdk)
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
