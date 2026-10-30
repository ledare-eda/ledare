"""Physical checks for bend, explicit via transition, branch and dogleg graphs."""

from __future__ import annotations

import os
import sys
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ic.ledare.layout import drc_check, gds, lvs_check
from ic.ledare.layout.routing import segment_cases as cases
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdks
from ic.ledare.sim import netlister

PDK = MAGIC = NETGEN = KLAYOUT = ""
KINDS: tuple[cases.Kind, ...] = ("bend", "transition", "branch", "dogleg")


def runfile(name: str) -> Path:
    files = runfiles.Create()
    assert files is not None
    value = files.Rlocation(name)
    assert value is not None
    return Path(value)


class SegmentCheckTest(unittest.TestCase):
    def test_segment_graphs(self) -> None:
        pdk = pdks.load(PDK)
        root = Path(os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp())
        for kind in KINDS:
            with self.subTest(kind=kind):
                case = cases.build(pdk, kind)
                directory = root / kind
                directory.mkdir(parents=True, exist_ok=True)
                drawing = directory / "layout.gds"
                spice = directory / "schematic.spice"
                gds.write(case.cell, Tech(pdk), drawing)
                spice.write_text(
                    netlister.subcircuits(case.block.package, pdk.descriptor)
                )
                drc = drc_check.drc_report(
                    pdk, drawing, directory / "drc", runfile(MAGIC), runfile(KLAYOUT)
                )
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
    PDK, MAGIC, NETGEN, KLAYOUT = sys.argv[1:5]
    del sys.argv[1:5]
    unittest.main()
