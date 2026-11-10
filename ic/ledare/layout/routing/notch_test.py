"""The lowering's fill between two shapes of one net that its proof takes as
one conductor, and `Layout.finish`'s check of the notches that nothing
fills, on two-cut vias either side of an axis over a via between them
(notch_case.py)."""

from __future__ import annotations

import unittest
from collections import defaultdict
from unittest import mock

from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect, covered
from ic.ledare.layout.layout import Layout, LayoutError
from ic.ledare.layout.routing import lowering, notch_case
from ic.ledare.layout.routing.constraints import Constraints
from ic.ledare.layout.routing.graph import Graph, Via
from ic.ledare.layout.routing.lowering import (
    Expr,
    Footprint,
    Lack,
    Unproven,
    _check_separation,
    _fixed,
    _joined_gaps,
    _named_vias,
)
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdks


def _box(owner: str, net: str, rect: Rect, of: tuple[str, ...] = ()) -> Footprint:
    """``rect`` on m2, about its owner's point, ``owner.x`` and
    ``owner.y``."""
    return Footprint(
        owner,
        "m2",
        net,
        Expr(owner + ".x", rect.x0),
        Expr(owner + ".y", rect.y0),
        Expr(owner + ".x", rect.x1),
        Expr(owner + ".y", rect.y1),
        of=of,
    )


def _drawn(f: Footprint) -> Shape:
    """``f`` with every point at the origin."""
    return f.shape(defaultdict(int))


