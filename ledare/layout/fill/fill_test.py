"""Tests the fill's program (fill.rs, fill_main.rs) on a PDK, with its own
generator, run as the layout's fill action runs it (fill_testing.py): a
block's fill stands inside its ring and gets the PDK's marks over its box;
a layer that it leaves open gets neither; a mirrored fill is its own image
across the axis, and across the middle row too where the drawing is its own
image top to bottom; a mirrored fill keeps each boundary that it measures
from either side (`FillLayer.boundaries`) where the boundary's image would
hide it, and fills as before where the drawing is its own image, in two
shapes or one; and a parent's fill keeps out of the blocks that it places,
whose stripped marks are gone.

Usage: fill_test.py <pdk> <klayout rlocation> <magic rlocation>
"""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

import gdstk
from python.runfiles import runfiles

from ledare.layout.fill import fill_cells, fill_testing
from ledare.layout.fill.fill_testing import Plan
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import pdk_pb2

PDK = pdk_lib.load(sys.argv[1])
_files = runfiles.Create()
assert _files is not None
_tools = [_files.Rlocation(path) for path in sys.argv[2:4]]
assert all(_tools)
KLAYOUT, MAGIC = Path(str(_tools[0])), Path(str(_tools[1]))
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


def _filled(top: gdstk.Cell, planned: dict[str, Plan]) -> gdstk.Library:
    """`top` filled by the fill's program, as `planned` says."""
    return fill_testing.filled(top, planned, PDK.name, KLAYOUT, MAGIC)


def _holder(library: gdstk.Library, name: str) -> gdstk.Cell:
    (cell,) = [c for c in library.cells if c.name == name + fill_cells.SUFFIX]
    assert isinstance(cell, gdstk.Cell)
    return cell


# The box of the boundaries' fixtures, in um: room for every fill layer
# inside its ring, gf180mcuD's dummy poly2 inside its 29.7 um, about the
# rectangles that the tests draw; its middle row at y = 70.
BOUNDARY_BOX = (-90.0, 0.0, 90.0, 140.0)

# A square's corners, in nm, as `Key` holds them.
Corners = tuple[tuple[int, int], ...]


def _nm(box: tuple[float, float, float, float]) -> tuple[int, int, int, int]:
    """`box`, in um, in nm."""
    x0, y0, x1, y1 = (round(v * 1000) for v in box)
    return (x0, y0, x1, y1)


def _to_boundary(corners: Corners, rect: tuple[int, int, int, int]) -> tuple[int, bool]:
    """How far a square, `corners`, stands from the boundary of `rect`, in
    nm, as a generator's sizing measures it, and whether inside it; 0 where
    it crosses it."""
    (sx0, sy0), (sx1, sy1) = corners[0], corners[-1]
    x0, y0, x1, y1 = rect
    if x0 <= sx0 and sx1 <= x1 and y0 <= sy0 and sy1 <= y1:
        return min(sx0 - x0, x1 - sx1, sy0 - y0, y1 - sy1), True
    return max(x0 - sx1, sx0 - x1, y0 - sy1, sy0 - y1, 0), False


def _boundary_fill(
    boundary: pdk_pb2.FillBoundary,
    rects: list[tuple[float, float, float, float]],
    plan: Plan,
) -> dict[tuple[int, int], set[Corners]]:
    """The fill of a block in BOUNDARY_BOX that draws `rects` on
    `boundary`'s layer, as `plan` fills it, by each fill layer."""
    blk = _block("blk", BOUNDARY_BOX)
    for rect in rects:
        blk.add(
            gdstk.rectangle(
                rect[:2], rect[2:], boundary.gds.layer, boundary.gds.datatype
            )
        )
    found: dict[tuple[int, int], set[Corners]] = {}
    for layer, datatype, corners in _squares(
        _holder(_filled(blk, {"blk": plan}), "blk")
    ):
        found.setdefault((layer, datatype), set()).add(corners)
    return found


