# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests that the extraction's sa and sb of each transistor are the SA and
SB that fingers.py measures of its drawn finger (`Finger.sa`, `sb`),
which the matching test's same diffusion lengths compares: on each case
of rows_check_test, on both PDKs, written to GDS as gds.py writes a
layout and figured by the crate's diffusions of its flat copy
(//ledare/toolbox/extraction:diffusion_probe, `--layout`). Where a tap is
butted to a run's end, the extraction's run goes on through it to its far
edge, as the active area does, where the finger's run of diffusion
stops at the tap (decisions/signoff.md, "Each finger's sa and sb
are ...")."""

from __future__ import annotations

import subprocess
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.layout import fingers as fingers_lib
from ledare.layout import gds, placed_rows_testing, rows_check_test
from ledare.layout.cell import Cell
from ledare.layout.fingers import Finger
from ledare.layout.geometry import Rect
from ledare.layout.rows.taps.tap_distance_testing import fixture_pdk
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.runfiles import own_path


def _butted(finger: Finger, taps: list[Rect]) -> tuple[int, int]:
    """How far the taps butted to the ends of `finger`'s run of diffusion,
    across the whole width of its channel, reach past them: on its low
    side and on its high side."""
    c, run = finger.channel, finger.diffusion
    low = high = 0
    for t in taps:
        if finger.direction == "y":
            if t.y0 > c.y0 or t.y1 < c.y1:
                continue
            if t.x1 == run.x0:
                low = max(low, t.width)
            if t.x0 == run.x1:
                high = max(high, t.width)
        else:
            if t.x0 > c.x0 or t.x1 < c.x1:
                continue
            if t.y1 == run.y0:
                low = max(low, t.height)
            if t.y0 == run.y1:
                high = max(high, t.height)
    return low, high


# The crate's diffusions of a layout's flat copy, in the runfiles.
PROBE = own_path("ledare/toolbox/extraction/diffusion_probe")


def _extracted(
    cell: Cell, pdk: pdk_lib.Pdk, found: list[Finger]
) -> dict[str, tuple[int, int]]:
    """The extraction's sa and sb of each of `found`, the fingers of
    `cell`, by its index there, from `cell` written to GDS."""
    files = runfiles.Create()
    probe = files.Rlocation(PROBE) if files is not None else None
    assert probe is not None, PROBE
    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        gds.write(cell, Tech(pdk), work / "cell.gds")
        (work / "pdk.binpb").write_bytes(pdk.descriptor.SerializeToString())
        (work / "points").write_text(
            "".join(f"{k} {f.channel.x0} {f.channel.y0}\n" for k, f in enumerate(found))
        )
        ran = subprocess.run(
            [
                probe,
                f"--layout={work / 'cell.gds'}",
                f"--descriptor={work / 'pdk.binpb'}",
                f"--points={work / 'points'}",
                f"--out={work / 'out'}",
            ],
            capture_output=True,
            text=True,
            check=False,
        )
        assert ran.returncode == 0, ran.stderr
        lines = (work / "out").read_text().splitlines()
    return {
        name: (int(sa), int(sb))
        for name, _, _, sa, sb, *_ in (line.split() for line in lines)
    }


def _cases(pdk: pdk_lib.Pdk) -> dict[str, rows_check_test._Rows]:
    """rows_check_test's cases of rows on `pdk`, by name, as fingers_test
    takes them."""
    n = rows_check_test._Kind(pdk, nmos=True)
    p = rows_check_test._Kind(pdk, nmos=False)
    return {
        **{
            f"{name}_{kind.name}": one(kind)
            for name, one in rows_check_test._ONE.items()
            for kind in (n, p)
        },
        **{name: both(n, p) for name, both in rows_check_test._BOTH.items()},
    }


class ExtractionFingersTest(unittest.TestCase):
    def test_sa_and_sb_are_the_fingers(self) -> None:
        """Every finger of rows_check_test's cases, dummies too, each on
        the PDK that rows_check_test draws it on (`AT_15_UM`): the
        extraction's sa and sb are its SA and SB, and the length of a tap
        butted to its run's end beyond it; some cases butt taps, on both
        PDKs."""
        for pdk_name in placed_rows_testing.PDKS:
            butted = 0
            for at_15 in (False, True):
                pdk = fixture_pdk(pdk_name) if at_15 else pdk_testing.load(pdk_name)
                for name, rows in _cases(pdk).items():
                    if (name in rows_check_test.AT_15_UM) != at_15:
                        continue
                    with self.subTest(pdk=pdk_name, case=name):
                        cell, _ = rows_check_test._placed(rows, pdk)
                        found = fingers_lib.fingers(
                            cell, rows.block.package, pdk.descriptor.layout
                        )
                        taps = [s.rect for _, s in cell.flat() if s.layer == "tap"]
                        extracted = _extracted(cell, pdk, found)
                        for k, finger in enumerate(found):
                            low, high = _butted(finger, taps)
                            butted += bool(low or high)
                            self.assertEqual(
                                extracted[str(k)],
                                (finger.sa + low, finger.sb + high),
                                f"{finger.name} at {finger.channel}",
                            )
            with self.subTest(pdk=pdk_name):
                self.assertGreater(butted, 0)


if __name__ == "__main__":
    unittest.main()
