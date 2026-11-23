"""DRC and LVS of two-cut vias either side of an axis over a via between
them (notch_case.py), whose notches the lowering fills."""

from __future__ import annotations

import os
import sys
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.layout import gds
from ledare.layout.routing.lowering import notch_case
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdks
from ledare.signoff.drc import drc_check
from ledare.signoff.lvs import lvs_check
from ledare.sim import spice_writer

PDK = MAGIC = NETGEN = ""


def runfile(name: str) -> Path:
    files = runfiles.Create()
    assert files is not None
    value = files.Rlocation(name)
    assert value is not None
    return Path(value)


class NotchCheckTest(unittest.TestCase):
    def test_the_filled_notches_pass_drc_and_lvs(self) -> None:
        pdk = pdks.load(PDK)
        directory = Path(
            os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp()
        )
        case = notch_case.build(pdk)
        drawing = directory / "layout.gds"
        spice = directory / "schematic.spice"
        gds.write(case.cell, Tech(pdk), drawing)
        spice.write_text(spice_writer.subcircuits(case.block.package, pdk.descriptor))
        drc = drc_check.drc_report(pdk, drawing, directory / "drc")
        self.assertEqual(drc.violations, 0, drc)
        lvs = lvs_check.lvs_report(
            runfile(MAGIC), runfile(NETGEN), pdk, drawing, spice, directory / "lvs"
        )
        self.assertTrue(lvs.netlists_match and lvs.properties_match, lvs)


if __name__ == "__main__":
    PDK, MAGIC, NETGEN = sys.argv[1:4]
    del sys.argv[1:4]
    unittest.main()
