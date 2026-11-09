"""Tests that a block's fill, as fill.py draws it with each PDK's own
generator, keeps the pattern of the PDK's fill rules that the rules index
answers as held by the generator's construction: on fixtures of Ledare's
own, a block's fill alone, mirrored across its axis, mirrored across its
middle row too, mirrored in a box off its centre, beyond whose band about
the axis fill.py runs the generator apart, and a parent's around the
blocks that it places.

On gf180mcuD, GF180MCU's dummy fill rules (51_Dummy_COMP_136.csv,
52_Dummy_Poly2_141.csv and 53_Dummy_Metal_145.csv), each square whole, of
its rule's size, and on one staggered lattice of its rule's space and
stagger, or the image of that lattice across the axis and the middle row
where the fill is mirrored, which no square leaves; squares that face each
other at least the rule's space apart, whichever lattice each is on; dummy
poly2 on dummy COMP's lattice grown by 0.3 um a side; and each metal's
lattice offset from the one below, no square of a layer where the layer
below has one:

- DCF.1c, "A staggered array of dummy COMP 5 umX5 um squares", DCF.2a,
  "Min/Max Adjacent placement Space between dummy COMP cells", 3 um,
  DCF.3, "Stagger both X and Y direction", 1.6 um, and DCF.10, "Remove
  truncated dummy squares";
- DPF.1, "Dummy Poly2 is generated on top of dummy COMP by sizing up the
  Dummy COMP by 0.3um per side. The size of the dummy poly2 is 5.6 umX
  5.6um square", DPF.2a, 2.4 um, DPF.3, 1.6 um, and DPF.10;
- DM.1, "Min/Max Dummy metal line width/length", 2.0 um, DM.2a, "Min Dummy
  metal line space (for Layout)", 1.2 um, DM.9, "Do not use exact
  replicates of dummy metal fill patterns for consecutive metal layers",
  offsets of 0.5 um, and DM.10, "Offset between the Dummy metal of the same
  layers", 0.5 um.

The lattice's row step is the rule's size and space across and its stagger
along, and its column step the same turned; of the dummy metal, whose
space DM.2a states as a least, the step is the squares': the least offset
along x between squares that face each other so, and the commonest offset
along y at it. A square of the generator's part, left of the axis and
below the middle row where they are mirrored, sets its origin.

On sky130A, SkyWater publishes no rule of its fill's pattern, and its rules
index answers none as held by the fill's construction: each square is of a
size of one of its layer's passes of the Magic style that the descriptor
names, or narrower by less than the style's own filter keeps
(`STYLE_TOLERANCE`), those that face each other keep at least the least
space of those passes, and a mirrored fill is its own image.

Usage: fill_pattern_test.py <pdk> <klayout rlocation> <magic rlocation>
"""

from __future__ import annotations