class FillTest(unittest.TestCase):
    def test_inside_its_ring_and_marked(self) -> None:
        holder = _holder(_filled(_block("blk"), {"blk": Plan()}), "blk")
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
            _filled(_block("blk"), {"blk": Plan(open=frozenset({"m3"}))}), "blk"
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
                plan = Plan(mirrored=True, across_middle=across_middle)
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
        plan = Plan(mirrored=True)
        holder = _holder(_filled(_block("blk", box), {"blk": plan}), "blk")
        squares = _squares(holder)
        self.assertTrue(squares)
        x0, y0, x1, y1 = (round(v * 1000) for v in box)
        for _, _, ((sx0, sy0), (sx1, sy1)) in squares:
            self.assertTrue(
                x0 <= sx0 and sx1 <= x1 and y0 <= sy0 and sy1 <= y1,
                f"a square at ({sx0}, {sy0}) stands outside the box",
            )

    def test_a_hidden_boundary(self) -> None:
        """A layer whose boundary a fill keeps from on either side, drawn
        across the axis and not its own image there, so that its image
        across the axis takes its boundary left of the axis inside it: no
        square nearer to that boundary than the fill keeps, mirrored or not,
        as the generator keeps it; some square near it; and, mirrored, every
        square of the fill without the layer that stands clear of its
        boundary and of its image's, which the fill keeps."""
        crossing = (-10.0, 50.0, 40.0, 90.0)
        image = (-40.0, 50.0, 10.0, 90.0)
        drawn = _nm(crossing)
        boundaries = [(f, b) for f in SPEC.layers for b in f.boundaries]
        self.assertTrue(boundaries or not SPEC.mirrored)
        for layer, boundary in boundaries:
            for mirrored in (False, True):
                with self.subTest(
                    fill=layer.layer, boundary=boundary.name, mirrored=mirrored
                ):
                    plan = Plan(mirrored=mirrored)
                    on = (layer.gds.layer, layer.gds.datatype)
                    squares = _boundary_fill(boundary, [crossing], plan)[on]
                    near = []
                    nearest = None
                    for corners in squares:
                        gap, inside = _to_boundary(corners, drawn)
                        keeps = boundary.inside_nm if inside else boundary.outside_nm
                        if gap < keeps:
                            near.append(corners)
                        nearest = gap if nearest is None else min(nearest, gap)
                    self.assertEqual(near, [], "squares nearer than the fill keeps")
                    self.assertIsNotNone(nearest, "no fill")
                    assert nearest is not None
                    self.assertLess(nearest, 20000, "no square near the boundary")
                    if not mirrored:
                        continue
                    margin = max(boundary.outside_nm, boundary.inside_nm) + 6000
                    clear = {
                        corners
                        for corners in _boundary_fill(boundary, [], plan)[on]
                        if all(
                            _to_boundary(corners, _nm(r))[0] >= margin
                            for r in (crossing, image)
                        )
                    }
                    self.assertTrue(clear)
                    self.assertLessEqual(
                        clear, squares, "squares clear of the boundaries lost"
                    )

    def test_a_compound_boundary(self) -> None:
        """A layer whose boundary a fill keeps from, drawn as one rectangle
        that is its own image across the axis and across the middle row, and
        again as two that overlap across the axis, or across the middle row,
        each reaching past it: the same fill, mirrored across the axis, and
        across the middle row too, as the seams between the two are no
        boundary; and some of it near the rectangle. Two that only touch at
        the axis, or at the middle row, are refused by name: gdstk may cut
        such shapes into polygons that keep to one side (mirrored.rs's
        `unsure`)."""
        whole = (-20.0, 50.0, 20.0, 90.0)
        halves = {
            False: [(-20.0, 50.0, 5.0, 90.0), (-5.0, 50.0, 20.0, 90.0)],
            True: [(-20.0, 50.0, 20.0, 75.0), (-20.0, 65.0, 20.0, 90.0)],
        }
        touching = {
            False: (
                [(-20.0, 50.0, 0.0, 90.0), (0.0, 50.0, 20.0, 90.0)],
                "which ends at or left of the axis, joined to shapes across it",
            ),
            True: (
                [(-20.0, 50.0, 20.0, 70.0), (-20.0, 70.0, 20.0, 90.0)],
                "which ends at or below the middle row, joined to shapes across it",
            ),
        }
        by_layer = {
            (b.gds.layer, b.gds.datatype): b for f in SPEC.layers for b in f.boundaries
        }
        self.assertTrue(by_layer or not SPEC.mirrored)
        for boundary in by_layer.values():
            kept = [
                (f.gds.layer, f.gds.datatype)
                for f in SPEC.layers
                if any(b.gds == boundary.gds for b in f.boundaries)
            ]
            for across_middle, split in halves.items():
                with self.subTest(boundary=boundary.name, across_middle=across_middle):
                    plan = Plan(mirrored=True, across_middle=across_middle)
                    one = _boundary_fill(boundary, [whole], plan)
                    self.assertEqual(_boundary_fill(boundary, split, plan), one)
                    rects, refusal = touching[across_middle]
                    with self.assertRaisesRegex(AssertionError, refusal):
                        _boundary_fill(boundary, rects, plan)
                    self.assertTrue(
                        any(
                            _to_boundary(corners, _nm(whole))[0] < 20000
                            for on in kept
                            for corners in one.get(on, set())
                        ),
                        "no square near the rectangle",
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
        library = _filled(top, {"blk": Plan(), "top": Plan()})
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
