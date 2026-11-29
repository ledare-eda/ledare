# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Where `diode_row`'s build drew its pins, on each PDK, which its script
states: bias on m3, the run that rises from the via on the diode's contact
to the cell's top edge, over the diode's diffusion, its contact; and vss on
m1, its tap's rail, below the diffusion; the cell's pins its two ports
alone. The build's drawing lowered the script's graph and finished the
cell, whose connectivity holds, and its DRC and LVS are the block's own
tests (BUILD.bazel)."""

from __future__ import annotations

import argparse
import sys
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.layout import cell_pb2

ARGUMENTS = argparse.Namespace()


def _file(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None:
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def _top(library: cell_pb2.Library) -> cell_pb2.Cell:
    (top,) = [c for c in library.cells if c.name == library.top]
    return top


class DiodeRowTest(unittest.TestCase):
    def test_the_pins_stand_where_the_script_exports_them(self) -> None:
        for pdk in ARGUMENTS.pdks:
            with self.subTest(pdk=pdk):
                cell = _top(
                    cell_pb2.Library.FromString(
                        _file(ARGUMENTS.cells[pdk]).read_bytes()
                    )
                )
                pins = {p.net: p for p in cell.geometry.pins}
                self.assertEqual(
                    sorted(p.net for p in cell.geometry.pins), ["bias", "vss"]
                )
                top = max(s.rect.y1 for s in cell.geometry.shapes)
                (diffusion,) = [
                    s.rect
                    for s in cell.geometry.shapes
                    if s.layer == "diff" and s.net == "bias"
                ]
                bias, vss = pins["bias"], pins["vss"]
                # bias rises on m3 from over the diode's contact to the top
                # edge.
                self.assertEqual(bias.layer, "m3")
                self.assertEqual(bias.rect.y1, top)
                self.assertLess(bias.rect.y0, diffusion.y1)
                self.assertGreater(bias.rect.x1, diffusion.x0)
                self.assertLess(bias.rect.x0, diffusion.x1)
                # vss is the tap's rail on m1, below the diffusion.
                self.assertEqual(vss.layer, "m1")
                self.assertLessEqual(vss.rect.y1, diffusion.y0)
                self.assertTrue(
                    any(
                        s.layer == "m1" and s.net == "vss" and s.rect == vss.rect
                        for s in cell.geometry.shapes
                    )
                )


def _pairs(values: list[str]) -> dict[str, str]:
    return dict(value.split("|", 1) for value in values)


def _main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument(
        "--cells", action="append", default=[], help="<pdk>|<cells.binpb>"
    )
    global ARGUMENTS
    ARGUMENTS, rest = parser.parse_known_args()
    ARGUMENTS.cells = _pairs(ARGUMENTS.cells)
    ARGUMENTS.pdks = sorted(ARGUMENTS.cells)
    unittest.main(argv=[sys.argv[0], *rest])


if __name__ == "__main__":
    _main()
