# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""The capacitor array's grid, as its script deals it (cdac.stk.star's
`_common_centroid`), read from the rows that it declares: at the block's 5
bits on each PDK, as the build writes them, the grid that the Python layout
drew (`cdac_placement.common_centroid`, which the script replaced), the
dummy and the empty cells in the corners and each bit's units at the edges
in proportion; and from 1 to 7 bits, as the host writes them in the test's
process on sky130A, its own single cuts none, every unit once on a grid of
odd rows and columns, as square as that allows, with every bit's centroid
at its centre; and none at 0 bits, which the schematic refuses, its
matched group CD alone, before the script's own refusal.

    cdac_grid_test --layout-script <pdk> <rlocation> ... ...
        --host=<rlocation> --descriptors=<rlocation> --script=<rlocation>
"""

from __future__ import annotations

import argparse
import math
import sys
import unittest
from collections import Counter
from pathlib import Path

from python.runfiles import runfiles

from blocks.cdac.cdac_pb2 import CdacParameters
from ledare import block as block_lib
from ledare.layout.drawers import script_drawer
from ledare.layout.rows.declarations_pb2 import Declarations
from ledare.layout.stick import diagram
from ledare.pdk import testing as pdk_testing
from ledare.schematic.procedural.script import ScriptError

cdac = block_lib.load("//blocks/cdac:cdac").generator

# Rows of names, row 0 at the bottom, "" for an empty cell.
Grid = list[list[str]]

# The grid at 5 bits, row 0 at the bottom, as the Python dealt it.
_FIVE_BITS: Grid = [
    ["", "C4", "C3", "C4", "C2", "C4", "CD"],
    ["C1", "C3", "C4", "C2", "C4", "C3", "C3"],
    ["C4", "C4", "C4", "C0", "C4", "C4", "C4"],
    ["C3", "C3", "C4", "C2", "C4", "C3", "C1"],
    ["", "C4", "C2", "C4", "C3", "C4", ""],
]

_BLOCK = "//blocks/cdac:cdac"


class _Files:
    """The declarations that the build wrote, by PDK, and what the host's
    run in the test's process reads."""

    declarations: dict[str, Path] = {}
    host: Path
    descriptors: Path
    script: Path


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def _grid(declarations: Declarations) -> Grid:
    """The rows of units that `declarations` place, row 0 at the bottom."""
    (frame,) = declarations.frames
    rows = [
        [name if name != "-" else "" for name in row.capacitor_units.places]
        for row in frame.rows
        if row.WhichOneof("row") == "capacitor_units"
    ]
    return list(reversed(rows))


def _shape(units: int) -> tuple[int, int]:
    """The grid's rows and columns for `units` units, as the Python dealt
    them: both odd, as square as that allows, with one cell more than the
    units."""
    cells = units + 1
    rows = max(1, math.isqrt(cells))
    rows -= 1 - rows % 2
    columns = -(-cells // rows)
    columns += 1 - columns % 2
    return rows, columns


def _written(bits: int) -> Grid:
    """The grid that the host declares at `bits` bits on sky130A, the
    block's parameters there but its single cuts, none."""
    pdk = pdk_testing.load("sky130A")
    parameters = CdacParameters(
        bits=bits,
        unit_width={"nm": 3000},
        unit_length={"nm": 3000},
        channel_base={"nm": 2965},
        track_pitch={"nm": 615},
    )
    layout = script_drawer.ScriptLayout(
        cdac,
        diagram.Diagram(
            _Files.script, _Files.descriptors, ("sky130A",), _BLOCK, script=True
        ),
        _Files.host,
    )
    return _grid(layout.written(parameters, pdk).declarations)


class FiveBitsTest(unittest.TestCase):
    def grids(self) -> dict[str, Grid]:
        self.assertEqual(sorted(_Files.declarations), ["gf180mcuD", "sky130A"])
        return {
            pdk: _grid(Declarations.FromString(path.read_bytes()))
            for pdk, path in _Files.declarations.items()
        }

    def test_the_grid_is_the_pythons(self) -> None:
        for pdk, grid in self.grids().items():
            with self.subTest(pdk=pdk):
                self.assertEqual(grid, _FIVE_BITS)

    def test_dummy_and_empty_cells_in_the_corners(self) -> None:
        for pdk, grid in self.grids().items():
            with self.subTest(pdk=pdk):
                self.assertEqual((len(grid), len(grid[0])), (5, 7))
                corners = sorted(grid[r][c] for r in (0, 4) for c in (0, 6))
                self.assertEqual(corners, ["", "", "", "CD"])

    def test_units_spread_to_the_edges_in_proportion(self) -> None:
        """Half of each capacitor's units of two or more are at the edges,
        as half of the array's are."""
        for pdk, grid in self.grids().items():
            with self.subTest(pdk=pdk):
                edge = Counter(
                    name
                    for r, row in enumerate(grid)
                    for c, name in enumerate(row)
                    if name and min(r, len(grid) - 1 - r, c, len(row) - 1 - c) == 0
                )
                for k in range(2, 5):
                    self.assertEqual(edge[f"C{k}"], 2**k // 2, f"C{k}")


class BitsTest(unittest.TestCase):
    def test_every_unit_once_with_the_centroids_at_the_centre(self) -> None:
        for bits in range(1, 8):
            with self.subTest(bits=bits):
                grid = _written(bits)
                counts = Counter(name for row in grid for name in row if name)
                expected = {f"C{k}": 2**k for k in range(bits)} | {"CD": 1}
                self.assertEqual(dict(counts), expected)
                self.assertEqual({len(row) for row in grid}, {len(grid[0])})
                rows, columns = _shape(2**bits)
                self.assertEqual((len(grid), len(grid[0])), (rows, columns))
                self.assertEqual((rows % 2, columns % 2), (1, 1))
                centre = (rows // 2, columns // 2)
                self.assertEqual(grid[centre[0]][centre[1]], "C0")
                for k in range(bits):
                    cells = [
                        (r, c)
                        for r, row in enumerate(grid)
                        for c, name in enumerate(row)
                        if name == f"C{k}"
                    ]
                    total = [sum(cell[i] - centre[i] for cell in cells) for i in (0, 1)]
                    self.assertEqual(total, [0, 0], f"C{k}")

    def test_at_least_one_bit(self) -> None:
        with self.assertRaises(ScriptError) as raised:
            _written(0)
        self.assertIn(
            "a matched group needs at least two members", str(raised.exception)
        )


def main() -> None:
    parser = argparse.ArgumentParser()
    # Each PDK's files of what the host's action wrote, the declarations
    # among them.
    parser.add_argument("--layout-script", action="append", nargs="+", default=[])
    for flag in ("--host", "--descriptors", "--script"):
        parser.add_argument(flag, required=True)
    args, rest = parser.parse_known_args()
    for pdk, *rlocations in args.layout_script:
        (found,) = (
            r for r in rlocations if r.endswith("_layout_script_declarations.binpb")
        )
        _Files.declarations[pdk] = _runfile(found)
    _Files.host = _runfile(args.host)
    _Files.descriptors = _runfile(args.descriptors)
    _Files.script = _runfile(args.script)
    unittest.main(argv=[sys.argv[0], *rest])


if __name__ == "__main__":
    main()
