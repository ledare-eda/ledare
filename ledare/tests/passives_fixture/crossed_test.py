# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests that a parent's wire through a placed block's interior takes the
block's fill out from under it, on `crossed` as the build drew, filled,
signed off and extracted it: X1's fill, which t's wire on m5 crosses to
X1's pin of b, holds fewer squares on m5 than X2's, which holds rc's whole
fill; the sign-off report lists X1's; and the extracted netlist holds the
wire on t. And that
each square left out has to be: on gf180mcuD, one put back beside the wire,
nearer than DM5.3's 2 um, breaks DRC; on each process, one put back on the
wire is refused by the extraction, which would else join it to t.

Usage: crossed_test.py --pdk=<pdk> --magic=<rlocation> --gds=<rlocation>
    --fill_removed=<rlocation> --signoff=<rlocation> --extracted=<rlocation>
"""

from __future__ import annotations

import argparse
import os
import re
import sys
import tempfile
import unittest
from pathlib import Path

import gdstk
from python.runfiles import runfiles

from ledare.layout import extraction_check
from ledare.layout.fill import fill_removed_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.signoff import report_pb2
from ledare.signoff.drc import drc_check

# The wire's metal, as the fill's report names it.
_METAL = "m5"

# gf180mcuD's least space from dummy metal to the circuit's metal (DM.3),
# which DM5.3 checks on m5.
_DM3_NM = 2000


class _Files:
    """The test's files and tools, from its arguments."""

    pdk: str
    magic: Path
    gds: Path
    fill_removed: Path
    signoff: Path
    extracted: Path


