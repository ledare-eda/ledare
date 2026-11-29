# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What `cut_paired`'s build drew, on each PDK, holds of symmetry across a
cut (proposals/done/stick_hierarchy.md, "Symmetry across a cut"):

- each subcell, as its own chain drew it, before the flatten: its row of
  transistors mirrored about its x = 0, its active centred there; its pins
  at the cut images, each of outn's of one of outp's and vss's two pins
  distinct and each other's images; its one pin of a net on the axis, clk
  or bias, centred 5 nm right of it, where the lowering stands a join with
  a column paired with itself on both PDKs today (held here, so that a
  change shows);
- each subcell stands with that axis on the block's, the axis of its
  diagram's first frame and its fill's: its scope placed at x = 0, the
  record of its rows there in its frame centred on it;
- the block's own statement lists the pins of nets on the axis that it
  passes through, clk's and bias's, which have no image, and no other;
- the flat cell's pins are the block's alone: its own columns' of vss,
  outn and outp, beside the subcells, each the image of another of its
  pins, and those that it passes through, on the subcells' metal: inp's
  and inn's images, clk's and bias's as the subcells drew them; none of a
  subcell's own pins, which the flatten drops;
- the block's schematic asks for its whole circuit's capacitances and
  resistances alike, and its symmetry test compares the block's own wires
  between the subcells' pins as any wire: the resistance on outn between
  M1's drain and M3's, through the block's tracks and columns, and from
  each drain to the block's pin of outn, and capacitances across the cut;
  and no pin of a net on the axis, vss, clk or bias;
- its one fill is mirrored about that axis, over the band that its box
  spans on both sides: every square there has its image, where the PDK's
  fill draws any (sky130A's; gf180mcuD's draws none in a cell so small, its
  marks over the box alone).
