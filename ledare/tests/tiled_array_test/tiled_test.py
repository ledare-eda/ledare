# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Checks the 8-bit capacitor array drawn in four tiles on gf180mcuD
(docs/proposals/done/parallel_passives.md, step 3a), from what its build wrote:
each tile's part counts the units that it draws of each bit that it draws in
part and names those that it draws whole; each tile's cell records the top
plates that its `finish` counted, as many as its part counts; the block's
cell counts none, records each of its 256 top plates with its bit's
capacitor, as its tiles' flattens moved them, and has four fill exclusions,
each under DE.3's area and 20 um from the next; the extraction gives each of
the 256 cards one point, in one recorded plate of its bit, each plate one
card's; and the matching report measures the whole group across the tiles at
the precise level, its compactness short by the gaps between them.

    tiled_test --cells=<rlocation> --extraction=<rlocation> --matching=<rlocation>
        <rlocation> ...

the last the files that the script's layout steps wrote.
"""

from __future__ import annotations

import argparse
import sys
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.circuit import extraction_pb2
from ledare.layout import cell_pb2
from ledare.layout.model import part_pb2
from ledare.signoff.matching import matching_report_pb2


class _Files:
    """The test's files, from its arguments."""

    subcells: Path
    level_cells: Path
    cells: Path
    extraction: Path
    matching: Path


# Each tile's units of the bits that it draws in part, and the one bit, its
# tail, that it draws whole or in part, as tiled.stk.star draws them.
_SHARED = {"C7": 32, "C6": 16, "C5": 8, "C4": 4, "C3": 2, "C2": 1}
_TAILS = ["C0", "C1", "C1", "CD"]


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def _top(library: cell_pb2.Library) -> cell_pb2.Geometry:
    return next(c for c in library.cells if c.name == library.top).geometry


def _area_um2(r: cell_pb2.Rect) -> float:
    return ((r.x1 - r.x0) * (r.y1 - r.y0)) / 1_000_000.0


