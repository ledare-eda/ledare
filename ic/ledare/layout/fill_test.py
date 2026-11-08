"""Tests fill.py on a PDK, with its own generator: a block's fill stands
inside its ring and gets the PDK's marks over its box; a layer that it
leaves open gets neither; a mirrored fill is its own image across the axis,
and across the middle row too where the drawing is its own image top to
bottom; and a parent's fill keeps out of the blocks that it places, whose
stripped marks are gone.

Usage: fill_test.py <pdk> <klayout rlocation> <magic rlocation>
"""

from __future__ import annotations

import sys
import tempfile
import unittest
from pathlib import Path

import gdstk
from python.runfiles import runfiles

from ic.ledare.layout import fill
from ic.ledare.layout import gds as gds_lib
from ic.ledare.pdk import pdk as pdk_lib

PDK = pdk_lib.load(sys.argv[1])
_files = runfiles.Create()
assert _files is not None
_tools = [_files.Rlocation(path) for path in sys.argv[2:4]]
assert all(_tools)
TOOLS = fill.Tools(klayout=Path(str(_tools[0])), magic=Path(str(_tools[1])))
SPEC = PDK.descriptor.verification.fill
LAYERS = {layer.name: layer for layer in PDK.descriptor.layout.layers}
# The block's box, in um: 80 wide about the axis, 60 tall.
BOX = (-40.0, 0.0, 40.0, 60.0)
# A wire on m1 left of the axis alone, and one on m2 below the middle row
# alone.
LEFT = (-30.0, 20.0, -20.0, 22.0)
LOW = (5.0, 10.0, 25.0, 12.0)


def _block(name: str, box: tuple[float, float, float, float] = BOX) -> gdstk.Cell:
    """The block: m1 at the corners of its box, `box`, LEFT on m1 and LOW
    on m2."""
    m1, m2 = LAYERS["m1"].gds, LAYERS["m2"].gds
    cell = gdstk.Cell(name)
    x0, y0, x1, y1 = box
    for x, y in ((x0, y0), (x0, y1 - 1), (x1 - 1, y0), (x1 - 1, y1 - 1)):
        cell.add(gdstk.rectangle((x, y), (x + 1, y + 1), m1.layer, m1.datatype))
    cell.add(gdstk.rectangle(LEFT[:2], LEFT[2:], m1.layer, m1.datatype))
    cell.add(gdstk.rectangle(LOW[:2], LOW[2:], m2.layer, m2.datatype))
    return cell


Key = tuple[int, int, tuple[tuple[int, int], ...]]


def _squares(cell: gdstk.Cell) -> set[Key]:
    """The fill squares of `cell`, as their layers and corners in nm."""
    layers = {(f.gds.layer, f.gds.datatype) for f in SPEC.layers}
    found: set[Key] = set()
    for polygon in cell.polygons:
        if (polygon.layer, polygon.datatype) in layers:
            (x0, y0), (x1, y1) = polygon.bounding_box()
            corners = (
                (round(x0 * 1000), round(y0 * 1000)),
                (round(x1 * 1000), round(y1 * 1000)),
            )
            found.add((polygon.layer, polygon.datatype, corners))
    return found


def _image(key: Key, *, x: bool, y: bool) -> Key:
    layer, datatype, ((x0, y0), (x1, y1)) = key
    middle = round((BOX[1] + BOX[3]) * 1000)
    if x:
        x0, x1 = -x1, -x0
    if y:
        y0, y1 = middle - y1, middle - y0
    return (layer, datatype, ((x0, y0), (x1, y1)))


def _filled(top: gdstk.Cell, planned: dict[str, fill.Plan]) -> gdstk.Library:
    with tempfile.TemporaryDirectory() as directory:
        drawn, out = Path(directory) / "drawn.gds", Path(directory) / "out.gds"
        library = gdstk.Library(unit=gds_lib.UNIT, precision=gds_lib.PRECISION)
        library.add(top, *top.dependencies(True))
        library.write_gds(str(drawn), timestamp=gds_lib.TIMESTAMP)
        fill.fill(drawn, out, PDK, TOOLS, planned, Path(directory) / "work")
        return gdstk.read_gds(str(out), unit=gds_lib.UNIT)


def _holder(library: gdstk.Library, name: str) -> gdstk.Cell:
    (cell,) = [c for c in library.cells if c.name == name + fill.SUFFIX]
    assert isinstance(cell, gdstk.Cell)
    return cell