"""

from __future__ import annotations

import argparse
import sys
import unittest
from collections import Counter
from pathlib import Path

import gdstk
from python.runfiles import runfiles

from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2
from ledare.layout.fill import fill_cells
from ledare.signoff.symmetry import symmetry_report_pb2

ARGUMENTS = argparse.Namespace()

# The images of the block's nets, and the nets on its axis.
_IMAGES = {"outn": "outp", "outp": "outn", "inp": "inn", "inn": "inp"}
_ON_AXIS = ("vss", "clk", "bias")

# Each subcell's pins, by net, as its own chain drew them, and its one net
# on the axis with a single pin.
_SUBCELL_PINS = {
    "load": ({"vss": 2, "outn": 1, "outp": 1, "bias": 1}, "bias"),
    "pair": ({"vss": 2, "outn": 1, "outp": 1, "inp": 1, "inn": 1, "clk": 1}, "clk"),
}

# x0 + x1 of a single pin of a net on the axis: its centre 5 nm right of
# the axis, where the lowering stands the two-cut via stack of a join with
# a column that a statement pairs with itself, and the column, on both
# PDKs today (reported with Q8; decisions/routing.md, "A point that is its
# own image is held on the axis."). Held, so that a change shows.
_AXIS_PIN_OFFSET = 10

# A rectangle in nm: x0, y0, x1, y1.
_Box = tuple[int, int, int, int]


def _file(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None:
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def _built(pdk: str, suffix: str) -> Path:
    """The file or directory of `cut_paired_<pdk>_stick` that ends with
    `cut_paired_<pdk>_stick<suffix>`."""
    wanted = f"cut_paired_{pdk}_stick{suffix}"
    found = [p for p in ARGUMENTS.stick if p.endswith(wanted)]
    if len(found) != 1:
        raise FileNotFoundError(f"{wanted}: {found}")
    return _file(found[0])


def _mirrored(box: _Box) -> _Box:
    x0, y0, x1, y1 = box
    return (-x1, y0, -x0, y1)


def _within(inner: _Box, outer: _Box) -> bool:
    return (
        outer[0] <= inner[0]
        and outer[1] <= inner[1]
        and inner[2] <= outer[2]
        and inner[3] <= outer[3]
    )


def _rect(rect: cell_pb2.Rect) -> _Box:
    return (rect.x0, rect.y0, rect.x1, rect.y1)


def _top(library: cell_pb2.Library) -> cell_pb2.Cell:
    (top,) = [c for c in library.cells if c.name == library.top]
    return top


class CutPairedTest(unittest.TestCase):
    def _cell(self, pdk: str) -> cell_pb2.Cell:
        return _top(
            cell_pb2.Library.FromString(_file(ARGUMENTS.cells[pdk]).read_bytes())
        )

    def _subcell(self, pdk: str, name: str) -> cell_pb2.Cell:
        path = _built(pdk, "_level_1_cells") / name / "cells.binpb"
        return _top(cell_pb2.Library.FromString(path.read_bytes()))

    def _assert_rows_on_the_axis(self, rows: list[cell_pb2.TransistorRow]) -> None:
        self.assertTrue(rows)
        for row in rows:
            self.assertTrue(row.symmetric)
            self.assertEqual(row.active.x0, -row.active.x1, _rect(row.active))

    def test_each_subcell_draws_its_pair_and_its_pins_about_its_axis(self) -> None:
        for pdk in ARGUMENTS.pdks:
            for name, (counts, alone) in _SUBCELL_PINS.items():
                with self.subTest(pdk=pdk, subcell=name):
                    geometry = self._subcell(pdk, name).geometry
                    self._assert_rows_on_the_axis(list(geometry.transistor_rows))
                    pins = [(p.net, p.layer, _rect(p.rect)) for p in geometry.pins]
                    self.assertEqual(
                        Counter(net for net, _, _ in pins), Counter(counts)
                    )
                    for net, layer, rect in pins:
                        if net in _IMAGES:
                            self.assertIn((_IMAGES[net], layer, _mirrored(rect)), pins)
                        elif net == "vss":
                            self.assertNotEqual(_mirrored(rect), rect)
                            self.assertIn((net, layer, _mirrored(rect)), pins)
                        else:
                            self.assertEqual(net, alone)
                            self.assertEqual(rect[0] + rect[2], _AXIS_PIN_OFFSET, rect)

    def test_each_subcell_stands_with_its_axis_on_the_blocks(self) -> None:
        for pdk in ARGUMENTS.pdks:
            with self.subTest(pdk=pdk):
                geometry = self._cell(pdk).geometry
                self.assertEqual(
                    sorted(
                        (s.path, s.x, s.rotation, s.mirror) for s in geometry.subcells
                    ),
                    [("load", 0, 0, False), ("pair", 0, 0, False)],
                )
                for scope in geometry.subcells:
                    self._assert_rows_on_the_axis(list(scope.transistor_rows))

    def test_the_blocks_statement_lists_its_pins_on_the_axis(self) -> None:
        for pdk in ARGUMENTS.pdks:
            with self.subTest(pdk=pdk):
                text = _built(pdk, "_expanded.txt").read_text()
                pins: list[str] = []
                for line in text.split("unpaired pins:\n", 1)[1].splitlines():
                    if not line.startswith("  "):
                        break
                    pins.append(line.split()[0])
                self.assertEqual(pins, ["loads.load.bias", "inputs.pair.clk"])

    def test_the_pins_are_the_blocks_alone(self) -> None:
        for pdk in ARGUMENTS.pdks:
            with self.subTest(pdk=pdk):
                geometry = self._cell(pdk).geometry
                # Each subcell's box where it stands: neither is turned or
                # mirrored.
                boxes = [
                    (s.box.x0 + s.x, s.box.y0 + s.y, s.box.x1 + s.x, s.box.y1 + s.y)
                    for s in geometry.subcells
                ]
                pins = [(p.net, p.layer, _rect(p.rect)) for p in geometry.pins]
                # The block's own: two columns of vss and one of each of
                # outn and outp; and one pin of each net that it passes
                # through, of a subcell's pins' metal. A subcell pinned
                # vss twice and outn and outp once each.
                self.assertEqual(
                    Counter(net for net, _, _ in pins),
                    Counter(
                        {
                            "vss": 2,
                            "outn": 1,
                            "outp": 1,
                            "inp": 1,
                            "inn": 1,
                            "clk": 1,
                            "bias": 1,
                        }
                    ),
                )
                for net, layer, rect in pins:
                    inside = any(_within(rect, box) for box in boxes)
                    self.assertEqual(
                        inside,
                        net in ("inp", "inn", "clk", "bias"),
                        f"{net}'s pin on {layer} at {rect}",
                    )
                    if net in _IMAGES:
                        self.assertIn((_IMAGES[net], layer, _mirrored(rect)), pins)
                    elif net == "vss":
                        self.assertNotEqual(_mirrored(rect), rect)
                        self.assertIn((net, layer, _mirrored(rect)), pins)
                    else:
                        # Across the axis, its centre where the subcell
                        # drew it.
                        self.assertLess(rect[0], 0, f"{net}'s pin")
                        self.assertGreater(rect[2], 0, f"{net}'s pin")
                        self.assertEqual(
                            rect[0] + rect[2], _AXIS_PIN_OFFSET, f"{net}'s pin"
                        )

    def test_the_symmetry_test_compares_the_blocks_wires_across_the_cut(self) -> None:
        for pdk in ARGUMENTS.pdks:
            with self.subTest(pdk=pdk):
                package = circuit_pb2.Package.FromString(
                    _file(ARGUMENTS.circuit[pdk]).read_bytes()
                )
                (module,) = [m for m in package.modules if m.name == package.top]
                asked = [
                    i.mirror_parasitics
                    for i in module.netlist.intents
                    if i.HasField("mirror_parasitics")
                ]
                # The whole circuit's capacitances and resistances, of no
                # nets alone and excluding none.
                self.assertEqual(
                    [
                        (
                            a.capacitance,
                            a.resistance,
                            list(a.nets),
                            len(a.exclude_capacitances),
                        )
                        for a in asked
                    ],
                    [(True, True, [], 0)],
                )
                report = symmetry_report_pb2.SymmetryReport.FromString(
                    _file(ARGUMENTS.symmetry[pdk]).read_bytes()
                )
                self.assertTrue(report.symmetric)
                compared = {(c.quantity, c.mirror) for c in report.comparisons}
                either = {q for pair in compared for q in pair}
                for quantity in (
                    "resistance on outn between M1.d and M3.d",
                    "resistance on outp between M2.d and M4.d",
                    "resistance on outn between M1.d and the pin",
                    "resistance on outn between M3.d and the pin",
                ):
                    self.assertIn(quantity, either)
                # Capacitances of nets that cross the cut, compared with
                # their images'.
                for pair in (
                    (
                        "capacitance between outn and vss",
                        "capacitance between outp and vss",
                    ),
                    (
                        "capacitance between bias and outn",
                        "capacitance between bias and outp",
                    ),
                    (
                        "capacitance between clk and inn",
                        "capacitance between clk and inp",
                    ),
                ):
                    self.assertTrue(pair in compared or pair[::-1] in compared, pair)
                for net in _ON_AXIS:
                    self.assertFalse(
                        [
                            q
                            for q in either
                            if q.startswith(f"resistance on {net} ") and "the pin" in q
                        ],
                        f"{net}'s pin, on the axis, compared",
                    )

    def test_the_fill_is_mirrored_about_the_axis(self) -> None:
        for pdk in ARGUMENTS.pdks:
            with self.subTest(pdk=pdk):
                library = gdstk.read_gds(str(_file(ARGUMENTS.gds[pdk])), unit=1e-9)
                (fill,) = [
                    c
                    for c in library.cells
                    if isinstance(c, gdstk.Cell) and c.name.endswith(fill_cells.SUFFIX)
                ]
                box = self._cell(pdk).geometry
                x0 = min(s.rect.x0 for s in box.shapes)
                x1 = max(s.rect.x1 for s in box.shapes)
                half = min(-x0, x1)
                squares: set[tuple[int, int, _Box]] = set()
                for polygon in fill.polygons:
                    (a, b) = polygon.bounding_box()
                    rect = (round(a[0]), round(a[1]), round(b[0]), round(b[1]))
                    # The marks over the box, which keep a chip's fill off
                    # it, as wide as the box: no square of the fill's.
                    if rect[0] <= x0 and x1 <= rect[2]:
                        continue
                    squares.add((polygon.layer, polygon.datatype, rect))
                banded = [s for s in squares if -half <= s[2][0] and s[2][2] <= half]
                # gf180mcuD's fill draws no square in a cell so small, its
                # marks alone, so nothing there is held to its image;
                # sky130A's draws some within the band, which must be there
                # for the images to be checked at all.
                if pdk == "sky130A":
                    self.assertTrue(
                        banded, f"no fill within the band: {sorted(squares)}"
                    )
                else:
                    self.assertEqual(bool(banded), bool(squares), sorted(squares))
                for layer, datatype, rect in banded:
                    self.assertIn((layer, datatype, _mirrored(rect)), squares)


def _pairs(values: list[str]) -> dict[str, str]:
    return dict(value.split("|", 1) for value in values)


def _main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument(
        "--cells", action="append", default=[], help="<pdk>|<cells.binpb>"
    )
    parser.add_argument("--gds", action="append", default=[], help="<pdk>|<filled GDS>")
    parser.add_argument(
        "--symmetry", action="append", default=[], help="<pdk>|<symmetry report>"
    )
    parser.add_argument(
        "--circuit", action="append", default=[], help="<pdk>|<schematic circuit>"
    )
    parser.add_argument(
        "--stick", nargs="+", default=[], help="the files of cut_paired_<pdk>_stick"
    )
    global ARGUMENTS
    ARGUMENTS, rest = parser.parse_known_args()
    ARGUMENTS.cells = _pairs(ARGUMENTS.cells)
    ARGUMENTS.gds = _pairs(ARGUMENTS.gds)
    ARGUMENTS.symmetry = _pairs(ARGUMENTS.symmetry)
    ARGUMENTS.circuit = _pairs(ARGUMENTS.circuit)
    ARGUMENTS.pdks = sorted(ARGUMENTS.cells)
    unittest.main(argv=[sys.argv[0], *rest])


if __name__ == "__main__":
    _main()
