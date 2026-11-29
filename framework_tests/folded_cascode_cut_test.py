# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What the build drew of `folded_cascode_cut`, the folded cascode's diagram
cut into two subcells (folded_cascode_cut.stk), holds of the cut, on
gf180mcuD, where the flat cell's golden can't see it, as the flatten drops
the subcells' own pins:

- each subcell stands with its axis on the block's: its scope placed at
  x = 0, neither turned nor mirrored, the load above the fold, and its
  rows' records there centred on it;
- each subcell, as its own chain drew it, before the flatten, pins each net
  that crosses its cut on m3, at pins that reach the cut and that are mirror
  images, x's of out's and each of the others' of its own, the nets on the
  axis at two;
- each of those pins is reached by its join, a via3 of the block's own on
  the pin's net within the pin, where it stands in the block;
- the flat cell's pins are the block's nine straps on m4 over its height,
  each the image of another but out's, whose image is x's strap, no port;
- its symmetry test finds one parasitic that differs from its image's, bp's
  coupling to inn against inp, which its own solve of the input crossing
  makes (the BUILD's `known_violations`), and no more of it than it was
  measured at: a change that widened it passes the symmetry test under that
  listing, and fails here;
- its matching report gives each group that the block and a subcell both
  waive, M1/M2 and M3/M4 in the fold and M9/M10 in the load, both drawings'
  shares of the conductors over its gates, the block's m4 straps' and the
  subcell's m3 columns', each beside its own drawing's waiver
  (decisions/verification.md, "A drawing's waiver of a matched group's
  keep-off covers that drawing's conductors alone ...").

    folded_cascode_cut_test --cells=<rlocation> --symmetry=<rlocation>
        --matching=<rlocation> --stick <rlocation>...
"""

from __future__ import annotations

import argparse
import sys
import unittest
from collections import Counter
from pathlib import Path

from python.runfiles import runfiles

from ledare.layout import cell_pb2
from ledare.signoff.matching import matching_report_pb2
from ledare.signoff.symmetry import symmetry_report_pb2

ARGUMENTS = argparse.Namespace()

# The images of the nets under the block's mirrored pairs; the others are
# their own. x is out's image, as the pairs map the mirror's gate to itself
# and its drains to out (folded_cascode.schi).
_IMAGES = {"inn": "inp", "inp": "inn", "x": "out", "out": "x"}

# The groups that the block waives for its m4 straps and a subcell for its
# own m3 columns, each with that subcell.
_WAIVED = {"M1/M2": "nmos_fold", "M3/M4": "nmos_fold", "M9/M10": "pmos_load"}

# Each subcell's pins, by net, as its own chain drew them, and the edge of
# its box that the cut is: the load stands above the fold.
_SUBCELL_PINS = {
    "nmos_fold": (
        {
            "bpc": 2,
            "inn": 1,
            "inp": 1,
            "vss": 2,
            "x": 1,
            "out": 1,
            "vdd": 2,
            "ibias": 2,
        },
        "top",
    ),
    "pmos_load": ({"bpc": 2, "x": 1, "out": 1, "vdd": 2}, "bottom"),
}

# The block's pins: its straps on m4 over its height.
_BLOCK_PINS = {"vdd": 2, "vss": 2, "ibias": 2, "inn": 1, "inp": 1, "out": 1}

# bp's coupling to inn and to inp as its symmetry test compares them, which
# differ by 0.1277 fF as the specimen was made (0.7033 fF against
# 0.5756 fF), as the input crossing's long runs, which are each other's
# images by a half turn, stand 2.685 and 3.245 um above bp's track in
# nmos_fold's own solve, 11.86 um long where the block's are 7.05 um, with
# the crossing's mirrored free ends below them 1.74 um long where the
# block's are 4.33 um: held to that and a margin of 5 %, so that a change
# that moves the crossing toward bp fails.
_BP = ("capacitance between bp and inn", "capacitance between bp and inp")
_BP_MOST = 0.135

# A rectangle in nm: x0, y0, x1, y1.
_Box = tuple[int, int, int, int]


def _file(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None:
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def _built(suffix: str) -> Path:
    """The file or directory of `folded_cascode_cut_gf180mcuD_stick` that
    ends with `folded_cascode_cut_gf180mcuD_stick<suffix>`."""
    wanted = f"folded_cascode_cut_gf180mcuD_stick{suffix}"
    found = [p for p in ARGUMENTS.stick if p.endswith(wanted)]
    if len(found) != 1:
        raise FileNotFoundError(f"{wanted}: {found}")
    return _file(found[0])


def _rect(rect: cell_pb2.Rect) -> _Box:
    return (rect.x0, rect.y0, rect.x1, rect.y1)


def _mirrored(box: _Box) -> _Box:
    x0, y0, x1, y1 = box
    return (-x1, y0, -x0, y1)


def _moved(box: _Box, x: int, y: int) -> _Box:
    return (box[0] + x, box[1] + y, box[2] + x, box[3] + y)


def _within(inner: _Box, outer: _Box) -> bool:
    return (
        outer[0] <= inner[0]
        and outer[1] <= inner[1]
        and inner[2] <= outer[2]
        and inner[3] <= outer[3]
    )


def _top(library: cell_pb2.Library) -> cell_pb2.Cell:
    (top,) = [c for c in library.cells if c.name == library.top]
    return top


class FoldedCascodeCutTest(unittest.TestCase):
    def _cell(self) -> cell_pb2.Cell:
        return _top(cell_pb2.Library.FromString(_file(ARGUMENTS.cells).read_bytes()))

    def _subcell(self, name: str) -> cell_pb2.Cell:
        path = _built("_level_1_cells") / name / "cells.binpb"
        return _top(cell_pb2.Library.FromString(path.read_bytes()))

    def test_each_subcell_stands_with_its_axis_on_the_blocks(self) -> None:
        scopes = {s.path: s for s in self._cell().geometry.subcells}
        self.assertEqual(
            sorted((s.path, s.x, s.rotation, s.mirror) for s in scopes.values()),
            [("nmos_fold", 0, 0, False), ("pmos_load", 0, 0, False)],
        )
        fold, load = scopes["nmos_fold"], scopes["pmos_load"]
        # The load stands above the fold, the two apart by the seam alone.
        self.assertLess(fold.box.y1 + fold.y, load.box.y0 + load.y)
        for scope in scopes.values():
            with self.subTest(subcell=scope.path):
                self.assertTrue(scope.transistor_rows)
                for row in scope.transistor_rows:
                    self.assertTrue(row.symmetric, _rect(row.active))
                    self.assertEqual(row.active.x0, -row.active.x1, _rect(row.active))

    def test_each_subcell_pins_its_cut_at_images(self) -> None:
        # Each subcell's box in its own frame, as its placer records it.
        boxes = {s.path: _rect(s.box) for s in self._cell().geometry.subcells}
        for name, (counts, edge) in _SUBCELL_PINS.items():
            with self.subTest(subcell=name):
                geometry = self._subcell(name).geometry
                pins = [(p.net, p.layer, _rect(p.rect)) for p in geometry.pins]
                self.assertEqual(Counter(net for net, _, _ in pins), Counter(counts))
                # Every pin reaches the cut, its box's edge there.
                cut = boxes[name][3] if edge == "top" else boxes[name][1]
                for _, _, rect in pins:
                    self.assertEqual(rect[3] if edge == "top" else rect[1], cut, rect)
                for net, layer, rect in pins:
                    self.assertEqual(layer, "m3", (net, rect))
                    image = (_IMAGES.get(net, net), layer, _mirrored(rect))
                    self.assertIn(image, pins, (net, rect))
                    if net not in _IMAGES:
                        # A net on the axis has two pins, each the other's
                        # image, neither on the axis.
                        self.assertNotEqual(_mirrored(rect), rect, (net, rect))

    def test_each_subcell_pin_is_reached_by_its_join(self) -> None:
        geometry = self._cell().geometry
        vias = [
            (s.net, _rect(s.rect))
            for s in geometry.shapes
            if s.layer == "via3" and not s.scope
        ]
        scopes = {s.path: s for s in geometry.subcells}
        for name in _SUBCELL_PINS:
            scope = scopes[name]
            for pin in self._subcell(name).geometry.pins:
                with self.subTest(subcell=name, net=pin.net, x0=pin.rect.x0):
                    where = _moved(_rect(pin.rect), scope.x, scope.y)
                    landed = [
                        via
                        for net, via in vias
                        if net == pin.net and _within(via, where)
                    ]
                    self.assertTrue(landed, f"{pin.net}'s pin at {where}")

    def test_the_blocks_pins_are_straps_on_m4_over_its_height(self) -> None:
        geometry = self._cell().geometry
        ys = [s.rect.y0 for s in geometry.shapes] + [s.rect.y1 for s in geometry.shapes]
        bottom, top = min(ys), max(ys)
        pins = [(p.net, p.layer, _rect(p.rect)) for p in geometry.pins]
        self.assertEqual(Counter(net for net, _, _ in pins), Counter(_BLOCK_PINS))
        straps = {
            (s.net, _rect(s.rect))
            for s in geometry.shapes
            if s.layer == "m4" and not s.scope
        }
        for net, layer, rect in pins:
            with self.subTest(net=net, x0=rect[0]):
                self.assertEqual((layer, rect[1], rect[3]), ("m4", bottom, top))
                if net == "out":
                    # Its image is x's strap, as tall, which is no port.
                    self.assertIn(("x", _mirrored(rect)), straps)
                else:
                    image = (_IMAGES.get(net, net), layer, _mirrored(rect))
                    self.assertIn(image, pins)

    def test_bp_alone_differs_from_its_image_and_no_more_than_measured(self) -> None:
        report = symmetry_report_pb2.SymmetryReport.FromString(
            _file(ARGUMENTS.symmetry).read_bytes()
        )
        (mismatch,) = report.mismatches
        self.assertEqual((mismatch.quantity, mismatch.mirror), _BP)
        self.assertEqual(mismatch.unit, "fF")
        self.assertLessEqual(abs(mismatch.value - mismatch.mirror_value), _BP_MOST)

    def test_each_drawings_crossings_are_under_its_own_waiver(self) -> None:
        report = matching_report_pb2.MatchingReport.FromString(
            _file(ARGUMENTS.matching).read_bytes()
        )
        groups = {g.name: g for g in report.groups}
        for name, subcell in _WAIVED.items():
            with self.subTest(group=name):
                group = groups[name]
                self.assertEqual([w.drawing for w in group.waivers], ["", subcell])
                (rule,) = (
                    r for r in group.rules if r.rule == "no unrelated conductors"
                )
                shares = {c.drawing: c.percent for c in rule.crossings}
                self.assertEqual(sorted(shares), ["", subcell])
                self.assertTrue(all(share > 0 for share in shares.values()))


def _main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--cells", required=True, help="the cells that the build drew")
    parser.add_argument("--symmetry", required=True, help="its symmetry report")
    parser.add_argument("--matching", required=True, help="its matching report")
    parser.add_argument(
        "--stick", nargs="+", default=[], help="the files of its stick outputs"
    )
    global ARGUMENTS
    ARGUMENTS, rest = parser.parse_known_args()
    unittest.main(argv=[sys.argv[0], *rest])


if __name__ == "__main__":
    _main()