class FillTest(unittest.TestCase):
    def test_inside_its_ring_and_marked(self) -> None:
        holder = _holder(_filled(_block("blk"), {"blk": fill.Plan()}), "blk")
        squares = _squares(holder)
        self.assertTrue(squares)
        edges = {(f.gds.layer, f.gds.datatype): f.edge_nm for f in SPEC.layers}
        x0, y0, x1, y1 = (round(v * 1000) for v in BOX)
        for layer, datatype, ((sx0, sy0), (sx1, sy1)) in squares:
            edge = edges[(layer, datatype)]
            self.assertTrue(
                x0 + edge <= sx0
                and sx1 <= x1 - edge
                and y0 + edge <= sy0
                and sy1 <= y1 - edge,
                f"{layer}/{datatype} square at ({sx0}, {sy0}) is within its ring",
            )
        marks = {
            (p.layer, p.datatype)
            for p in holder.polygons
            if tuple(p.bounding_box()[0]) + tuple(p.bounding_box()[1]) == BOX
        }
        self.assertEqual(marks, {(m.gds.layer, m.gds.datatype) for m in SPEC.marks})

    def test_open_layers(self) -> None:
        """A layer left open gets no squares, and its marks none either;
        the others theirs."""
        holder = _holder(
            _filled(_block("blk"), {"blk": fill.Plan(open=frozenset({"m3"}))}), "blk"
        )
        (m3,) = [f.gds for f in SPEC.layers if f.layer == "m3"]
        on = {(layer, datatype) for layer, datatype, _ in _squares(holder)}
        self.assertNotIn((m3.layer, m3.datatype), on)
        self.assertTrue(on)
        marked = {(p.layer, p.datatype) for p in holder.polygons}
        for mark in SPEC.marks:
            with self.subTest(mark=mark.name):
                self.assertEqual(
                    (mark.gds.layer, mark.gds.datatype) in marked,
                    "m3" not in mark.keeps,
                )

    def test_mirrored(self) -> None:
        """The fill is its own image across the axis, and none of it
        stands on LEFT's image; across the middle row too where the plan
        says, none of it on LOW's image either."""
        for across_middle in (False, True):
            with self.subTest(across_middle=across_middle):
                plan = fill.Plan(mirrored=True, across_middle=across_middle)
                squares = _squares(
                    _holder(_filled(_block("blk"), {"blk": plan}), "blk")
                )
                self.assertTrue(squares)
                self.assertEqual({_image(k, x=True, y=False) for k in squares}, squares)
                if across_middle:
                    self.assertEqual(
                        {_image(k, x=False, y=True) for k in squares}, squares
                    )
                m1, m2 = LAYERS["m1"].gds, LAYERS["m2"].gds
                images = [
                    ((m1.layer, m1.datatype), (-LEFT[2], LEFT[1], -LEFT[0], LEFT[3]))
                ]
                if across_middle:
                    middle = BOX[1] + BOX[3]
                    images.append(
                        (
                            (m2.layer, m2.datatype),
                            (LOW[0], middle - LOW[3], LOW[2], middle - LOW[1]),
                        )
                    )
                filled_as = {
                    (f.gds.layer, f.gds.datatype): LAYERS[f.layer].gds
                    for f in SPEC.layers
                }
                for drawn, (ix0, iy0, ix1, iy1) in images:
                    for layer, datatype, ((sx0, sy0), (sx1, sy1)) in squares:
                        on = filled_as[(layer, datatype)]
                        if (on.layer, on.datatype) != drawn:
                            continue
                        self.assertFalse(
                            sx0 < ix1 * 1000
                            and ix0 * 1000 < sx1
                            and sy0 < iy1 * 1000
                            and iy0 * 1000 < sy1,
                            f"a square at ({sx0}, {sy0}) stands on an image",
                        )

    def test_mirrored_off_centre(self) -> None:
        """A box that reaches further right of the axis than left, by more
        than the generator's frame, as the Miller OTA's does: the images
        of what stands right of the axis reach past the box's left edge,
        and no square stands outside the box."""
        box = (-40.0, 0.0, 120.0, 60.0)
        plan = fill.Plan(mirrored=True)
        holder = _holder(_filled(_block("blk", box), {"blk": plan}), "blk")
        squares = _squares(holder)
        self.assertTrue(squares)
        x0, y0, x1, y1 = (round(v * 1000) for v in box)
        for _, _, ((sx0, sy0), (sx1, sy1)) in squares:
            self.assertTrue(
                x0 <= sx0 and sx1 <= x1 and y0 <= sy0 and sy1 <= y1,
                f"a square at ({sx0}, {sy0}) stands outside the box",
            )

    def test_a_parent(self) -> None:
        """A parent's own fill keeps out of the blocks that it places, on
        every layer that they mark, and their stripped marks are gone, the
        parent's kept."""
        blk = _block("blk")
        top = gdstk.Cell("top")
        top.add(gdstk.Reference(blk, (-45, 0)), gdstk.Reference(blk, (45, 0)))
        m3 = LAYERS["m3"].gds
        top.add(gdstk.rectangle((-90, -40), (90, -39), m3.layer, m3.datatype))
        library = _filled(top, {"blk": fill.Plan(), "top": fill.Plan()})
        own = _squares(_holder(library, "top"))
        self.assertTrue(own)
        for _, _, ((sx0, sy0), (sx1, sy1)) in own:
            for dx in (-45000, 45000):
                x0, y0, x1, y1 = (round(v * 1000) for v in BOX)
                self.assertFalse(
                    sx0 < x1 + dx and x0 + dx < sx1 and sy0 < y1 and y0 < sy1,
                    f"the parent's square at ({sx0}, {sy0}) stands in a block",
                )
        stripped = {(m.gds.layer, m.gds.datatype) for m in SPEC.marks if m.stripped}
        child = {(p.layer, p.datatype) for p in _holder(library, "blk").polygons}
        parent = {(p.layer, p.datatype) for p in _holder(library, "top").polygons}
        self.assertFalse(child & stripped)
        self.assertLessEqual(stripped, parent)


if __name__ == "__main__":
    unittest.main(argv=sys.argv[:1])
