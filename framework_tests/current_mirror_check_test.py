"""DRC and LVS of the current mirror's m3 variant (current_mirror_case.py),
its diagram with the output collected on m3, which the block doesn't draw.

    current_mirror_check_test <pdk> <magic> <netgen> --diagram=<rlocation>
        --descriptors=<rlocation> --stick-declarations=<rlocation>
        --stick-expand=<rlocation> --pdk-descriptors=<rlocation>
"""

from __future__ import annotations

import os
import sys
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from framework_tests import current_mirror_case as cases
from ledare.layout import dummies, gds
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdks
from ledare.signoff.drc import drc_check
from ledare.signoff.lvs import lvs_check

PDK = MAGIC = NETGEN = ""
_FILES: list[cases.Files] = []


def runfile(name: str) -> Path:
    files = runfiles.Create()
    assert files is not None
    value = files.Rlocation(name)
    assert value is not None
    return Path(value)


class MirrorCheckTest(unittest.TestCase):
    def test_the_m3_variant(self) -> None:
        pdk = pdks.load(PDK)
        root = Path(os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp())
        case = cases.build(_FILES[0], pdk, cases.params(PDK), layer="m3")
        directory = root / "m3"
        directory.mkdir(parents=True, exist_ok=True)
        drawing = directory / "layout.gds"
        spice = directory / "schematic.spice"
        gds.write(case.cell, Tech(pdk), drawing)
        spice.write_text(
            dummies.netlist(
                case.block.package, dummies.by_module(case.cell), pdk.descriptor
            )
        )
        drc = drc_check.drc_report(pdk, drawing, directory / "drc")
        self.assertEqual(drc.violations, 0, drc)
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
    files, rest = cases.Files.parse(sys.argv[4:])
    _FILES.append(files)
    unittest.main(argv=[sys.argv[0], *rest])
