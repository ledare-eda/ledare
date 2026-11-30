# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Tests GF180MCU's KLayout fill scripts (fill_all.rb, which runs
fill_comp.rb, fill_poly2.rb and fill_metal.rb) as the repository's patches
patch them, on an empty cell 200 um square:

- gf180mcu_klayout_fill_threads.patch: a thread count given on the
  command line, a string there, runs;
- gf180mcu_klayout_fill_unused_cells.patch: the output has one top cell,
  the input's, and no unplaced fill cell beside it, also where none is
  placed, in a cell 4 um square;
- gf180mcu_klayout_fill_metal_blockage.patch: no dummy metal stands over
  Metal1_BLK to Metal5_BLK, which the cell's left half carries;
- gf180mcu_klayout_fill_feol_blockage.patch: no dummy COMP or poly2 over
  COMP_BLK and Poly2_BLK, likewise.

The right half is filled on every layer, so that the left's emptiness is
the blockages'. A separate pad fixture distinguishes the selected primitive
revision's 5 um COMP fill clearance from the Ciel base revision's 7 um.

Usage: gf180mcu_fill_test.py <strmrun> <PDK_ROOT>, each a rlocation.
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

import gdstk
from python.runfiles import runfiles

STRMRUN = ""
PDK_ROOT = ""

_SCRIPT = "gf180mcuD/libs.tech/klayout/tech/scripts/fill_all.rb"
# The cell, um: 200 square, its left half under the blockages.
_SIDE = 200.0
# Each fill layer's dummy (datatype 4) and the blockage that keeps it out
# (datatype 5): COMP, Poly2 and Metal1 to Metal5.
_LAYERS = (22, 30, 34, 36, 42, 46, 81)


def _runfile(path: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    assert located is not None, path
    return Path(located)


def _filled(
    directory: Path, side: float, blocked: bool, pad: bool = False
) -> tuple[subprocess.CompletedProcess[str], gdstk.Library]:
    """The run of the scripts over a cell `side` um square, a frame of
    Metal1 giving it its extent, with every blockage over its left half if
    `blocked`, and what they wrote."""
    library = gdstk.Library(unit=1e-6, precision=1e-9)
    top = library.new_cell("top")
    for x0, y0 in ((0, 0), (0, side - 1), (side - 1, 0), (side - 1, side - 1)):
        top.add(gdstk.rectangle((x0, y0), (x0 + 1, y0 + 1), layer=34, datatype=0))
    if blocked:
        for layer in _LAYERS:
            top.add(gdstk.rectangle((0, 0), (side / 2, side), layer=layer, datatype=5))
    if pad:
        top.add(gdstk.rectangle((80, 80), (120, 120), layer=37, datatype=0))
    source, filled = directory / f"in{side:g}.gds", directory / f"out{side:g}.gds"
    library.write_gds(str(source))
    script = _runfile(PDK_ROOT).parent / _SCRIPT
    command = [str(_runfile(STRMRUN)), str(script)]
    for name, value in (
        ("input", source),
        ("output", filled),
        ("threads", "1"),
        ("no_scribe_line", "true"),
    ):
        command += ["-v", f"{name}={value}"]
    result = subprocess.run(
        command, cwd=directory, capture_output=True, text=True, timeout=300
    )
    return result, gdstk.read_gds(str(filled)) if filled.exists() else gdstk.Library()


class FillTest(unittest.TestCase):
    result: subprocess.CompletedProcess[str]
    library: gdstk.Library
    small: gdstk.Library
    directory: tempfile.TemporaryDirectory[str]

    @classmethod
    def setUpClass(cls) -> None:
        """Fills the cell, and one 4 um square, too small for any fill."""
        cls.directory = tempfile.TemporaryDirectory()
        directory = Path(cls.directory.name)
        cls.result, cls.library = _filled(directory, _SIDE, blocked=True)
        _, cls.small = _filled(directory, 4.0, blocked=False)

    @classmethod
    def tearDownClass(cls) -> None:
        cls.directory.cleanup()

    def test_runs_with_its_threads_from_the_command_line(self) -> None:
        self.assertEqual(
            self.result.returncode, 0, self.result.stdout + self.result.stderr
        )

    def test_one_top_cell(self) -> None:
        """Also where no fill cell is placed, as in a cell too small for
        any."""
        for library in (self.library, self.small):
            self.assertEqual([c.name for c in library.top_level()], ["top"])

    def test_no_dummy_over_its_blockage(self) -> None:
        (top,) = [c for c in self.library.cells if c.name == "top"]
        assert isinstance(top, gdstk.Cell)
        flat = top.copy("flat").flatten()
        for layer in _LAYERS:
            with self.subTest(layer=layer):
                dummies = [
                    p.bounding_box()
                    for p in flat.polygons
                    if (p.layer, p.datatype) == (layer, 4)
                ]
                self.assertTrue(any(x0 >= _SIDE / 2 for (x0, _), _ in dummies))
                over = [b for b in dummies if b[0][0] < _SIDE / 2]
                self.assertEqual(over, [])

    def test_primitive_revision_pad_clearance(self) -> None:
        """The separately pinned primitive sources, rather than Ciel's,
        supply the fill script: upstream relaxed the pad margin to 5 um.
        This is a fill setting, not a reading of DCF.9 for RF circuits.
        """
        result, library = _filled(
            Path(self.directory.name), _SIDE, blocked=False, pad=True
        )
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        (top,) = library.top_level()
        assert isinstance(top, gdstk.Cell)
        flat = top.copy("flat").flatten()
        gaps: list[float] = []
        for polygon in flat.polygons:
            if (polygon.layer, polygon.datatype) != (22, 4):
                continue
            (x0, y0), (x1, y1) = polygon.bounding_box()
            if y0 < 120 and y1 > 80:
                gaps.append(max(80 - x1, x0 - 120))
            if x0 < 120 and x1 > 80:
                gaps.append(max(80 - y1, y0 - 120))
        self.assertTrue(gaps)
        self.assertGreaterEqual(min(gaps), 5.0)
        self.assertLess(min(gaps), 7.0)


if __name__ == "__main__":
    STRMRUN, PDK_ROOT = sys.argv[1:3]
    del sys.argv[1:3]
    unittest.main()