import re
import sys
import tempfile
import unittest
from collections import Counter
from collections.abc import Iterable, Sequence
from dataclasses import dataclass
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
# The block's box, in um: room for each fill layer inside its ring on both
# sides of the axis and of the middle row, gf180mcuD's dummy poly2 inside
# its 29.7 um, 160 um wide and 120 tall there, 44 by 33 on sky130A.
_EDGE = -(-max(f.edge_nm for f in SPEC.layers) // 1000)
BOX = (-20.0 - 2 * _EDGE, 0.0, 20.0 + 2 * _EDGE, 30.0 + 3 * _EDGE)
# Twice the middle row's height, in nm.
MIDDLE = round((BOX[1] + BOX[3]) * 1000)


@dataclass(frozen=True)
class Rule:
    """The pattern of a fill layer's squares by the PDK's rules, in nm: the
    squares' side, the space between facing squares, at least or exactly,
    and the stagger, each with the IDs that state them."""

    size: int
    space: int
    stagger: int
    exact_space: bool
    rules: tuple[str, ...]


# GF180MCU's dummy fill rules, by the descriptor's fill layer.
_METAL = Rule(2000, 1200, 500, False, ("DM.1", "DM.2a", "DM.10"))
GF180MCU = {
    "diff": Rule(5000, 3000, 1600, True, ("DCF.1c", "DCF.2a", "DCF.3", "DCF.10")),
    "poly": Rule(5600, 2400, 1600, True, ("DPF.1", "DPF.2a", "DPF.3", "DPF.10")),
    "m1": _METAL,
    "m2": _METAL,
    "m3": _METAL,
    "m4": _METAL,
    "m5": _METAL,
}
# How much narrower than its pass's size a square of the Magic style may
# be: the style drops a slot that a keep-out cuts with a shrink one grid
# step short of half its size and a grow back (sky130A-GDS.tech's
# wafflefill), which keeps a slot cut by up to two steps, 10 nm.
STYLE_TOLERANCE = 10
# DPF.1: dummy poly2 is dummy COMP's square sized up by 0.3 um a side.
POLY_GROWN = 300
# DM.9: each metal's pattern offset from the one below.
METALS = ("m1", "m2", "m3", "m4", "m5")

Square = tuple[int, int, int, int]
Vector = tuple[int, int]


def _block(name: str, box: tuple[float, float, float, float] = BOX) -> gdstk.Cell:
    """The block: m1 at the corners of its box, `box`, a diffusion, a poly
    line and an n-well left of the axis and below the middle row, an m1 wire
    left of the axis and an m2 wire below the middle row right of it, which
    the fill keeps out of, so that its squares stop short of them."""
    cell = gdstk.Cell(name)
    x0, y0, x1, y1 = box
    # Where each stands in a box 160 by 120 um, scaled to BOX.
    sx, sy = BOX[2] / 80, BOX[3] / 120

    def add(layer: str, box: tuple[float, float, float, float]) -> None:
        gds = LAYERS[layer].gds
        a, b, c, d = (round(v, 2) for v in box)
        cell.add(gdstk.rectangle((a, b), (c, d), gds.layer, gds.datatype))

    def scaled(layer: str, box: tuple[float, float, float, float]) -> None:
        add(layer, (box[0] * sx, box[1] * sy, box[2] * sx, box[3] * sy))

    for x, y in ((x0, y0), (x0, y1 - 1), (x1 - 1, y0), (x1 - 1, y1 - 1)):
        add("m1", (x, y, x + 1, y + 1))
    scaled("diff", (-47.0, 31.0, -40.0, 37.0))
    scaled("poly", (-44.5, 29.0, -43.5, 39.0))
    scaled("m1", (-30.0, 52.0, -20.0, 54.0))
    scaled("m2", (12.0, 40.0, 33.0, 42.0))
    scaled("nwell", (-38.0, 8.0, -14.0, 26.0))
    return cell


def _filled(top: gdstk.Cell, planned: dict[str, fill.Plan]) -> gdstk.Library:
    with tempfile.TemporaryDirectory() as directory:
        drawn, out = Path(directory) / "drawn.gds", Path(directory) / "out.gds"
        library = gdstk.Library(unit=gds_lib.UNIT, precision=gds_lib.PRECISION)
        library.add(top, *top.dependencies(True))
        library.write_gds(str(drawn), timestamp=gds_lib.TIMESTAMP)
        fill.fill(drawn, out, PDK, TOOLS, planned, Path(directory) / "work")
        return gdstk.read_gds(str(out), unit=gds_lib.UNIT)


def _squares(library: gdstk.Library, name: str) -> dict[str, list[Square]]:
    """The fill squares of block `name`'s fill cell, by the descriptor's
    layer that each fills, as their corners in nm."""
    (cell,) = [c for c in library.cells if c.name == name + fill.SUFFIX]
    assert isinstance(cell, gdstk.Cell)
    layers = {(f.gds.layer, f.gds.datatype): f.layer for f in SPEC.layers}
    found: dict[str, list[Square]] = {}
    for polygon in cell.polygons:
        layer = layers.get((polygon.layer, polygon.datatype))
        if layer is None:
            continue
        points = {(round(x * 1000), round(y * 1000)) for x, y in polygon.points}
        xs, ys = sorted({x for x, _ in points}), sorted({y for _, y in points})
        assert len(points) == 4 and len(xs) == 2 and len(ys) == 2, polygon.points
        found.setdefault(layer, []).append((xs[0], ys[0], xs[1], ys[1]))
    return found


def _images(square: Square, plan: fill.Plan) -> list[Square]:
    """`square` and, as the plan mirrors the fill, its images across the
    axis and the middle row."""
    x0, y0, x1, y1 = square
    out = [square]
    if plan.mirrored:
        out.append((-x1, y0, -x0, y1))
    if plan.across_middle:
        out += [(x, MIDDLE - b, z, MIDDLE - a) for x, a, z, b in list(out)]
    return out


def _on(point: Vector, origin: Vector, row: Vector, column: Vector) -> bool:
    """Whether `point` is on the lattice at `origin` of steps `row` and
    `column`, in whole nm."""
    dx, dy = point[0] - origin[0], point[1] - origin[1]
    det = row[0] * column[1] - row[1] * column[0]
    return (dx * column[1] - dy * column[0]) % det == 0 and (
        row[0] * dy - row[1] * dx
    ) % det == 0


def _row_step(squares: Sequence[Square], size: int) -> Vector:
    """The step from a square to the next of its row: of the pairs of
    `squares` that face each other along x, the least offset along x, and
    the most common offset along y of the pairs at it."""
    steps: Counter[Vector] = Counter()
    for k, (x0, y0, _, y1) in enumerate(sorted(squares)):
        for s in sorted(squares)[k + 1 :]:
            if s[0] > x0 and s[1] < y1 and y0 < s[3]:
                steps[s[0] - x0, s[1] - y0] += 1
    assert steps, "no square faces another along x"
    least = min(dx for dx, _ in steps)
    ((step, _),) = Counter(
        {step: n for step, n in steps.items() if step[0] == least}
    ).most_common(1)
    assert step[0] > size, step
    return step


def _generated(squares: Iterable[Square], plan: fill.Plan) -> list[Square]:
    """The squares of the generator's part: left of the axis, and below the
    middle row, where the plan mirrors the fill across them."""
    return [
        s
        for s in squares
        if (not plan.mirrored or s[2] <= 0)
        and (not plan.across_middle or 2 * s[3] <= MIDDLE)
    ]


@dataclass(frozen=True)
class Lattice:
    origin: Vector
    row: Vector
    column: Vector

    def holds(self, square: Square, plan: fill.Plan) -> bool:
        """Whether `square` is on it, or its image as the plan mirrors."""
        return any(
            _on((s[0], s[1]), self.origin, self.row, self.column)
            for s in _images(square, plan)
        )


def _lattice(squares: Sequence[Square], plan: fill.Plan, rule: Rule) -> Lattice:
    """The lattice of a layer's squares (see the module's docstring): of
    the rule's steps where it states its space exactly, else of those that
    the squares show."""
    generated = _generated(squares, plan)
    assert generated, "the generator's part has no square"
    if rule.exact_space:
        dx, dy = rule.size + rule.space, rule.stagger
    else:
        dx, dy = _row_step(generated, rule.size)
    first = min(generated)
    return Lattice((first[0], first[1]), (dx, dy), (dy, dx))


def _facing(squares: Sequence[Square]) -> list[tuple[Square, Square, int]]:
    """Each pair of `squares` whose sides face each other across a gap, or
    that overlap, with the gap, negative where they overlap: of those
    within 10 um of each other."""
    bucket = 10000
    cells: dict[Vector, list[Square]] = {}
    for s in squares:
        cells.setdefault((s[0] // bucket, s[1] // bucket), []).append(s)
    out: list[tuple[Square, Square, int]] = []
    for (bx, by), here in cells.items():
        near = [
            t
            for i in (-1, 0, 1)
            for j in (-1, 0, 1)
            for t in cells.get((bx + i, by + j), [])
        ]
        for a in here:
            for b in near:
                if b <= a:
                    continue
                if a[0] < b[2] and b[0] < a[2]:
                    out.append((a, b, max(b[1] - a[3], a[1] - b[3])))
                elif a[1] < b[3] and b[1] < a[3]:
                    out.append((a, b, max(b[0] - a[2], a[0] - b[2])))
    return out


def _magic_passes() -> dict[str, list[tuple[int, int, int, int, int, int]]]:
    """The slots of each pass of the descriptor's Magic fill style, by the
    descriptor's fill layer that its pass fills: each pass's x size and
    space, y size and space, and its rows' and columns' offsets, in nm."""
    text = (pdk_lib.root(PDK) / SPEC.magic.tech).read_text()
    layers = {"fom": "diff", "poly": "poly", "li": "li"}
    layers |= {f"met{n}": f"m{n}" for n in range(1, 6)}
    found: dict[str, list[tuple[int, int, int, int, int, int]]] = {}
    for name in SPEC.magic.passes:
        match = re.search(
            rf"templayer\s+{name}\s+topbox\s*\n(?:\s*#.*\n)*\s*slots\s+([\d\s]+)\n",
            text,
        )
        assert match, name
        _, sx, gx, _, sy, gy, ox, oy = (int(v) for v in match.group(1).split())
        layer = layers[name.split("fill_", 1)[0]]
        found.setdefault(layer, []).append((sx, gx, sy, gy, ox, oy))
    return found


def _least_space(layer: str) -> int:
    """The least space between facing squares of `layer`: its rule's on
    gf180mcuD, the least of its passes' on sky130A."""
    if PDK.name == "gf180mcuD":
        return GF180MCU[layer].space
    return min(min(gx, gy) for _, gx, _, gy, _, _ in _magic_passes()[layer])


class FillPatternTest(unittest.TestCase):
    def check(
        self,
        squares: dict[str, list[Square]],
        plan: fill.Plan,
        whole: bool = True,
        box: tuple[float, float, float, float] = BOX,
    ) -> None:
        """`squares`, a block's fill by layer, as the plan fills it, against
        the PDK's pattern (see the module's docstring), on every fill layer
        where the fill is `whole`, else on those that it fills."""
        self.assertTrue(squares)
        if whole:
            self.assertEqual(set(squares), {f.layer for f in SPEC.layers})
        if PDK.name == "gf180mcuD":
            self.check_gf180mcud(squares, plan)
        else:
            self.check_passes(squares, plan, box)

    def check_gf180mcud(
        self, squares: dict[str, list[Square]], plan: fill.Plan
    ) -> None:
        lattices: dict[str, Lattice] = {}
        for layer, rule in GF180MCU.items():
            if layer not in squares:
                continue
            with self.subTest(layer=layer, rules=rule.rules):
                found = squares[layer]
                for x0, y0, x1, y1 in found:
                    self.assertEqual((x1 - x0, y1 - y0), (rule.size, rule.size))
                lattice = _lattice(found, plan, rule)
                lattices[layer] = lattice
                space = lattice.row[0] - rule.size
                if rule.exact_space:
                    self.assertEqual(space, rule.space)
                else:
                    self.assertGreaterEqual(space, rule.space)
                self.assertEqual(lattice.row[1], rule.stagger)
                off = [s for s in found if not lattice.holds(s, plan)]
                self.assertEqual(off, [], "squares off the lattice")
                close = [f for f in _facing(found) if f[2] < rule.space]
                self.assertEqual(close, [], "facing squares nearer than the space")
        if "diff" in lattices and "poly" in lattices:
            with self.subTest(rules=("DPF.1",)):
                comp, poly = lattices["diff"], lattices["poly"]
                self.assertEqual((poly.row, poly.column), (comp.row, comp.column))
                grown = (poly.origin[0] + POLY_GROWN, poly.origin[1] + POLY_GROWN)
                self.assertTrue(_on(grown, comp.origin, comp.row, comp.column))
                bare = [
                    s
                    for s in squares["poly"]
                    if (
                        s[0] + POLY_GROWN,
                        s[1] + POLY_GROWN,
                        s[2] - POLY_GROWN,
                        s[3] - POLY_GROWN,
                    )
                    not in set(squares["diff"])
                ]
                self.assertEqual(bare, [], "dummy poly2 on no dummy COMP")
        for below, above in zip(METALS, METALS[1:]):
            if below not in lattices or above not in lattices:
                continue
            with self.subTest(rules=("DM.9",), layers=(below, above)):
                # A lattice of another step is no replicate; one of the same
                # step is offset by DM.9's 0.5 um.
                lower, upper = lattices[below], lattices[above]
                if lower.row == upper.row:
                    self.assertFalse(
                        _on(upper.origin, lower.origin, lower.row, lower.column)
                    )
                    shifted = (lower.origin[0] + 500, lower.origin[1] + 500)
                    self.assertTrue(_on(upper.origin, shifted, lower.row, lower.column))
                    self.assertFalse(
                        set(squares[below]) & set(squares[above]), "replicated squares"
                    )

    def check_passes(
        self,
        squares: dict[str, list[Square]],
        plan: fill.Plan,
        box: tuple[float, float, float, float] = BOX,
    ) -> None:
        passes = _magic_passes()
        for layer, found in squares.items():
            with self.subTest(layer=layer):
                sizes = {(sx, sy) for sx, _, sy, _, _, _ in passes[layer]}
                for x0, y0, x1, y1 in found:
                    self.assertTrue(
                        any(
                            0 <= sx - (x1 - x0) < STYLE_TOLERANCE
                            and 0 <= sy - (y1 - y0) < STYLE_TOLERANCE
                            for sx, sy in sizes
                        ),
                        f"a truncated square {(x0, y0, x1, y1)}",
                    )
                close = [f for f in _facing(found) if f[2] < _least_space(layer)]
                self.assertEqual(close, [], "facing squares nearer than the space")
                if plan.mirrored:
                    # The band that the box spans on both sides of the axis,
                    # whose fill is its own image; beyond it, the
                    # generator's own.
                    half = round(min(-box[0], box[2]) * 1000)
                    band = {s for s in found if -half <= s[0] and s[2] <= half}
                    self.assertEqual(
                        {i for s in band for i in _images(s, plan)},
                        band,
                        "a square without its image",
                    )

    def test_a_block_s_fill(self) -> None:
        plan = fill.Plan()
        self.check(_squares(_filled(_block("blk"), {"blk": plan}), "blk"), plan)

    def test_mirrored(self) -> None:
        for across_middle in (False, True):
            with self.subTest(across_middle=across_middle):
                plan = fill.Plan(mirrored=True, across_middle=across_middle)
                library = _filled(_block("blk"), {"blk": plan})
                self.check(_squares(library, "blk"), plan)

    def test_mirrored_off_centre(self) -> None:
        """A box that reaches further right of the axis than left, as the
        Miller OTA's does: the band about the axis mirrored, and beyond it
        the generator's own, which fill.py generates apart, on the same
        lattice, its squares the band's space from the band's."""
        box = (BOX[0], BOX[1], 2 * BOX[2], BOX[3])
        plan = fill.Plan(mirrored=True)
        library = _filled(_block("blk", box), {"blk": plan})
        squares = _squares(library, "blk")
        self.check(squares, plan, box=box)
        beyond = [
            s for found in squares.values() for s in found if s[0] >= -box[0] * 1000
        ]
        self.assertTrue(beyond, "no square beyond the band")

    def test_a_parent_s_fill(self) -> None:
        """The parent's own fill, around two mirrored blocks that it places,
        on the lattice of its own frame, as each block's is on its own's;
        and squares of either that face each other apart by the space."""
        blk = _block("blk")
        top = gdstk.Cell("top")
        apart = BOX[2] + 10
        top.add(gdstk.Reference(blk, (-apart, 0)), gdstk.Reference(blk, (apart, 0)))
        m3 = LAYERS["m3"].gds
        reach = 2 * apart
        top.add(gdstk.rectangle((-reach, -40), (reach, -39), m3.layer, m3.datatype))
        child = fill.Plan(mirrored=True)
        library = _filled(top, {"blk": child, "top": fill.Plan()})
        own = _squares(library, "top")
        self.check(own, fill.Plan(), whole=False)
        placed = _squares(library, "blk")
        self.check(placed, child)
        for layer, found in own.items():
            with self.subTest(layer=layer):
                moved = [
                    (x0 + dx, y0, x1 + dx, y1)
                    for dx in (-round(apart * 1000), round(apart * 1000))
                    for x0, y0, x1, y1 in placed.get(layer, [])
                ]
                close = [
                    f for f in _facing([*found, *moved]) if f[2] < _least_space(layer)
                ]
                self.assertEqual(close, [], "the parent's squares near a block's")


if __name__ == "__main__":
    unittest.main(argv=sys.argv[:1])