class NotchTest(unittest.TestCase):
    def test_the_fill_closes_the_notches_beside_the_run_between(self) -> None:
        # On gf180mcuD the via2s' m2 pads, 0.38 um wide, stand 0.18 um
        # apart, under m2's 0.28 um, over the via1's two cuts, and the run
        # between them is less tall than they are: the lowering fills the
        # gap across their height, and the cell finishes. On sky130A they
        # stand further apart than m2's space, and nothing is filled.
        for name, near in (("gf180mcuD", True), ("sky130A", False)):
            with self.subTest(pdk=name):
                pdk = pdks.load(name)
                tech = Tech(pdk)
                case = notch_case.build(pdk)
                shapes = case.drawn.shapes
                m2 = [(o, s.rect) for o, s in shapes if s.layer == "m2"]
                (left,) = [r for o, r in m2 if o == "left"]
                (right,) = [r for o, r in m2 if o == "right"]
                gap = right.x0 - left.x1
                self.assertEqual(gap < tech.space("m2"), near, gap)
                fills = [r for o, r in m2 if o.startswith("$pad_join:")]
                if not near:
                    self.assertEqual(fills, [])
                    continue
                self.assertEqual(gap, 180)
                # The via1's cuts stand under the two pads.
                cuts = [s.rect for o, s in shapes if s.layer == "via1"]
                self.assertEqual(len(cuts), 2)
                self.assertTrue(left.contains(cuts[0]) or left.contains(cuts[1]))
                self.assertTrue(right.contains(cuts[0]) or right.contains(cuts[1]))
                strip = Rect(
                    left.x1,
                    max(left.y0, right.y0),
                    right.x0,
                    min(left.y1, right.y1),
                )
                others = [r for o, r in m2 if not o.startswith("$pad_join:")]
                self.assertFalse(covered(strip, others))
                # The strip between them, and, within it, the fill between
                # the via1's pad and the right one, side by side on the run,
                # which the run's metal covers.
                self.assertIn(strip, fills)
                self.assertTrue(all(strip.contains(r) for r in fills), fills)

    def test_finish_names_the_notches_that_nothing_fills(self) -> None:
        # Without the fill, finish fails where the gap is open above and
        # below the run between, as DRC's M2.2a would.
        pdk = pdks.load("gf180mcuD")
        with (
            mock.patch.object(lowering, "_joined_gaps", return_value=[]),
            self.assertRaisesRegex(
                LayoutError,
                r"n leaves a gap narrower than m2's space, 0\.28 um: m2 "
                r"\(.*\) um and m2 \(.*\) um face each other 0\.18 um apart",
            ),
        ):
            notch_case.build(pdk)

    def test_a_fill_narrower_than_the_layer_s_width_is_left_open(self) -> None:
        # Two pads of one conductor facing each other along x under m2's
        # space, overlapping across by the least width, or a grid step
        # less: the first is filled across their overlap, the second
        # left, as a fill that narrow would be a width violation, for
        # finish to name. And alike along y.
        tech = Tech(pdks.load("gf180mcuD"))
        width, space, grid = tech.width("m2"), tech.space("m2"), tech.grid
        gap = space - grid
        for across in (width, width - grid):
            for axis in ("x", "y"):
                with self.subTest(across=across, axis=axis):
                    low = Rect(0, 0, 500, 500)
                    shift = 500 + gap
                    slide = 500 - across
                    high = (
                        Rect(shift, slide, shift + 500, slide + 500)
                        if axis == "x"
                        else Rect(slide, shift, slide + 500, shift + 500)
                    )
                    a, b = _box("a", "n", low), _box("b", "n", high)
                    fills = _joined_gaps(tech, [a, b], [], lambda f, g: True, _drawn)
                    if across < width:
                        self.assertEqual(fills, [])
                        continue
                    (fill,) = fills
                    rect = _drawn(fill).rect
                    self.assertEqual(
                        (rect.width, rect.height),
                        (gap, across) if axis == "x" else (across, gap),
                    )
                    self.assertEqual(fill.of, ("a", "b"))

    def test_a_fill_s_lack_names_its_objects_and_blames_the_other_shape(
        self,
    ) -> None:
        # A fill between two vias' pads that the proof lacks apart from a
        # third via's, of another net: one lack for each of the fill's
        # objects against it, marked a fill's, so that draw can order them
        # against it; and what blames a via for the lack blames the third
        # first.
        pdk = pdks.load("gf180mcuD")
        layout = Layout(notch_case.build(pdk).block, pdk)
        owner = "$pad_join:via.a:via.b:0"
        fill = _box(owner, "n", Rect(0, 0, 200, 500), of=("via.a", "via.b"))
        near = _box("via.c", "m", Rect(300, 0, 800, 500))
        found = _check_separation(
            layout.snapshot(),
            Constraints(layout.tech.grid),
            defaultdict(int),
            fill,
            near,
        )
        lacks = [lack for lack, _ in found]
        self.assertEqual(
            lacks,
            [
                Lack("via.a", "m2", "via.c", "m2", first_fill=owner),
                Lack("via.b", "m2", "via.c", "m2", first_fill=owner),
            ],
        )
        self.assertEqual(len({message for _, message in found}), 1)
        vias = tuple(Via(name, "m1", "m2") for name in ("via.a", "via.b", "via.c"))
        nodes = {v.name: v for v in vias}
        graph = Graph(vias, ())
        error = Unproven(found[0][1], lacks)
        plan = ("via.a", "via.b", "via.c")
        self.assertEqual(_named_vias(error, graph, nodes, plan), {"via.c"})
        # Where the other shape is no via of the plan, the message, which
        # names the fill, blames the fill's own objects, from whose pads
        # it grows.
        self.assertEqual(_named_vias(error, graph, nodes, plan[:2]), {"via.a", "via.b"})

    def test_a_native_fill_s_lack_against_native_metal_blames_its_pad(
        self,
    ) -> None:
        # A native end's fill from a run's pad, at via.p, which the proof
        # lacks apart from another net's native rail: the rail is no via
        # of the plan, so what blames a via blames the fill's pad's, as
        # the lowering did before a fill's lack named its objects.
        pdk = pdks.load("gf180mcuD")
        layout = Layout(notch_case.build(pdk).block, pdk)
        owner = "$native_end:run.p:via.p"
        fill = _box(owner, "n", Rect(0, 0, 200, 500), of=("via.p",))
        rail = _fixed("rail", Shape("m2", Rect(300, 0, 800, 500), "m"))
        found = _check_separation(
            layout.snapshot(),
            Constraints(layout.tech.grid),
            defaultdict(int),
            fill,
            rail,
        )
        lacks = [lack for lack, _ in found]
        self.assertEqual(lacks, [Lack("via.p", "m2", "rail", "m2", first_fill=owner)])
        vias = (Via("via.p", "m1", "m2"), Via("via.q", "m1", "m2"))
        nodes = {v.name: v for v in vias}
        error = Unproven(found[0][1], lacks)
        self.assertEqual(
            _named_vias(error, Graph(vias, ()), nodes, ("via.p", "via.q")),
            {"via.p"},
        )


if __name__ == "__main__":
    unittest.main()
