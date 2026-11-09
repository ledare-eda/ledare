"""DRC and LVS of the current mirror's m3 variant (current_mirror_case.py),
which the block's own tests don't draw."""

from __future__ import annotations

import os
import sys
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ic.framework_tests import current_mirror_case as cases
from ic.ledare.layout import dummies, gds
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdks
from ic.ledare.signoff.drc import drc_check
from ic.ledare.signoff.lvs import lvs_check

PDK = MAGIC = NETGEN = ""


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
        case = cases.build(pdk, cases.params(PDK), layer="m3")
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
    del sys.argv[1:5]
    unittest.main()
