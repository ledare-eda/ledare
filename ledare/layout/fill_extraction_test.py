# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests the extraction of a block's own fill as floating metal
(extraction/extract.rs, floating.rs), as Magic extracts it on a PDK: two wires
with a row of the PDK's fill squares between them.

What the field asks of floating fill between two wires: their coupling is
more than with the fill grounded, which turns what it couples into
capacitance to ground, and less than with the fill grounded plus the
series coupling through it with no capacitance of its own to ground, the
most that a floating conductor can add. Without fill no node is taken out,
the substrate's least of all.

Usage: fill_extraction_test.py <pdk> <magic rlocation>
"""

from __future__ import annotations

import sys
import tempfile
import unittest
from pathlib import Path

import gdstk
from python.runfiles import runfiles

from ledare.circuit import cards as cards_lib
from ledare.circuit import extraction_testing
from ledare.layout import extracted_marks, extraction_check
from ledare.layout import gds as gds_lib
from ledare.pdk import testing as pdk_testing

PDK = pdk_testing.load(sys.argv[1])
_files = runfiles.Create()
assert _files is not None
_magic = _files.Rlocation(sys.argv[2])
assert _magic is not None
MAGIC = Path(_magic)

# The wires, in um: a and b, 1 wide and 20 long, 6 apart, and the squares,
# 2 wide, 1.2 apart, along the middle of the gap.
WIDTH, GAP, LENGTH, SQUARE, SPACE = 1.0, 6.0, 20.0, 2.0, 1.2


def _write(path: Path, case: str) -> int:
    """The two wires, pinned a and b, with the squares between them on the
    PDK's m1 fill layer (`floating`), as m1 joined to a pin g (`grounded`),
    or none; returns how many squares."""
    layers = {layer.name: layer for layer in PDK.descriptor.layout.layers}
    m1 = layers["m1"]
    (fill,) = [
        f.gds for f in PDK.descriptor.verification.fill.layers if f.extracted_as == "m1"
    ]
    top = gdstk.Cell("pair")

    def pin(name: str, x0: float, y0: float, x1: float, y1: float) -> None:
        top.add(gdstk.rectangle((x0, y0), (x1, y1), m1.pin.layer, m1.pin.datatype))
        top.add(
            gdstk.Label(
                name,
                ((x0 + x1) / 2, (y0 + y1) / 2),
                layer=m1.label.layer,
                texttype=m1.label.datatype,
            )
        )

    for name, x in (("a", 0.0), ("b", WIDTH + GAP)):
        top.add(
            gdstk.rectangle((x, 0), (x + WIDTH, LENGTH), m1.gds.layer, m1.gds.datatype)
        )
        pin(name, x, 0, x + WIDTH, 1)
    middle = WIDTH + GAP / 2
    squares = 0
    if case != "none":
        on = (
            (fill.layer, fill.datatype)
            if case == "floating"
            else (m1.gds.layer, m1.gds.datatype)
        )
        y = 1.0
        while y + SQUARE <= LENGTH - 1:
            top.add(
                gdstk.rectangle(
                    (middle - SQUARE / 2, y), (middle + SQUARE / 2, y + SQUARE), *on
                )
            )
            y += SQUARE + SPACE
            squares += 1
        if case == "grounded":
            top.add(
                gdstk.rectangle(
                    (middle - 0.2, 1.0),
                    (middle + 0.2, y - SPACE),
                    m1.gds.layer,
                    m1.gds.datatype,
                )
            )
            pin("g", middle - 0.2, 1.0, middle + 0.2, 1.4)
    library = gdstk.Library(unit=gds_lib.UNIT, precision=gds_lib.PRECISION)
    library.add(top)
    library.write_gds(str(path), timestamp=gds_lib.TIMESTAMP)
    return squares


def _caps(spice: str) -> dict[frozenset[str], float]:
    """The capacitance between each two nets of `spice`, in farads, a net
    as the name before its first dot."""
    found: dict[frozenset[str], float] = {}
    for line in spice.splitlines():
        words = line.split()
        if not words or not words[0].upper().startswith("C"):
            continue
        key = frozenset((words[1].split(".")[0], words[2].split(".")[0]))
        value = cards_lib.number(words[3])
        found[key] = found.get(key, 0.0) + value
    return found


class FillExtractionTest(unittest.TestCase):
    def extract(self, case: str) -> tuple[str, int]:
        with tempfile.TemporaryDirectory() as directory:
            gds = Path(directory) / "pair.gds"
            squares = _write(gds, case)
            netlist = extraction_check.extract_parasitics(
                MAGIC, PDK, gds, Path(directory) / "pex"
            )
            return extraction_testing.text_of(netlist), squares

    def test_floating_fill(self) -> None:
        none, _ = self.extract("none")
        floating, squares = self.extract("floating")
        grounded, _ = self.extract("grounded")
        self.assertEqual(extracted_marks.own_fill(none), extracted_marks.OwnFill(0, 0))
        self.assertEqual(
            extracted_marks.own_fill(floating), extracted_marks.OwnFill(squares, 0)
        )
        # Nothing but the wires and the substrate is left of the squares.
        nets = {n for pair in _caps(floating) for n in pair}
        self.assertEqual(len(nets), 3)
        self.assertLessEqual({"a", "b"}, nets)
        ab = frozenset(("a", "b"))
        left = _caps(grounded)
        to_a, to_b = left[frozenset(("a", "g"))], left[frozenset(("b", "g"))]
        coupled = _caps(floating)[ab]
        self.assertGreater(coupled, left[ab])
        self.assertLess(coupled, left[ab] + to_a * to_b / (to_a + to_b))
        # And the squares change what the wires couple: they are in the
        # netlist, as the field puts them.
        self.assertNotAlmostEqual(
            coupled, _caps(none)[ab], delta=0.05 * _caps(none)[ab]
        )


if __name__ == "__main__":
    unittest.main(argv=sys.argv[:1])
