# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The landings' cases on Stick (fixture_goldens.py, landings.py), columns
that land on a tap row's rail or on a collector's track, on a PDK: each read and drawn from its diagram,
passing DRC and LVS; each of its symmetry statements' points with its
image, where `stick_check` lists those without, as the pictures' check
holds a picture's `Expansion.asymmetric` empty; and each drawn the same
with every name's order reversed (ledare/layout/routing/renaming.py), as
the pictures' landings_check_test.py holds their pictures.

Usage: landings_check_test.py <pdk> <magic rlocation> <netgen rlocation>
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


class LandingsCheckTest(unittest.TestCase):
    def test_landings_pass_drc_and_lvs(self) -> None:
        root = Path(os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp())
        for case in fixture_goldens.fixtures("landings"):
            if PDK not in case.pdks:
                continue
            with self.subTest(case=case.name):
                pdk = case.pdk(PDK)
                block = case.block(PDK)
                cell = case.drawn(PDK).cell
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

    def test_every_point_has_its_image(self) -> None:
        for case in fixture_goldens.fixtures("landings"):
            if PDK not in case.pdks:
                continue
            with self.subTest(case=case.name):
                self.assertEqual(case.unpaired(PDK), "")

    def test_reversed_names_draw_the_same(self) -> None:
        # The lowering draws each case's graph the same whatever its objects
        # are called (ledare/layout/routing/renaming.py).
        for case in fixture_goldens.fixtures("landings"):
            if PDK not in case.pdks:
                continue
            with self.subTest(case=case.name):
                first, renamed = case.fingerprints(PDK)
                self.assertEqual(renamed, first)


if __name__ == "__main__":
    rest = fixture_goldens.configured(sys.argv[1:])
    PDK, MAGIC, NETGEN = rest[:3]
    unittest.main(argv=[sys.argv[0], *rest[3:]])
