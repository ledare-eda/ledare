"""Gaps that a picture's declarations keep each other's images widen
together where draw derives them, each to the widest of them, a pinned
one held, though the room that a failure names is one side's: so the
rows stand as their images do, and a matched group that the check of
mirrored rows passes, in rows of unequal shares across those gaps, keeps
its centroids together (pictures.md, "Symmetry"). The current DAC's
array, whose derived gaps were 745 against 625 nm and 995 against
1115 nm either side of its middle on gf180mcuD with ground's landings two
cuts, is a block's (ic/framework_tests)."""

from __future__ import annotations

import unittest
from collections.abc import Sequence
from dataclasses import replace

from ic.ledare import units
from ic.ledare.layout.fingers import fingers
from ic.ledare.layout.layout import Gap, Layout, NativeRows, auto, row, tap
from ic.ledare.layout.routing.metric import ConstraintError, RowGap
from ic.ledare.layout.routing.pictures import draw, expand, mirror_y, parse
from ic.ledare.layout.routing.pictures.expansion import _alike
from ic.ledare.pdk import pdk as pdks
from ic.ledare.schematic.intents import CommonCentroid
from ic.ledare.schematic.schematic import Block, Netlist, ground, inout

_PDKS = ("gf180mcuD", "sky130A")

# M1 in a and d, M2 in b and c, a tap row between b and c, each row the
# image of its own: a's drains are collected on a track below it and d's
# on its image above it, both fed to C, which pairs their vias; a's
# sources on a track below it too, which has no image, so the gap between
# a and b needs room for two tracks and its image, between c and d, for
# one. Nothing that the declaration pairs fixes b or c, which stand where
# the gaps either side of them let them, as the DAC's middle tap rows do.
PICTURE = """
a       [                               ]          # M1 M1 M1 M1
           o1.sd↓ ━━━━━━━━━━━━━━ o1.sd↓ •━━━━━━•
           vss.sd↓ ━━━━━━━━━━━━ vss.sd↓        ║
b       [                               ]      ║   # M2 M2 M2 M2
vss     [───────────── vss ─────────────]      ║
c       [                               ]      ║   # M2 M2 M2 M2
                                               ║
           o1.sd↑ ━━━━━━━━━━━━━━ o1.sd↑ •━━━━━━•
d       [                               ]          # M1 M1 M1 M1
"""

SYMMETRY = (mirror_y(a="d", b="c", within=("a", "d")),)


def _block(pdk: pdks.Pdk) -> Block:
    """M1 and M2 a common-centroid pair, eight fingers each."""
    core = pdk.device_class("core")
    device = core.nmos(w=units.um(8), l=core.min_length_nm, fingers=8)
    netlist = Netlist()
    netlist.add("M1", device, d="o1", g="i", s="vss", b="vss")
    netlist.add("M2", device, d="o2", g="i", s="vss", b="vss")
    netlist.add_intents(CommonCentroid(members=("M1", "M2")))
    return netlist.build(
        "image_gaps", [inout("o1"), inout("o2"), inout("i"), ground("vss")]
    )


def _placed(pdk: pdks.Pdk, gaps: Sequence[Gap] = (auto,) * 4) -> Layout:
    layout = Layout(_block(pdk), pdk)
    layout.place_rows(
        row("M1 M1 M1 M1", name="a", sd="down"),
        row("M2 M2 M2 M2", name="b", sd="up"),
        tap("vss", name="vss"),
        row("M2 M2 M2 M2", name="c", sd="down"),
        row("M1 M1 M1 M1", name="d", sd="up"),
        gaps=gaps,
    )
    return layout


def _rows(layout: Layout) -> NativeRows:
    native = layout.native_rows
    assert native is not None
    return native


def _draw(layout: Layout) -> None:
    native = _rows(layout)
    expansion = expand(parse(PICTURE), native, name="image_gaps", symmetry=SYMMETRY)
    draw(layout, expansion, native)


