# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The crossings' cases on Stick (fixture_goldens.py, crossings.py), blocks
whose nets cross the axis on four tracks of their own, with free ends, three
of them at the tests' tap distance, on a PDK: each read and drawn from its
diagram, every one of its symmetry statements' points with its image, the
half turns pairing the crossings' steps and ends, which mirror_x draws
unlike each other, passing DRC, LVS and the parasitic-symmetry check on its
extraction, and drawn the same with every name's order reversed
(ledare/layout/routing/renaming.py), as the pictures'
crossings_check_test.py holds their pictures. Each case's checks and each
one's names reversed are a test of their own, so that the shards deal them
apart.

Usage: crossings_check_test.py <pdk> <magic rlocation> <netgen rlocation>
    --diagram=<rlocation> ... --descriptors=<rlocation>
    --stick-declarations=<rlocation> --stick-expand=<rlocation>
    --stick-check=<rlocation> --pdk-descriptors=<rlocation>
"""

from __future__ import annotations

import os
import sys
import tempfile
import unittest
from collections.abc import Callable
from pathlib import Path

from python.runfiles import runfiles

from ledare.circuit import extraction_pb2
from ledare.layout import (
    dummies,
    extraction_check,
    gds,
    reference_netlist,
)
from ledare.layout.stick.cases import fixture_goldens
from ledare.layout.tech import Tech
from ledare.signoff.symmetry import symmetry_program
from ledare.toolbox.drc import drc_check
from ledare.toolbox.lvs import lvs_check
from third_party.python import sharded_unittest

PDK = MAGIC = NETGEN = ""


def runfile(name: str) -> Path:
    files = runfiles.Create()
    assert files is not None
    value = files.Rlocation(name)
    assert value is not None
    return Path(value)


def case(name: str) -> fixture_goldens.Fixture:
    """The crossings' case ``name``."""
    (found,) = (f for f in fixture_goldens.fixtures("crossings") if f.name == name)
    return found


class CrossingsCheckTest(unittest.TestCase):
    def check_drawn(self, name: str) -> None:
        """The case ``name`` on the test's PDK passes DRC, LVS and the
        parasitic-symmetry check."""
        found = case(name)
        pdk = found.pdk(PDK)
        block = found.block(PDK)
        cell = found.drawn(PDK).cell
        root = Path(os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp())
        directory = root / name
        directory.mkdir(parents=True, exist_ok=True)
        drawing = directory / "layout.gds"
        gds.write(cell, Tech(pdk), drawing)
        drc = drc_check.drc_report(pdk, drawing, directory / "drc")
        self.assertEqual(drc.violations, 0, drc)
        drawn = dummies.by_module(cell)
        spice = directory / "schematic.spice"
        spice.write_text(reference_netlist.netlist(block.package, drawn, pdk))
        lvs = lvs_check.lvs_report(
            runfile(MAGIC),
            runfile(NETGEN),
            pdk,
            drawing,
            spice,
            directory / "lvs",
        )
        self.assertTrue(lvs.netlists_match and lvs.properties_match, lvs)
        extracted = extraction_pb2.Extraction.FromString(
            extraction_check.extract_parasitics(
                runfile(MAGIC),
                pdk,
                drawing,
                directory / "pex",
                block.package,
                cell.library(pdk.name),
            ).read_bytes()
        )
        self.assertEqual(extracted.naming_problem, "")
        report = symmetry_program.symmetry_report(
            pdk, extracted, block.package, spec_class=None
        )
        self.assertEqual(list(report.mismatches), [], report)
        self.assertGreater(report.compared, 0)

    def check_reversed(self, name: str) -> None:
        """The lowering draws the case's graph the same whatever its objects
        are called, the ends that the pulls hold included."""
        first, renamed = case(name).fingerprints(PDK)
        self.assertEqual(renamed, first)

    def test_every_point_has_its_image(self) -> None:
        for found in fixture_goldens.fixtures("crossings"):
            with self.subTest(case=found.name):
                self.assertEqual(found.unpaired(PDK), "")


def _case_test(check_: str, name: str) -> Callable[[CrossingsCheckTest], None]:
    def test(self: CrossingsCheckTest) -> None:
        getattr(self, check_)(name)

    return test


# Every case draws on both PDKs, as its picture's does.
for _case in fixture_goldens.fixtures("crossings"):
    setattr(
        CrossingsCheckTest,
        f"test_{_case.name}_passes_drc_lvs_and_the_symmetry_check",
        _case_test("check_drawn", _case.name),
    )
    setattr(
        CrossingsCheckTest,
        f"test_{_case.name}_reversed_names_draw_the_same",
        _case_test("check_reversed", _case.name),
    )


if __name__ == "__main__":
    rest = fixture_goldens.configured(sys.argv[1:])
    PDK, MAGIC, NETGEN = rest[:3]
    sharded_unittest.main(by_test=True, argv=[sys.argv[0], *rest[3:]])