class TiledTest(unittest.TestCase):
    def test_each_tiles_part_counts_its_units_of_a_bit_in_part(self) -> None:
        for g, tail in enumerate(_TAILS):
            with self.subTest(tile=g):
                path = _Files.subcells / "level_1" / f"tile({g})" / "part.binpb"
                part = part_pb2.Part.FromString(path.read_bytes())
                counted = {u.device: u.count for u in part.units}
                expected = dict(_SHARED)
                # C1's two units stand in two tiles; C0's one and CD's one
                # each in one, whole.
                if tail == "C1":
                    expected["C1"] = 1
                self.assertEqual(counted, expected)
                self.assertEqual(sorted(part.devices), sorted([*_SHARED, tail]))
                # Each bit's bottom plates' net crosses the cut, as the rest
                # of a bit drawn in part stands outside it, and the top's.
                bottom = {"C0": "b0", "C1": "b1", "CD": "bd"}[tail]
                self.assertEqual(
                    sorted(part.ports),
                    sorted(["top", bottom, *(f"b{k}" for k in range(2, 8))]),
                )

    def test_each_tiles_cell_records_the_plates_that_its_part_counts(self) -> None:
        for g, tail in enumerate(_TAILS):
            with self.subTest(tile=g):
                path = _Files.level_cells / f"tile({g})" / "cells.binpb"
                library = cell_pb2.Library.FromString(path.read_bytes())
                recorded = {tuple(u.devices): u.count for u in _top(library).units}
                expected = {(name,): count for name, count in _SHARED.items()}
                expected[(tail,)] = 1
                self.assertEqual(recorded, expected)

    def test_the_blocks_cell_counts_no_plates_and_four_exclusions(self) -> None:
        library = cell_pb2.Library.FromString(_Files.cells.read_bytes())
        top = _top(library)
        self.assertEqual(list(top.units), [])
        recorded: dict[str, int] = {}
        for unit in top.passives:
            recorded[unit.device] = recorded.get(unit.device, 0) + 1
        self.assertEqual(recorded, {f"C{k}": 1 << k for k in range(8)} | {"CD": 1})
        plates = sorted(
            (s.rect.x0, s.rect.y0, s.rect.x1, s.rect.y1)
            for s in top.shapes
            if s.layer == "capm"
        )
        self.assertEqual(
            sorted((u.rect.x0, u.rect.y0, u.rect.x1, u.rect.y1) for u in top.passives),
            plates,
        )
        exclusions = sorted(
            (s.rect for s in top.shapes if s.layer == "pmndmy"),
            key=lambda r: r.y0,
        )
        self.assertEqual(len(exclusions), 4)
        for rect in exclusions:
            self.assertLess(_area_um2(rect), 15_000.0)
        for lower, upper in zip(exclusions, exclusions[1:]):
            self.assertGreaterEqual(upper.y0 - lower.y1, 20_000)

    def test_each_card_has_one_point_in_one_plate_of_its_bit(self) -> None:
        """Magic gives each of the 256 cards one point, which one plate that
        the block's cell records holds, of the bit whose bottom plate's net
        the card is on, each plate one card's."""
        top = _top(cell_pb2.Library.FromString(_Files.cells.read_bytes()))
        extraction = extraction_pb2.Extraction.FromString(
            _Files.extraction.read_bytes()
        )
        points: dict[str, list[tuple[int, int]]] = {}
        for point in extraction.passives:
            points.setdefault(point.device, []).append((point.x_nm, point.y_nm))
        cards = [
            card
            for card in extraction.cards
            if card.WhichOneof("element") == "device"
            and card.device.cell.startswith("cap_mim")
        ]
        self.assertEqual(len(cards), 256)
        bits = {f"b{k}": f"C{k}" for k in range(8)} | {"bd": "CD"}
        taken: set[int] = set()
        for card in cards:
            (point,) = points[card.name]
            holding = [
                k
                for k, u in enumerate(top.passives)
                if u.rect.x0 <= point[0] < u.rect.x1
                and u.rect.y0 <= point[1] < u.rect.y1
            ]
            self.assertEqual(len(holding), 1, (card.name, point))
            # The bottom plate's node, of its net and a node of it, `b7.t68`.
            bottom = card.device.nets[1].partition(".")[0]
            self.assertEqual(top.passives[holding[0]].device, bits[bottom])
            self.assertNotIn(holding[0], taken, card.name)
            taken.add(holding[0])

    def test_matching_measures_the_whole_group_across_the_tiles(self) -> None:
        report = matching_report_pb2.MatchingReport.FromString(
            _Files.matching.read_bytes()
        )
        self.assertEqual(report.error, "")
        [group] = report.groups
        self.assertEqual(group.name, "C0+C1+C2+C3+C4+C5+C6+C7+CD")
        self.assertEqual(group.level, "precise")
        self.assertEqual(group.unchecked, "")
        compactness = next(r for r in group.rules if r.rule == "compact_placement")
        self.assertEqual(
            (
                compactness.passed,
                compactness.value,
                compactness.limit,
                compactness.detail,
            ),
            (
                False,
                29.885,
                5.0,
                "nothing else in the group's array; its widest gaps 2.4 um in a row "
                "and 29.9 um between rows",
            ),
        )


def _directory(paths: list[str], suffix: str) -> Path:
    """The directory of `paths`, rlocations, whose name ends in `suffix`."""
    [found] = [p for p in paths if p.endswith(suffix)]
    return _runfile(found)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--cells", required=True)
    parser.add_argument("--extraction", required=True)
    parser.add_argument("--matching", required=True)
    parser.add_argument("script", nargs="+")
    parsed, rest = parser.parse_known_args(sys.argv[1:])
    _Files.subcells = _directory(parsed.script, "_layout_script_subcells")
    _Files.level_cells = _directory(parsed.script, "_layout_script_level_1_cells")
    _Files.cells = _runfile(parsed.cells)
    _Files.extraction = _runfile(parsed.extraction)
    _Files.matching = _runfile(parsed.matching)
    unittest.main(argv=[sys.argv[0], *rest])
