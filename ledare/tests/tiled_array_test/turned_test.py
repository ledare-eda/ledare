# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Checks the capacitors' units standing turned in tiles on gf180mcuD
(docs/proposals/done/parallel_passives.md, step 3a), from what the turned
fixture's build wrote: the block's cell records the plates that stand turned
a quarter, each device once for each turn, CL's at a quarter and three
quarters, CQ's two tiles' at one quarter turn in one record, CS's at a
quarter and three quarters and none of its upright and half turned ones, CU's upright in a subcell that a wrapper turns a quarter,
and none of CN's, a quarter turned in a subcell that a wrapper turns a
quarter; and the extraction writes each MIM capacitor's card at its
schematic's width and length.

    turned_test --cells=<rlocation> --extraction=<rlocation>
"""

from __future__ import annotations

import argparse
import re
import sys
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.circuit import extraction_testing
from ledare.layout import cell_pb2


class _Files:
    """The test's files, from its arguments."""

    cells: Path
    extraction: Path


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


class TurnedTest(unittest.TestCase):
    def test_the_blocks_cell_records_the_plates_that_stand_a_quarter_turned(
        self,
    ) -> None:
        library = cell_pb2.Library.FromString(_Files.cells.read_bytes())
        top = next(c for c in library.cells if c.name == library.top).geometry
        # Each device, turn and mirror once, with its plates there.
        recorded = sorted(
            (t.device, t.rotation, t.mirror, len(t.plates)) for t in top.turned
        )
        self.assertEqual(
            recorded,
            [
                ("CL", 90, False, 1),
                ("CL", 270, False, 1),
                ("CQ", 90, False, 2),
                ("CS", 90, False, 1),
                ("CS", 270, False, 1),
                ("CU", 90, False, 1),
            ],
        )
        # Each recorded plate a top plate of the cell's, 8 um long across
        # where turned a quarter.
        plates = {
            (s.rect.x0, s.rect.y0, s.rect.x1, s.rect.y1)
            for s in top.shapes
            if s.net.startswith("top_")
        }
        for turned in top.turned:
            for plate in turned.plates:
                with self.subTest(device=turned.device, rotation=turned.rotation):
                    self.assertIn((plate.x0, plate.y0, plate.x1, plate.y1), plates)
                    if turned.device != "CS":
                        self.assertEqual(plate.x1 - plate.x0, 8000)
                        self.assertEqual(plate.y1 - plate.y0, 5000)

    def test_the_extraction_writes_each_cards_schematic_size(self) -> None:
        sizes: dict[str, list[tuple[str, str]]] = {}
        for line in extraction_testing.text_of(_Files.extraction).splitlines():
            card = re.match(
                r"^X\S+ (top_\w)\S* \S+ cap_mim\S* c_width=(\S+) c_length=(\S+)", line
            )
            if card:
                sizes.setdefault(card.group(1), []).append(
                    (card.group(2), card.group(3))
                )
        self.assertEqual(
            sizes,
            {
                "top_l": [("5u", "8u")] * 2,
                "top_q": [("5u", "8u")] * 2,
                "top_s": [("5u", "5u")] * 4,
                "top_u": [("5u", "8u")],
                "top_n": [("5u", "8u")],
            },
        )


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--cells", required=True)
    parser.add_argument("--extraction", required=True)
    parsed, rest = parser.parse_known_args(sys.argv[1:])
    _Files.cells = _runfile(parsed.cells)
    _Files.extraction = _runfile(parsed.extraction)
    unittest.main(argv=[sys.argv[0], *rest])
