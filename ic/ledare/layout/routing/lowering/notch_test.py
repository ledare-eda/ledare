"""The lowering's fill between two shapes of one net that its proof takes as
one conductor, the proof's lack of a notch that nothing fills, of the
Python library in this process with its fill patched away, and
`Layout.finish`'s check of it, on the drawing without its fills, on two-cut
vias either side of an axis over a via between them (notch_case.py)."""

from __future__ import annotations

import unittest
from collections import defaultdict
from dataclasses import replace
from unittest import mock

from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect, covered
from ic.ledare.layout.layout import Layout, LayoutError
from ic.ledare.layout.routing import lowered
from ic.ledare.layout.routing.lowering import (
    Lack,
    Unproven,
    in_process,
    notch_case,
    realization,
)
from ic.ledare.layout.routing.lowering.constraints import Constraints
from ic.ledare.layout.routing.lowering.placing import Expr, Footprint, fixed
from ic.ledare.layout.routing.lowering.proofs import _check_separation
from ic.ledare.layout.routing.lowering.realization import _joined_gaps
from ic.ledare.layout.routing.lowering.request import Request
from ic.ledare.layout.routing.lowering.results import Decision, Drawn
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
                # The via1's two cuts stand between the two pads' outer edges,
                # where the solve places them in their window.
                cuts = [s.rect for o, s in shapes if s.layer == "via1"]
                self.assertEqual(len(cuts), 2)
                for cut in cuts:
                    self.assertTrue(left.x0 <= cut.x0 and cut.x1 <= right.x1, cut)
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

    def test_the_proof_lacks_the_notches_that_nothing_fills(self) -> None:
        # Without the fill, the proof lacks the gap between the two pads,
        # which it takes as one conductor and so doesn't hold apart: open
        # above and below the run between, as DRC's M2.2a would find it.
        # The Python library's, its fill patched away, in this process.
        pdk = pdks.load("gf180mcuD")
        with (
            in_process.python_lowering(),
            mock.patch.object(realization, "_joined_gaps", return_value=[]),
            self.assertRaisesRegex(
                Unproven,
                r"left \(m2, n\) and right \(m2, n\), which the proof takes as "
                r"one conductor, face each other 0\.18 um apart, under m2's "
                r"space of 0\.28 um, and nothing fills the gap between them: no "
                r"fill closes it",
            ) as raised,
        ):
            notch_case.build(pdk)
        self.assertEqual(raised.exception.lacks, (Lack("left", "m2", "right", "m2"),))

    def test_finish_names_the_notches_that_nothing_fills(self) -> None:
        # The drawing without its fills, as the layout applies it: finish
        # fails where the gap is open, as DRC's M2.2a would.
        # Its first request draws, as no native rows stand.
        pdk = pdks.load("gf180mcuD")
        first = lowered.first

        def unfilled(request: Request) -> Drawn | Decision:
            drawn = first(request)
            assert isinstance(drawn, Drawn)
            shapes = tuple(
                (o, s) for o, s in drawn.shapes if not o.startswith("$pad_join:")
            )
            self.assertLess(len(shapes), len(drawn.shapes))
            return replace(drawn, shapes=shapes)

        with (
            mock.patch.object(lowered, "first", unfilled),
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
                    fills = _joined_gaps(
                        tech, [a, b], [], [], lambda f, g: True, _drawn
                    )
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
        # objects against it, marked a fill's.
        pdk = pdks.load("gf180mcuD")
        layout = Layout(notch_case.build(pdk).block, pdk)
        owner = "$pad_join:via.a:via.b:0"
        fill = _box(owner, "n", Rect(0, 0, 200, 500), of=("via.a", "via.b"))
        near = _box("via.c", "m", Rect(300, 0, 800, 500))
        found = _check_separation(
            layout.tech,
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

    def test_a_native_fill_s_lack_against_native_metal_names_its_pad(
        self,
    ) -> None:
        # A native end's fill from a run's pad, at via.p, which the proof
        # lacks apart from another net's native rail: the lack names the
        # fill's pad's via.
        pdk = pdks.load("gf180mcuD")
        layout = Layout(notch_case.build(pdk).block, pdk)
        owner = "$native_end:run.p:via.p"
        fill = _box(owner, "n", Rect(0, 0, 200, 500), of=("via.p",))
        rail = fixed("rail", Shape("m2", Rect(300, 0, 800, 500), "m"))
        found = _check_separation(
            layout.tech,
            Constraints(layout.tech.grid),
            defaultdict(int),
            fill,
            rail,
        )
        lacks = [lack for lack, _ in found]
        self.assertEqual(lacks, [Lack("via.p", "m2", "rail", "m2", first_fill=owner)])


if __name__ == "__main__":
    unittest.main()
