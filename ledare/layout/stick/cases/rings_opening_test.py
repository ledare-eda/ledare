# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A via beside a guard ring's column, where the lowering spreads the ring's
rows (rings_nmos_beyond.stk): the drain's wire leaves the ring across its
right column on m2 and comes down to m1 beyond it, at a via whose pads
stand in the gap between the ring's bottom tap and its row, which the
lowering widens for the wire. The placement draws the column again from
tap to tap, a piece beside each row reaching the next row's bottom
(rows/native/tap_rows.rs's `placed_rings`), and the lowering's model holds each
piece so, its top with the row above (`placing::moving`,
proposals/done/lowering_objective.md's step 5): the decide pass keeps the
via's m1 pad the layer's space right of the piece, and the drawing
request draws it. Before, the model moved each piece rigidly with its own
row and left open between a piece's top and the next row's bottom what
the placement fills, and on gf180mcuD the decide pass stood the pad
there, above the bottom tap's piece and below the row's, two sides that
the drawing request, its column drawn again from tap to tap, refused as
contradictory; on sky130A it held the pad clear across, as it does now.

Usage: rings_opening_test.py --diagram=<rlocation> ... --descriptors=<rlocation>
    --stick-declarations=<rlocation> --stick-expand=<rlocation>
    --stick-check=<rlocation> --pdk-descriptors=<rlocation>
    --draw=<rlocation>
"""

from __future__ import annotations

import sys
import unittest

from ledare.layout.drawers import diagram_drawer
from ledare.layout.geometry import Rect
from ledare.layout.stick.cases import fixture_goldens
from ledare.layout.tech import Tech
from ledare.pdk import testing as pdk_testing

_PDKS = ("gf180mcuD", "sky130A")

# The via down to m1 beyond the ring's right column.
_VIA = "a_down@t_a"


def _drawing(pdk: str) -> diagram_drawer.DrawnLayout:
    """The case on ``pdk``, drawn and finished by the drawing program."""
    fixture = fixture_goldens.case("rings", "nmos_side").with_diagram(
        "rings_nmos_beyond.stk"
    )
    return fixture.drawn(pdk)


def _pad(d: diagram_drawer.DrawnLayout) -> Rect:
    """The via's m1 pad as the lowering drew it."""
    (pad,) = [s.rect for o, s in d.lowered.shapes if o == _VIA and s.layer == "m1"]
    return pad


def _right_column(d: diagram_drawer.DrawnLayout, spread: bool) -> list[Rect]:
    """The m1 pieces of the ring's right column, bottom up: as the drawing
    step first placed the rows (`d.placed`), or as they stand once the
    lowering spread them (`d.lowered_rows`)."""
    assert d.placed is not None and d.lowered_rows is not None
    (ring,) = d.placed.rings
    right = ring.right
    first = sorted(
        (
            Rect(s.rect.x0, s.rect.y0, s.rect.x1, s.rect.y1)
            for s in (d.placed.rows.shapes[i] for i in ring.shapes)
            if s.layer == "m1" and s.rect.x0 < right.x1 and right.x0 < s.rect.x1
        ),
        key=lambda r: r.y0,
    )
    if not spread:
        return first
    assert first
    (x_span,) = {(r.x0, r.x1) for r in first}
    return sorted(
        (
            Rect(s.rect.x0, s.rect.y0, s.rect.x1, s.rect.y1)
            for s in d.lowered_rows.shapes
            if s.layer == "m1"
            and s.net == ring.net
            and (s.rect.x0, s.rect.x1) == x_span
        ),
        key=lambda r: r.y0,
    )


class RingOpeningTest(unittest.TestCase):
    def test_the_pad_stands_where_the_model_left_an_opening(self) -> None:
        # The gap between the bottom tap and the row widens for the wire,
        # and the pad stands above the bottom tap's piece as first placed,
        # by more than m1's space, and below the row: where the model that
        # moved the pieces rigidly left the column open.
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                d = _drawing(pdk)
                assert d.placed is not None and d.lowered_rows is not None
                first = {r.name: r.offset for r in d.placed.rows.rows}
                spread = {r.name: r.offset for r in d.lowered_rows.rows}
                self.assertGreater(spread["m1"], first["m1"])
                bottom = _right_column(d, spread=False)[0]
                pad = _pad(d)
                space = Tech(pdk_testing.load(pdk)).space("m1")
                self.assertGreater(pad.y0, bottom.y1 + space)
                self.assertLess(pad.y1, spread["m1"])

    def test_the_pad_is_held_the_layers_space_right_of_the_column(
        self,
    ) -> None:
        # The column as the placement drew it again is one from tap to
        # tap, and the pad stands at least m1's space right of the piece
        # beside it.
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                d = _drawing(pdk)
                pad = _pad(d)
                space = Tech(pdk_testing.load(pdk)).space("m1")
                first_pieces = _right_column(d, spread=False)
                pieces = _right_column(d, spread=True)
                self.assertGreater(len(pieces), 1)
                self.assertEqual(len(pieces), len(first_pieces))
                self.assertEqual(pieces[0].y0, first_pieces[0].y0)
                self.assertGreater(pieces[-1].y1, first_pieces[-1].y1)
                for below, above in zip(pieces, pieces[1:]):
                    self.assertEqual(below.y1, above.y0)
                beside = [p for p in pieces if p.y0 < pad.y1 and pad.y0 < p.y1]
                self.assertTrue(beside)
                for piece in beside:
                    self.assertGreaterEqual(pad.x0 - piece.x1, space, (pad, piece))


if __name__ == "__main__":
    rest = fixture_goldens.configured(sys.argv[1:])
    unittest.main(argv=[sys.argv[0], *rest])
