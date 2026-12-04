# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The rings' cases on Stick (fixture_goldens.py, rings.py), guard rings
around a row, NMOS and PMOS, butted or not, whose pins' columns cross the
ring's top tap, or whose drain's feed leaves it at its side across its
right column, and a marked row's ring in a second ring of the other
region's taps, on the PDKs that they draw on: each read and
drawn from its diagram, `finish` holding each ring closed, each ring around
what it rings, the outermost at the cell's left edge with nothing of
another net beyond it, a stated junction's run of diffusion marked where
the PDK marks one and nothing else, the side's feed across the ring's
right column above m1, and passing DRC and LVS, as the pictures'
rings_check_test.py holds their pictures; and besides, which that test
doesn't hold, each of its symmetry statements' points with its image and
each drawn the same with every name's order reversed
(ledare/layout/routing/renaming.py). Each case's checks and each one's
names reversed are a test of their own, so that the shards deal them
apart.

Usage: rings_check_test.py <pdk> <magic rlocation> <netgen rlocation>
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

# The second ring's net of the cases in one, the other region's.
OUTER = {"nmos_double": "vdd", "pmos_double": "vss"}


def runfile(name: str) -> Path:
    files = runfiles.Create()
    assert files is not None
    value = files.Rlocation(name)
    assert value is not None
    return Path(value)


def case(name: str) -> fixture_goldens.Fixture:
    """The rings' case ``name``."""
    (found,) = (f for f in fixture_goldens.fixtures("rings") if f.name == name)
    return found


class RingsCheckTest(unittest.TestCase):
    def on_pdk(self, name: str) -> fixture_goldens.Fixture:
        """The case ``name``, skipped where it draws on no such PDK."""
        found = case(name)
        if PDK not in found.pdks:
            self.skipTest(f"{name} draws on {', '.join(found.pdks)} alone")
        return found

    def check_rings(self, name: str) -> None:
        found = self.on_pdk(name)
        pdk = found.pdk(PDK)
        tech = Tech(pdk)
        block = found.block(PDK)
        layout = found.drawn(PDK)
        cell = layout.cell
        # The rings as the steps placed them (the placement's `Ring`s, their
        # shapes the placed rows'), which no gap that the lowering widens
        # moves across.
        placed = layout.placed
        assert placed is not None
        rings = {r.name: r for r in placed.rings}
        guard = next(r for r in placed.rings if tuple(r.rows) == ("m1",))
        last = guard
        outer = OUTER.get(name)
        if outer:
            (last,) = (r for r in placed.rings if r.around == guard.name)
            self.assertEqual(
                (last.net, tuple(last.rows)), (outer, ("ringtop", "m1", "bottom"))
            )
        self.assertEqual(len(rings), 2 if outer else 1)
        # The outermost ring at the cell's left edge: nothing of another
        # net, nor diffusion or poly, beyond its column, only the pads of
        # its net's landing on its rail.
        edge = min(placed.rows.shapes[i].rect.x0 for i in last.shapes)
        beyond = [
            s
            for s in cell.shapes
            if s.layer not in ("nplus", "pplus", "nwell")
            and (s.net != last.net or s.layer in ("diff", "tap", "poly"))
            and s.rect.x0 < edge
        ]
        self.assertEqual(beyond, [])
        # A stated junction's run of diffusion marked at zero overlap, where
        # the PDK marks one; nothing else marked.
        layer = pdk.descriptor.layout.latchup_mark
        marked = sorted(s.rect for s in cell.shapes if layer and s.layer == layer)
        if (name.endswith("_marked") or outer) and layer:
            runs = sorted(
                s.rect
                for s in cell.shapes
                if s.layer == "diff" and any(s.rect.overlaps(m) for m in marked)
            )
            self.assertTrue(marked)
            self.assertEqual(marked, runs)
        else:
            self.assertEqual(marked, [])
        if name.endswith("_side"):
            # a's feed crosses the ring's right column above m1.
            right = guard.right
            self.assertTrue(
                any(
                    s.net == "a"
                    and s.layer not in ("m1", "li", "diff", "tap", "poly")
                    and not tech.is_cut(s.layer)
                    and s.rect.x0 < right.x0
                    and right.x1 < s.rect.x1
                    for s in cell.shapes
                )
            )
        root = Path(os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp())
        directory = root / name
        directory.mkdir(parents=True, exist_ok=True)
        drawing = directory / "layout.gds"
        gds.write(cell, tech, drawing)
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
        found = self.on_pdk(name)
        first, renamed = found.fingerprints(PDK)
        self.assertEqual(renamed, first)

    def test_every_point_has_its_image(self) -> None:
        for found in fixture_goldens.fixtures("rings"):
            if PDK not in found.pdks:
                continue
            with self.subTest(case=found.name):
                self.assertEqual(found.unpaired(PDK), "")


def _case_test(check: str, name: str) -> Callable[[RingsCheckTest], None]:
    def test(self: RingsCheckTest) -> None:
        getattr(self, check)(name)

    return test


for _case in fixture_goldens.fixtures("rings"):
    setattr(
        RingsCheckTest,
        f"test_{_case.name}_rings_and_its_drc_and_lvs",
        _case_test("check_rings", _case.name),
    )
    setattr(
        RingsCheckTest,
        f"test_{_case.name}_reversed_names_draw_the_same",
        _case_test("check_reversed", _case.name),
    )


if __name__ == "__main__":
    rest = fixture_goldens.configured(sys.argv[1:])
    PDK, MAGIC, NETGEN = rest[:3]
    sharded_unittest.main(by_test=True, argv=[sys.argv[0], *rest[3:]])
