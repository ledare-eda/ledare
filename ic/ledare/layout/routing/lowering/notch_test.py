"""The lowering's fill between two shapes of one net that its proof takes as
one conductor, and `Layout.finish`'s check of the notch that it fills, on
the drawing without its fills, on two-cut vias either side of an axis over
a via between them (notch_case.py). The proof's lack of a notch that
nothing fills, and the fills' widths and their lacks' names, are held by
the crates' tests (proofs_tests.rs, realization_tests.rs)."""

from __future__ import annotations

import unittest
from dataclasses import replace
from unittest import mock

from ic.ledare.layout.geometry import Rect, covered
from ic.ledare.layout.layout import LayoutError
from ic.ledare.layout.routing import lowered
from ic.ledare.layout.routing.lowered import Run
from ic.ledare.layout.routing.lowering import notch_case
from ic.ledare.layout.routing.lowering.request import Request
from ic.ledare.layout.routing.lowering.results import Decision, Drawn
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdks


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

    def test_finish_names_the_notches_that_nothing_fills(self) -> None:
        # The drawing without its fills, as the layout applies it: finish
        # fails where the gap is open, as DRC's M2.2a would.
        # Its first request draws, as no native rows stand.
        pdk = pdks.load("gf180mcuD")
        first = lowered.first

        def unfilled(request: Request, run: Run | None = None) -> Drawn | Decision:
            drawn = first(request, run)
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


if __name__ == "__main__":
    unittest.main()
