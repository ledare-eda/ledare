# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The frames' cases on Stick (fixture_goldens.py, frames.py), frames side
by side, at the gaps between them that the lowering derives, at stated
least gaps and at pinned ones, and the two pairs, each mirrored about its
own axis, on a PDK: each read and drawn from its diagram, passing DRC and
LVS, and drawn the same with every name's order reversed
(ledare/layout/routing/renaming.py), as the pictures' frames_check_test.py
holds their pictures; and besides, which that test doesn't hold, every
symmetry statement's point with its image, but `mirrored`'s, whose tracks
that cross from one frame to the other and whose rails' landings in the gap
have no image, as its picture's have none. Each case's DRC and LVS and each
one's names reversed are a test of their own, so that the shards deal them
apart.

Usage: frames_check_test.py <pdk> <magic rlocation> <netgen rlocation>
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

from ledare.layout import dummies, gds
from ledare.layout.stick.cases import fixture_goldens
from ledare.layout.tech import Tech
from ledare.pdk import testing as pdk_testing
from ledare.signoff.drc import drc_check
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
    """The frames' case ``name``."""
    (found,) = (f for f in fixture_goldens.fixtures("frames") if f.name == name)
    return found


class FramesCheckTest(unittest.TestCase):
    """The frames' cases, each case's DRC and LVS and each one's names
    reversed a test of its own (`_case_test`), so that the shards deal them
    apart."""

    def check_drawn(self, name: str) -> None:
        """The case ``name`` drawn on the test's PDK passes DRC and LVS."""
        found = case(name)
        root = Path(os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp())
        pdk = found.pdk(PDK)
        block = found.block(PDK)
        cell = found.drawn(PDK).cell
        directory = root / _method(name)
        directory.mkdir(parents=True, exist_ok=True)
        drawing = directory / "layout.gds"
        gds.write(cell, Tech(pdk), drawing)
        drc = drc_check.drc_report(pdk, drawing, directory / "drc")
        self.assertEqual(drc.violations, 0, drc)
        spice = directory / "schematic.spice"
        spice.write_text(
            dummies.netlist(block.package, dummies.by_module(cell), pdk.descriptor)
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

    def check_reversed(self, name: str) -> None:
        """The lowering draws the case's graph the same whatever its objects
        are called (ledare/layout/routing/renaming.py)."""
        first, renamed = case(name).fingerprints(PDK)
        self.assertEqual(renamed, first)

    def test_every_point_has_its_image(self) -> None:
        for found in fixture_goldens.fixtures("frames"):
            if found.name.startswith("mirrored"):
                continue
            with self.subTest(case=found.name):
                self.assertEqual(found.unpaired(PDK), "")


def _case_test(check: str, name: str) -> Callable[[FramesCheckTest], None]:
    def test(self: FramesCheckTest) -> None:
        getattr(self, check)(name)

    return test


def _method(name: str) -> str:
    """A case's name as a method's: `top gaps=auto`, `top_gaps_auto`."""
    return "".join(c if c.isalnum() else "_" for c in name)


# Every case draws on both PDKs, as its picture's does.
for _case in fixture_goldens.fixtures("frames"):
    setattr(
        FramesCheckTest,
        f"test_{_method(_case.name)}_passes_drc_and_lvs",
        _case_test("check_drawn", _case.name),
    )
    setattr(
        FramesCheckTest,
        f"test_{_method(_case.name)}_reversed_names_draw_the_same",
        _case_test("check_reversed", _case.name),
    )


if __name__ == "__main__":
    rest = fixture_goldens.configured(sys.argv[1:])
    PDK, MAGIC, NETGEN = rest[:3]
    sharded_unittest.main(by_test=True, argv=[sys.argv[0], *rest[3:]])