def _gaps(native: NativeRows) -> tuple[int, ...]:
    rows = native.rows
    return tuple(u.envelope.y0 - v.envelope.y1 for u, v in zip(rows, rows[1:]))


class ImageGapsTest(unittest.TestCase):
    drawn: dict[str, Layout]

    @classmethod
    def setUpClass(cls) -> None:
        cls.drawn = {}
        for name in _PDKS:
            layout = _placed(pdks.load(name))
            _draw(layout)
            cls.drawn[name] = layout

    def test_the_room_is_one_sides(self) -> None:
        # The rows pinned where auto places them: the room that the
        # constraints need there is wider between a and b than between its
        # image, c and d.
        for name in _PDKS:
            with self.subTest(pdk=name):
                pdk = pdks.load(name)
                with self.assertRaises(ConstraintError) as caught:
                    _draw(_placed(pdk, _gaps(_rows(_placed(pdk)))))
                room = caught.exception.room
                assert room is not None and room.gaps is not None
                self.assertGreater(room.gaps[0].least, room.gaps[3].least)

    def test_derived_gaps_are_their_own_images(self) -> None:
        # The gap between c and d as wide as its image's, which two tracks
        # need, and b and c each as far from the tap row: before draw
        # widened images together, 1535 against 250 nm on gf180mcuD and 990
        # against 375 nm on sky130A.
        for name, layout in self.drawn.items():
            with self.subTest(pdk=name):
                gaps = _gaps(_rows(layout))
                self.assertEqual(gaps, gaps[::-1])
                placed = _gaps(_rows(_placed(pdks.load(name))))
                self.assertGreater(gaps[0], placed[0])

    def test_a_matched_group_across_them_keeps_its_centroids(self) -> None:
        # The check of mirrored rows passes M1 and M2, in unequal shares
        # across each of the gaps that the declaration pairs, as the pairs
        # widen together: at gaps one side's, their centroids stood 642.5
        # nm apart on gf180mcuD and 307.5 nm on sky130A.
        for name, layout in self.drawn.items():
            with self.subTest(pdk=name):
                found = fingers(layout.cell, layout.schematic.package)
                centroids = set()
                for member in ("M1", "M2"):
                    own = [f.channel for f in found if f.device == member]
                    area = sum(c.area for c in own)
                    centroids.add(sum(c.area * (c.y0 + c.y1) / 2 for c in own) / area)
                self.assertEqual(len(centroids), 1, centroids)


class AlikeTest(unittest.TestCase):
    # A room's gaps, as placed and as least: a to b pinned at 500 nm, the
    # image of c to d, which the layout lets widen; b to vss and vss to c
    # each alone.
    GAPS = (
        RowGap("a", "b", placed=500, least=500, free=False),
        RowGap("b", "vss", placed=135, least=400, free=True),
        RowGap("vss", "c", placed=135, least=135, free=True),
        RowGap("c", "d", placed=210, least=300, free=True),
    )
    TOGETHER = ([0, 3], [1], [2])

    def test_a_free_gap_widens_to_its_pinned_image(self) -> None:
        # c to d as wide as a to b, which stays as placed; a gap alone as
        # its room asks.
        self.assertEqual(_alike(self.GAPS, self.TOGETHER), (500, 400, 135, 500))

    def test_a_pinned_gap_is_held_where_its_image_needs_more(self) -> None:
        # a to b placed 520 nm apart, past its least, as the rules can
        # place a pinned gap wider than stated, and c to d's room past it:
        # c to d widens to its own room, and a to b, which the layout pins,
        # stays as placed.
        pinned = replace(self.GAPS[0], placed=520)
        gaps = (pinned, *self.GAPS[1:3], replace(self.GAPS[3], least=800))
        self.assertEqual(_alike(gaps, self.TOGETHER), (520, 400, 135, 800))


if __name__ == "__main__":
    unittest.main()
