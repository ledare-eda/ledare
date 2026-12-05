# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Checks the 8-bit capacitor array fixture's split fill exclusions and matching
report on gf180mcuD (docs/proposals/done/parallel_passives.md, step 2b)."""

import argparse
import sys
import unittest
from pathlib import Path

from python.runfiles import Runfiles

from ledare.layout import cell_pb2
from ledare.signoff.matching import matching_report_pb2

CELLS_PATH = ""
MATCHING_PATH = ""


def _runfile(path: str) -> Path:
    runfiles = Runfiles.Create()
    assert runfiles is not None
    located = runfiles.Rlocation(path)
    assert located is not None, f"{path} not in runfiles"
    return Path(located)


def _area_um2(r: cell_pb2.Rect) -> float:
    return ((r.x1 - r.x0) * (r.y1 - r.y0)) / 1_000_000.0


class EightBitArrayTest(unittest.TestCase):
    def test_four_exclusions_stay_under_de3_and_keep_de4_space(self) -> None:
        library = cell_pb2.Library()
        library.ParseFromString(_runfile(CELLS_PATH).read_bytes())
        top = next(c for c in library.cells if c.name == library.top)
        pmndmy = sorted(
            (s.rect for s in top.geometry.shapes if s.layer == "pmndmy"),
            key=lambda r: r.y0,
        )
        # Four separate fill-exclusion statements, one per 4-row group.
        self.assertEqual(len(pmndmy), 4, f"expected 4 pmndmy boxes, got {len(pmndmy)}")
        # Each individual exclusion is well under DE.3's 15,000 um^2.
        for rect in pmndmy:
            self.assertLess(_area_um2(rect), 15_000.0)
        # Adjacent groups' exclusions keep DE.4's 20 um space between them.
        for lower, upper in zip(pmndmy, pmndmy[1:]):
            self.assertGreaterEqual(upper.y0 - lower.y1, 20_000)
        # One merged exclusion over all 16 rows would exceed DE.3's 15,000 um^2.
        whole = cell_pb2.Rect(
            x0=min(r.x0 for r in pmndmy),
            y0=min(r.y0 for r in pmndmy),
            x1=max(r.x1 for r in pmndmy),
            y1=max(r.y1 for r in pmndmy),
        )
        self.assertGreater(_area_um2(whole), 15_000.0)

    def test_matching_measures_whole_group_at_precise_level_and_finds_20um_compactness(
        self,
    ) -> None:
        report = matching_report_pb2.MatchingReport()
        report.ParseFromString(_runfile(MATCHING_PATH).read_bytes())
        self.assertEqual(report.error, "")
        self.assertEqual(len(report.groups), 1)
        group = report.groups[0]
        self.assertEqual(group.name, "C0/C1/C2/C3/C4/C5/C6/C7/CD")
        self.assertEqual(group.level, "precise")
        self.assertEqual(group.unchecked, "")
        compactness = next(r for r in group.rules if r.rule == "compact_placement")
        self.assertFalse(compactness.passed)
        # 20 um DE.4 gap between groups' drawn exclusions (plus bottom-plate
        # enclosure and leg length between top plates) fails compactness's 5 um.
        self.assertGreaterEqual(compactness.value, 20.0)
        self.assertEqual(compactness.limit, 5.0)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--cells", required=True)
    parser.add_argument("--matching", required=True)
    parsed, rest = parser.parse_known_args(sys.argv[1:])
    CELLS_PATH = parsed.cells
    MATCHING_PATH = parsed.matching
    unittest.main(argv=[sys.argv[0], *rest])
