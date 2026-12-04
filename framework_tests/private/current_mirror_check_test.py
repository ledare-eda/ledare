# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""DRC and LVS of the current mirror's m3 variant (current_mirror_case.py),
its diagram with the output collected on m3, which the block doesn't draw;
and the block's own layout verified and extracted with its dummies stated
apart from its cells.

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

from framework_tests.private import current_mirror_case as cases
from ledare.layout import dummies, gds, verified
from ledare.layout.tech import Tech
from ledare.pdk import testing as pdk_testing
from ledare.signoff.drc import drc_check
from ledare.toolbox.lvs import lvs_check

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
        pdk = pdk_testing.load(PDK)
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
            config=pdk_testing.lvs_config_path(pdk.name),
        )
        self.assertTrue(lvs.netlists_match and lvs.properties_match, lvs)

    def test_stated_dummies_are_the_extractions_without_the_cells(self) -> None:
        """`extract_verified` with the dummies that the cells report stated
        and the cells left out: LVS compares them, and the extraction's
        names check takes them as the layout's dummies, as the Python
        extraction took the dummies that it was given (commit edb42b9aa)."""
        pdk = pdk_testing.load(PDK)
        root = Path(os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp())
        # The unity-ratio mirror with a dummy at each end of its row, as the
        # block's ratio1 variant draws it on sky130A.
        p = cases.params(PDK)
        p.ratio, p.dummies = 1, 1
        case = cases.build(_FILES[0], pdk, p)
        stated = dummies.by_module(case.cell)
        self.assertTrue(stated, "the mirror's cells report its dummy fingers")
        directory = root / "stated_dummies"
        directory.mkdir(parents=True, exist_ok=True)
        drawing = directory / "layout.gds"
        gds.write(case.cell, Tech(pdk), drawing)
        post_layout = verified.extract_verified(
            runfile(MAGIC),
            runfile(NETGEN),
            pdk,
            drawing,
            case.block,
            directory,
            stated,
            lvs_config=pdk_testing.lvs_config_path(pdk.name),
        )
        # Without them the names check would refuse the dummy fingers as
        # devices of no schematic's.
        self.assertTrue(post_layout.lvs.netlists_match)
        self.assertEqual(post_layout.block.name, case.block.name + "_extracted")


if __name__ == "__main__":
    PDK, MAGIC, NETGEN = sys.argv[1:4]
    files, rest = cases.Files.parse(sys.argv[4:])
    _FILES.append(files)
    unittest.main(argv=[sys.argv[0], *rest])
