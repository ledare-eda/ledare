"""DRC and LVS for both drawn double tails on their PDK's parameters."""

from __future__ import annotations

import os
import sys
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ic.blocks.double_tail.double_tail import double_tail
from ic.blocks.double_tail.double_tail_pb2 import DoubleTailParams
from ic.blocks.double_tail.double_tail_picture import (
    double_tail_picture_direct_layout,
    double_tail_picture_layout,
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


class DoubleTailPictureCheckTest(unittest.TestCase):
    def test_drawn_double_tails_pass_drc_and_lvs(self) -> None:
        pdk = pdks.load(PDK)
        text = runfile(
            f"_main/ic/blocks/double_tail/params/{PDK}.textproto"
        ).read_text()
        root = Path(os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp())
        for name, generate in (
            ("balanced", double_tail_picture_layout),
            ("direct", double_tail_picture_direct_layout),
        ):
            with self.subTest(variant=name):
                p = parameters.parse(text, DoubleTailParams)
                cell = generate(p, pdk)
                block = double_tail(p, pdk)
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
