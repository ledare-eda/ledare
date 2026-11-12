"""The lowering's fills of the small notches that its drawing leaves, held
to their layer's least width across their gap (decisions/authored_routing.md,
"The lowering fills the gap between two shapes of one net ..."): between an
access's pad and its native bar (`_native_joins`) and other native metal of
its net (`_native_notches`), between two via pads on one run
(`_pad_joins`) and between a run's pad and the native metal that holds its
pin (`_native_ends`). Where a fill would be narrower, none is drawn, and the
proof lacks the gap (`proofs.lacks`, own_net_test.py)."""

from __future__ import annotations

import unittest
from collections import defaultdict
from collections.abc import Callable, Mapping

from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.routing.graph import Graph, NativeAccess, Pin, Segment, Via
from ic.ledare.layout.routing.lowering.placing import Expr, Footprint
from ic.ledare.layout.routing.lowering.realization import (
    _native_ends,
    _native_joins,
    _native_notches,
    _pad_joins,
)
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdks

_TECH = Tech(pdks.load("gf180mcuD"))
# m1's and m2's least widths and spaces on gf180mcuD, and its grid.
WIDTH, SPACE, GRID = _TECH.width("m1"), _TECH.space("m1"), _TECH.grid
WIDTH2, SPACE2 = _TECH.width("m2"), _TECH.space("m2")
NET = "n"
# A bar of n's m1, the pin p on it, and an access from p up to its landing.
BAR = Rect(-1000, 0, 1000, 400)
PIN = Shape("m1", Rect(-WIDTH // 2, 0, WIDTH // 2, 400), NET)
ACCESS = NativeAccess("acc", "p", "land", "up")
# The landing's m1 pad, about its point.
PAD = Rect(-130, -130, 130, 130)


def _pad(owner: str, layer: str, rect: Rect) -> Footprint:
    """``rect`` on ``layer`` about its owner's point."""
    return Footprint(
        owner,
        layer,
        NET,
        Expr(owner + ".x", rect.x0),
        Expr(owner + ".y", rect.y0),
        Expr(owner + ".x", rect.x1),
        Expr(owner + ".y", rect.y1),
        frozenset({owner}),
    )


def _at(coordinates: Mapping[str, int]) -> Callable[[Footprint], Shape]:
    """Each footprint drawn at ``coordinates``."""

    def drawn(f: Footprint) -> Shape:
        return f.shape(coordinates)

    return drawn


def _landing(right: int, gap: int) -> dict[str, int]:
    """The landing's point, its pad's right edge at ``right`` and its
    bottom ``gap`` above the bar."""
    points: dict[str, int] = defaultdict(int)
    points["land.x"] = right - PAD.x1
    points["land.y"] = BAR.y1 + gap - PAD.y0
    return points


class FillWidthsTest(unittest.TestCase):
    def test_an_access_s_join_to_its_bar_is_no_narrower_than_m1(self) -> None:
        # The landing's pad a grid step under m1's space above the bar, its
        # right part over the bar's left end by m1's width, or a grid step
        # less: the first is filled across that overlap, the second left,
        # for the proof to lack.
        graph = Graph((Pin("p", "p"), Via("land", "m1", "m2")), (), accesses=(ACCESS,))
        for across in (WIDTH, WIDTH - GRID):
            with self.subTest(across=across):
                footprints: list[Footprint] = []
                _native_joins(
                    _TECH,
                    graph,
                    {"p": "p", "land": "land"},
                    {"p": PIN},
                    {"land": [Shape("m1", PAD, NET)]},
                    (Shape("m1", BAR, NET),),
                    footprints,
                    _landing(BAR.x0 + across, SPACE - GRID),
                )
                if across < WIDTH:
                    self.assertEqual(footprints, [])
                    continue
                (fill,) = footprints
                rect = fill.shape(_landing(BAR.x0 + across, SPACE - GRID)).rect
                self.assertEqual(
                    rect, Rect(BAR.x0, BAR.y1, BAR.x0 + across, BAR.y1 + SPACE - GRID)
                )

    def test_an_access_s_notch_to_its_net_s_metal_is_no_narrower(self) -> None:
        # The landing's pad over the bar, other metal of n above it a grid
        # step under m1's space, overlapping it across the lane by m1's
        # width, or a grid step less: the first is filled, the second left,
        # no longer refused there, for the proof to lack.
        points = _landing(PAD.x1, -100)
        placed = PAD.moved(points["land.x"], points["land.y"])
        for across in (WIDTH, WIDTH - GRID):
            with self.subTest(across=across):
                strap = Rect(
                    placed.x1 - across,
                    placed.y1 + SPACE - GRID,
                    placed.x1 + 1000,
                    placed.y1 + SPACE - GRID + 400,
                )
                fills = _native_notches(
                    _TECH,
                    ACCESS,
                    {"p": PIN},
                    {"land": [Shape("m1", PAD, NET)]},
                    (Shape("m1", BAR, NET), Shape("m1", strap, NET)),
                    [],
                    points,
                    {"p": "p", "land": "land"},
                    _at(points),
                )
                if across < WIDTH:
                    self.assertEqual(fills, [])
                    continue
                (fill,) = fills
                self.assertEqual(
                    fill.shape(points).rect,
                    Rect(strap.x0, placed.y1, placed.x1, strap.y0),
                )

    def test_two_pads_on_a_run_are_joined_no_narrower_than_m2(self) -> None:
        # Two vias' m2 pads on one run along x, a grid step under m2's space
        # apart, the second offset across the run so that they overlap by
        # m2's width, or a grid step less: the first pair is filled, the
        # second left, for the proof to lack.
        half = WIDTH2 // 2
        run = Segment("run", "m2", "a", "b", "right")
        nodes = {"a": Via("a", "m1", "m2"), "b": Via("b", "m1", "m2")}
        for across in (WIDTH2, WIDTH2 - GRID):
            with self.subTest(across=across):
                pad = Rect(-half, -half, half, half)
                footprints = [
                    _pad("a", "m2", pad),
                    _pad("b", "m2", pad.moved(0, WIDTH2 - across)),
                ]
                points = {
                    "a.x": 0,
                    "a.y": 0,
                    "b.x": WIDTH2 + SPACE2 - GRID,
                    "b.y": 0,
                }
                _pad_joins(
                    _TECH,
                    nodes,
                    {"a": "a", "b": "b"},
                    [(run,)],
                    {},
                    footprints,
                    points,
                )
                fills = footprints[2:]
                if across < WIDTH2:
                    self.assertEqual(fills, [])
                    continue
                (fill,) = fills
                self.assertEqual(
                    fill.shape(points).rect,
                    Rect(half, -half, WIDTH2 + half - GRID, half),
                )

    def test_a_run_s_pad_is_joined_to_its_pin_s_metal_no_narrower(self) -> None:
        # A run up from pin p on the bar to via v, whose m1 pad stands a
        # grid step under m1's space above the bar, over its right end by
        # m1's width, or a grid step less: the first is filled, the second
        # left, for the proof to lack.
        run = Segment("run", "m1", "p", "v", "up")
        nodes = {"p": Pin("p", "p"), "v": Via("v", "m1", "m2")}
        for across in (WIDTH, WIDTH - GRID):
            with self.subTest(across=across):
                points = {
                    "$zero": 0,
                    "v.x": BAR.x1 - across - PAD.x0,
                    "v.y": BAR.y1 + SPACE - GRID - PAD.y0,
                }
                pad = _pad("v", "m1", PAD)
                fills = _native_ends(
                    _TECH,
                    [(run,)],
                    {"p": "p", "v": "v"},
                    nodes,
                    {"p": PIN},
                    (Shape("m1", BAR, NET),),
                    [pad],
                    points,
                    _at(points),
                )
                if across < WIDTH:
                    self.assertEqual(fills, [])
                    continue
                (fill,) = fills
                self.assertEqual(
                    fill.shape(points).rect,
                    Rect(BAR.x1 - across, BAR.y1, BAR.x1, BAR.y1 + SPACE - GRID),
                )


if __name__ == "__main__":
    unittest.main()
