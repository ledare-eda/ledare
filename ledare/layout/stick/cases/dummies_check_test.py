# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The dummies' cases on Stick (fixture_goldens.py, dummies.py) on a PDK:
each read and drawn from its diagram, its rows' dummies the cell's, two at
each end and one beside end fingers of one finger of the least length,
passing DRC and LVS, the dummies that the cell reports among the devices
that LVS compares; and each drawn the same with every name's order
reversed (ledare/layout/routing/renaming.py), which the pictures' check
test doesn't hold.

Usage: dummies_check_test.py <pdk> <magic rlocation> <netgen rlocation>
    --diagram=<rlocation> ... --descriptors=<rlocation>
    --stick-declarations=<rlocation> --stick-expand=<rlocation>
    --stick-check=<rlocation> --pdk-descriptors=<rlocation>
"""

from __future__ import annotations

import os
import sys
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.layout import dummies, gds
from ledare.layout.stick.cases import fixture_goldens
from ledare.layout.tech import Tech
from ledare.pdk import testing as pdk_testing
from ledare.signoff.drc import drc_check
from ledare.toolbox.lvs import lvs_check

PDK = MAGIC = NETGEN = ""


def runfile(name: str) -> Path:
    files = runfiles.Create()
    assert files is not None
    value = files.Rlocation(name)
    assert value is not None
    return Path(value)


class DummiesCheckTest(unittest.TestCase):
    def test_dummies_pass_drc_and_lvs(self) -> None:
        root = Path(os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp())
        for case in fixture_goldens.fixtures("dummies"):
            if PDK not in case.pdks:
                continue
            with self.subTest(case=case.name):
                pdk = case.pdk(PDK)
                block = case.block(PDK)
                cell = case.drawn(PDK).cell
                # Both ends of each row of transistors.
                self.assertEqual(
                    sum(d.mosfet.fingers for d in cell.dummies),
                    2 * case.parameters.dummies,
                )
                directory = root / case.name
                directory.mkdir(parents=True, exist_ok=True)
                drawing = directory / "layout.gds"
                gds.write(cell, Tech(pdk), drawing)
                drc = drc_check.drc_report(pdk, drawing, directory / "drc")
                self.assertEqual(drc.violations, 0, drc)
                spice = directory / "schematic.spice"
                spice.write_text(
                    dummies.netlist(
                        block.package, dummies.by_module(cell), pdk.descriptor
                    )
                )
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

    def test_reversed_names_draw_the_same(self) -> None:
        # The lowering draws each case's graph the same whatever its objects
        # are called (ledare/layout/routing/renaming.py).
        for case in fixture_goldens.fixtures("dummies"):
            if PDK not in case.pdks:
                continue
            with self.subTest(case=case.name):
                first, renamed = case.fingerprints(PDK)
                self.assertEqual(renamed, first)


if __name__ == "__main__":
    rest = fixture_goldens.configured(sys.argv[1:])
    PDK, MAGIC, NETGEN = rest[:3]
    unittest.main(argv=[sys.argv[0], *rest[3:]])
