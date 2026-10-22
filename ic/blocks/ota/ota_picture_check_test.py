"""DRC and LVS for the OTA's layout, including sizes its authored routing
rejected before the picture replaced it.

The picture's tail spines sit in the middle of their bundles, so an even
number of tail contacts (a ratio-four tail, doubled bias fingers or
multiplier) moves the spine into the gap between the middle two instead of
failing a selector.
"""

from __future__ import annotations

import os
import sys
import tempfile
import unittest
from collections.abc import Callable
from pathlib import Path

from python.runfiles import runfiles

from ic.blocks.ota.ota import ota
from ic.blocks.ota.ota_layout import ota_layout
from ic.blocks.ota.ota_pb2 import OtaParams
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


def _ratio_four(p: OtaParams) -> None:
    p.tail_ratio = 4


def _bias_fingers(p: OtaParams) -> None:
    p.bias.fingers *= 2


def _bias_multiplier(p: OtaParams) -> None:
    p.bias.multiplier *= 2


CASES: tuple[tuple[str, Callable[[OtaParams], None]], ...] = (
    ("nominal", lambda p: None),
    ("tail_ratio_4", _ratio_four),
    ("bias_fingers_doubled", _bias_fingers),
    ("bias_multiplier_doubled", _bias_multiplier),
)


class OtaPictureCheckTest(unittest.TestCase):
    def test_drawn_otas_pass_drc_and_lvs(self) -> None:
        pdk = pdks.load(PDK)
        text = runfile(f"_main/ic/blocks/ota/params/{PDK}.textproto").read_text()
        root = Path(os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp())
        for name, change in CASES:
            with self.subTest(variant=name):
                p = parameters.parse(text, OtaParams)
                change(p)
                cell = ota_layout(p, pdk)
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