def _runfile(path: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    assert located is not None, path
    return Path(located)


# A rectangle's corners in nanometres: x0, y0, x1, y1.
Box = tuple[int, int, int, int]


def _box(polygon: gdstk.Polygon) -> Box:
    (x0, y0), (x1, y1) = polygon.bounding_box()
    return (round(x0), round(y0), round(x1), round(y1))


def _gap(a: Box, b: Box) -> int:
    """How far apart two rectangles are: 0 where they touch or overlap,
    else the larger of their gaps in x and y, as an orthogonal space rule
    measures a square beside a straight wire."""
    dx = max(a[0] - b[2], b[0] - a[2], 0)
    dy = max(a[1] - b[3], b[1] - a[3], 0)
    return max(dx, dy)


class _Placed:
    """crossed's filled GDS, read in nanometres, and where X1's fill
    stands in it: X1's pruned fill cell, the reference that places it,
    and rc's whole fill, the cell that X2's reference places."""

    def __init__(self, gds: Path, removed: fill_removed_pb2.FillRemoved) -> None:
        self.gds = gds
        self.library = gdstk.read_gds(str(gds), unit=1e-9)
        self.cells = {
            cell.name: cell
            for cell in self.library.cells
            if isinstance(cell, gdstk.Cell)
        }
        tops = [t for t in self.library.top_level() if isinstance(t, gdstk.Cell)]
        assert len(tops) == 1, [t.name for t in tops]
        self.top = tops[0]
        placements = {
            "/".join(step.name for step in p.path): p for p in removed.placements
        }
        self.first = placements["X1"]
        self.second = placements["X2"]
        self.pruned = self.cells[self.first.fill_cell]
        self.whole = self.cells[self.second.fill_cell]
        # The top places its fill cell where it stands, and the fill cell
        # places each placement's fill cell at the placement's place and
        # turn.
        fill = self.cells[self.top.name + "_fill"]
        (filled,) = [r for r in self.top.references if r.cell is fill]
        assert tuple(filled.origin) == (0, 0), filled.origin
        assert filled.rotation == 0 and not filled.x_reflection
        references = [r for r in fill.references if r.cell is self.pruned]
        assert len(references) == 1, len(references)
        self.reference = references[0]

    def wire(self, layer: tuple[int, int]) -> list[Box]:
        """The top cell's own shapes on the wire's metal: t's wire and its
        vias' pads."""
        return [_box(p) for p in self.top.polygons if (p.layer, p.datatype) == layer]

    def _placed(self, cell: gdstk.Cell, layer: tuple[int, int]) -> dict[Box, Box]:
        """`cell`'s polygons on `layer`, each by its box in its own frame,
        to its box where X1's reference places it."""
        own = [p for p in cell.polygons if (p.layer, p.datatype) == layer]
        placed = []
        for polygon in own:
            copy = polygon.copy()
            if self.reference.x_reflection:
                copy.mirror((1, 0), (0, 0))
            copy.rotate(self.reference.rotation)
            copy.translate(*self.reference.origin)
            placed.append(copy)
        return {_box(p): _box(q) for p, q in zip(own, placed, strict=True)}

    def left_out(self, layer: tuple[int, int]) -> dict[Box, Box]:
        """The squares of rc's whole fill on `layer` that X1's fill leaves
        out, each by its box in rc's frame, to its box in crossed's."""
        whole = self._placed(self.whole, layer)
        kept = self._placed(self.pruned, layer)
        return {own: placed for own, placed in whole.items() if own not in kept}

    def put_back(self, square: Box, layer: tuple[int, int], path: Path) -> None:
        """Writes to `path` the GDS with `square`, in rc's frame, put back
        into X1's fill on `layer`: a copy read in the file's own units, as
        the extraction refuses a GDS of others."""
        library = gdstk.read_gds(str(self.gds))
        (pruned,) = [c for c in library.cells if c.name == self.pruned.name]
        assert isinstance(pruned, gdstk.Cell)
        # The file's user unit in nanometres: 1000 for a micrometre.
        per = round(library.unit / 1e-9)
        corners = [(x / per, y / per) for x, y in (square[:2], square[2:])]
        pruned.add(gdstk.rectangle(*corners, layer=layer[0], datatype=layer[1]))
        library.write_gds(str(path))


def _drawn_layer(pdk: pdk_lib.Pdk) -> tuple[int, int]:
    """The GDS layer and datatype of the wire's metal on `pdk`."""
    for layer in pdk.descriptor.layout.layers:
        if layer.name == _METAL:
            return (layer.gds.layer, layer.gds.datatype)
    raise AssertionError(f"{pdk.name} has no {_METAL}")


def _fill_layer(pdk: pdk_lib.Pdk) -> tuple[int, int]:
    """The GDS layer and datatype of the wire's metal's fill on `pdk`."""
    for layer in pdk.descriptor.verification.fill.layers:
        if layer.layer == _METAL:
            return (layer.gds.layer, layer.gds.datatype)
    raise AssertionError(f"{pdk.name} has no fill on {_METAL}")


class CrossedTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_lib.load(_Files.pdk)
        self.removed = fill_removed_pb2.FillRemoved.FromString(
            _Files.fill_removed.read_bytes()
        )
        self.placed = _Placed(_Files.gds, self.removed)
        self.drawn = _drawn_layer(self.pdk)
        self.fill = _fill_layer(self.pdk)
        outputs = os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR")
        self.outputs = Path(outputs) if outputs else Path(tempfile.mkdtemp())

    def test_the_two_placements_hold_different_fill(self) -> None:
        first, second = self.placed.first, self.placed.second
        self.assertEqual(first.cell, second.cell)
        self.assertEqual(second.fill_cell, second.cell + "_fill")
        self.assertEqual(list(second.removed), [])
        self.assertNotEqual(first.fill_cell, second.fill_cell)
        counts = {layer.layer: layer.polygons for layer in first.removed}
        self.assertGreater(counts.get(_METAL, 0), 0, counts)
        left_out = self.placed.left_out(self.fill)
        self.assertEqual(len(left_out), counts[_METAL])
        if self.pdk.name == "gf180mcuD":
            # Each square that X1 leaves out is one that the wire would
            # stand on, or within DM.3's space of.
            wire = self.placed.wire(self.drawn)
            for square in left_out.values():
                self.assertLess(min(_gap(square, w) for w in wire), _DM3_NM, square)

    def test_the_sign_off_lists_x1s_squares(self) -> None:
        report = report_pb2.SignoffReport.FromString(_Files.signoff.read_bytes())
        listed = {r.path: r for r in report.removed_fill}
        self.assertEqual(list(listed), ["X1"])
        self.assertEqual(listed["X1"].cell, self.placed.first.cell)
        self.assertEqual(
            {layer.layer: layer.polygons for layer in listed["X1"].layers},
            {layer.layer: layer.polygons for layer in self.placed.first.removed},
        )

    def test_the_extracted_netlist_holds_the_wire_on_t(self) -> None:
        netlist = _Files.extracted.read_text()
        subcircuit = re.search(r"^\.subckt \S+ (.*)$", netlist, re.MULTILINE)
        assert subcircuit is not None, netlist
        self.assertIn("t", subcircuit.group(1).split())
        # The wire's resistance, from t's pin to X1's pin of b, on t, and
        # X1's resistor and capacitor on t at its other end.
        node = re.compile(r"t(?:\.t\d+)?")
        resistances = [
            line.split()[1:3]
            for line in netlist.splitlines()
            if re.match(r"R\d+ ", line)
        ]
        self.assertTrue(
            any(all(node.fullmatch(n) for n in ends) for ends in resistances), netlist
        )
        devices = [
            line.split() for line in netlist.splitlines() if re.match(r"X\d+ ", line)
        ]
        self.assertEqual(
            sum(1 for d in devices if any(node.fullmatch(n) for n in d[1:4])),
            2,
            netlist,
        )

    def test_a_square_put_back_on_the_wire_is_refused_by_the_extraction(self) -> None:
        wire = self.placed.wire(self.drawn)
        on = [
            own
            for own, placed in self.placed.left_out(self.fill).items()
            if min(_gap(placed, w) for w in wire) == 0
        ]
        self.assertTrue(on, "no square that X1 leaves out is on the wire")
        directory = self.outputs / "on"
        directory.mkdir(parents=True)
        gds = directory / "crossed.gds"
        self.placed.put_back(on[0], self.fill, gds)
        with self.assertRaisesRegex(Exception, "touches a"):
            extraction_check.extract_parasitics(
                _Files.magic, self.pdk, gds, directory / "extraction"
            )

    def test_a_square_put_back_beside_the_wire_breaks_dm5_3(self) -> None:
        if self.pdk.name != "gf180mcuD":
            self.skipTest("DM5.3 is gf180mcuD's")
        wire = self.placed.wire(self.drawn)
        beside = [
            own
            for own, placed in self.placed.left_out(self.fill).items()
            if 0 < min(_gap(placed, w) for w in wire) < _DM3_NM
        ]
        self.assertTrue(beside, "no square that X1 leaves out is beside the wire")
        directory = self.outputs / "beside"
        directory.mkdir(parents=True)
        gds = directory / "crossed.gds"
        self.placed.put_back(beside[0], self.fill, gds)
        report = drc_check.drc_report(self.pdk, gds, directory / "drc")
        broken = {rule.name: rule.violations for rule in report.rules}
        self.assertEqual(broken, {"DM5.3": 1}, report)


def main() -> None:
    parser = argparse.ArgumentParser()
    for flag in (
        "--pdk",
        "--magic",
        "--gds",
        "--fill_removed",
        "--signoff",
        "--extracted",
    ):
        parser.add_argument(flag, required=True)
    args, rest = parser.parse_known_args()
    _Files.pdk = args.pdk
    _Files.magic = _runfile(args.magic)
    _Files.gds = _runfile(args.gds)
    _Files.fill_removed = _runfile(args.fill_removed)
    _Files.signoff = _runfile(args.signoff)
    _Files.extracted = _runfile(args.extracted)
    unittest.main(argv=[sys.argv[0], *rest])


if __name__ == "__main__":
    main()
