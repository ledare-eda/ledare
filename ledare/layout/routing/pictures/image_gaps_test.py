"""Gaps that a picture's declarations keep each other's images are held
equal where draw derives them: placed equal before it first lowers, a
pinned one holding the others as wide as it is placed, and held equal in
the room that it widens by, though alone that room is one side's. So the
rows stand as their images do, and a matched group that the check of
mirrored rows passes, in rows of unequal shares across those gaps, keeps
its centroids together (pictures.md, "Symmetry"). The current DAC's
array, whose derived gaps came to 745 against 625 nm and 995 against
1115 nm either side of its middle on gf180mcuD by a room alone, is a
block's (framework_tests)."""

from __future__ import annotations

import re
import unittest
from collections.abc import Sequence

from ledare import units
from ledare.layout.fingers import fingers
from ledare.layout.layout import (
    Alike,
    Gap,
    Layout,
    LayoutError,
    NativeRows,
    _gaps_alike,
    alike,
    at_least,
    auto,
    no_end_pads,
    row,
    tap,
)
from ledare.layout.routing.lowered import objects_of, room
from ledare.layout.routing.lowering.metric import ConstraintError
from ledare.layout.routing.pictures import (
    PictureError,
    draw,
    expand,
    mirror_y,
    parse,
)
from ledare.layout.routing.pictures.expansion import _gaps_together
from ledare.pdk import pdk as pdks
from ledare.schematic.intents import CommonCentroid
from ledare.schematic.schematic import Block, Netlist, ground, inout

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
    # The rooms of the end pads move what the test measures, which
    # is not their subject (decisions/routing.md, "The
    # lowering keeps the room of the end pad ...").
    layout.state(no_end_pads(why="the test's subject isn't the rooms"))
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

    def test_the_room_holds_images_equal_where_alone_it_is_one_sides(
        self,
    ) -> None:
        # On the rows as auto places them, the least room for the picture's
        # orders is wider between a and b than between its image, c and d;
        # with the gaps that the declaration pairs held equal, the two are
        # one width, as are b to vss and vss to c.
        for name in _PDKS:
            with self.subTest(pdk=name):
                layout = _placed(pdks.load(name))
                native = _rows(layout)
                picture = parse(PICTURE)
                expansion = expand(
                    picture, native, name="image_gaps", symmetry=SYMMETRY
                )
                together = _gaps_together(picture, expansion, native)
                self.assertEqual(sorted(together), [[0, 3], [1, 2]])
                # Held equal, as draw states them, each gap by its two rows.
                names = [r.declaration.name for r in native.rows]
                held = layout.snapshot().state(
                    *(
                        alike(
                            *(
                                (
                                    names[native.adjacent[k][0]],
                                    names[native.adjacent[k][1]],
                                )
                                for k in images
                            ),
                            why="the test's subject",
                        )
                        for images in together
                    )
                )
                found = {
                    stated: room(
                        snapshot,
                        expansion.graph,
                        native.pins,
                        objects_of(native),
                    )
                    for stated, snapshot in ((False, layout.snapshot()), (True, held))
                }
                least = {}
                for held, fit in found.items():
                    assert fit is not None and fit.gaps is not None
                    least[held] = [g.least for g in fit.gaps]
                self.assertGreater(least[False][0], least[False][3])
                self.assertEqual(least[True][0], least[True][3])
                self.assertEqual(least[True][1], least[True][2])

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

    def test_draw_states_the_gaps_that_it_holds_equal(self) -> None:
        # Each set of gaps that the declaration keeps each other's images,
        # each gap by its two rows, stated of the layout (`Alike`), which
        # the lowering reads: a to b with c to d, b to vss with vss to c.
        for name, layout in self.drawn.items():
            with self.subTest(pdk=name):
                stated = [s for s in layout._stated if isinstance(s, Alike)]
                self.assertEqual(
                    sorted(s.gaps for s in stated),
                    [(("a", "b"), ("c", "d")), (("b", "vss"), ("vss", "c"))],
                )
                self.assertEqual(
                    {s.why for s in stated},
                    {"the picture's declarations keep the gaps each other's images"},
                )

    def test_the_cell_records_the_gaps_held_equal_as_they_stand(self) -> None:
        # What finish records in the cell, which the sign-off reads: each
        # gap's width as the rows stand, which draw placed equal.
        for name, layout in self.drawn.items():
            with self.subTest(pdk=name):
                recorded = _gaps_alike(layout.native_rows, layout._stated)
                found = sorted(recorded, key=lambda s: s.gaps)
                self.assertEqual(
                    [tuple((u, v) for u, v, _ in s.gaps) for s in found],
                    [(("a", "b"), ("c", "d")), (("b", "vss"), ("vss", "c"))],
                )
                gaps = _gaps(_rows(layout))
                self.assertEqual(
                    [tuple(w for _, _, w in s.gaps) for s in found],
                    [(gaps[0], gaps[3]), (gaps[1], gaps[2])],
                )

    def test_gaps_held_equal_are_two_adjacent_rows_each(self) -> None:
        # A gap is named by the row above it and the row below it, two
        # adjacent rows, and a statement holds two gaps or more, each once,
        # for a reason.
        layout = _placed(pdks.load("gf180mcuD"))
        why = "the test's subject"
        for gaps, refused in (
            ((("a", "b"), ("b", "c")), "b and c aren't two adjacent rows"),
            ((("a", "b"), ("vss", "b")), "vss and b aren't two adjacent rows"),
            ((("a", "b"), ("c", "e")), "c and e aren't two adjacent rows"),
        ):
            with self.subTest(gaps=gaps):
                with self.assertRaisesRegex(LayoutError, re.escape(refused)):
                    layout.state(alike(*gaps, why=why))
        for gaps, said, refused in (
            ((("a", "b"),), why, "name two gaps or more"),
            ((("a", "b"), ("a", "b")), why, "names a to b twice"),
            ((("a", "b"), ("c", "d")), " ", "say why"),
        ):
            with self.subTest(gaps=gaps, why=said):
                with self.assertRaisesRegex(LayoutError, re.escape(refused)):
                    alike(*gaps, why=said)
        layout.state(alike(("a", "b"), ("c", "d"), why=why))

    def test_a_matched_group_across_them_keeps_its_centroids(self) -> None:
        # The check of mirrored rows passes M1 and M2, in unequal shares
        # across each of the gaps that the declaration pairs, as the pairs
        # widen together: at gaps one side's, their centroids stood 642.5
        # nm apart on gf180mcuD and 307.5 nm on sky130A.
        for name, layout in self.drawn.items():
            with self.subTest(pdk=name):
                self.assertEqual(len(_centroids(layout)), 1, _centroids(layout))


# The gap between a and b pinned at what room its two tracks take, PDK by
# PDK; its image, between c and d, takes one track's.
_PINNED = {"gf180mcuD": 1600, "sky130A": 1000}


# Images that the layout lets widen, placed apart by the authors'
# at_least, each wide enough for the routing, so that no room widens them:
# on gf180mcuD for its rooms along their lines too, as the pads' line ends
# come before the lengths; on sky130A for the lengths' trade too, which
# widens a to b and its image from 1000 to 1030 nm, as the wire and the
# box's width that it saves outweigh K = 100 times the 60 nm of height.
_APART = {"gf180mcuD": (1825, 700), "sky130A": (1030, 600)}


class PlacedImagesTest(unittest.TestCase):
    def test_free_images_placed_apart_stand_as_wide_as_the_widest(self) -> None:
        # a to b at least 1825 nm (1030 on sky130A), c to d at least 700
        # (600), so that the routing fits as placed: draw places c to d as
        # wide as a to b before it first lowers. Drawn as placed, M1's and
        # M2's centroids stood 450 nm apart on gf180mcuD and 200 nm on
        # sky130A, which the check of mirrored rows passed.
        for name in _PDKS:
            with self.subTest(pdk=name):
                upper, lower = _APART[name]
                gaps = (at_least(upper), auto, auto, at_least(lower))
                layout = _placed(pdks.load(name), gaps)
                _draw(layout)
                found = _gaps(_rows(layout))
                self.assertEqual((found[0], found[3]), (upper, upper))
                self.assertEqual(len(_centroids(layout)), 1, _centroids(layout))


class PinnedImageTest(unittest.TestCase):
    def test_a_free_gap_stands_as_wide_as_its_pinned_image(self) -> None:
        # a to b pinned, c to d at least 600 nm, where its track fits, so
        # that no room widens it: draw places it as wide as a to b. The
        # check of mirrored rows passes M1 and M2, as a pinned gap holds its
        # images; where c to d stood at 600 nm, their centroids stood 500 nm
        # apart on gf180mcuD and 200 nm on sky130A.
        for name in _PDKS:
            with self.subTest(pdk=name):
                layout = _placed(
                    pdks.load(name), (_PINNED[name], auto, auto, at_least(600))
                )
                pinned = _gaps(_rows(layout))[0]
                _draw(layout)
                gaps = _gaps(_rows(layout))
                self.assertEqual((gaps[0], gaps[3]), (pinned, pinned))
                self.assertEqual(len(_centroids(layout)), 1, _centroids(layout))

    def test_a_free_gap_that_needs_more_than_its_pinned_image_is_refused(
        self,
    ) -> None:
        # c to d pinned at 600 nm, where its track fits; a to b's two tracks
        # need more, but draw holds it as wide as its pinned image, so no
        # room fits: the error says so, and that both may widen.
        for name in _PDKS:
            with self.subTest(pdk=name):
                layout = _placed(pdks.load(name), (auto, auto, auto, 600))
                with self.assertRaisesRegex(
                    ConstraintError,
                    re.escape("(draw holds a to b as wide as c to d: ")
                    + ".*"
                    + re.escape("Let both widen (auto), or state both"),
                ):
                    _draw(layout)

    def test_a_free_gap_placed_wider_than_its_pinned_image_is_refused(
        self,
    ) -> None:
        # c to d at least 1800 nm, a to b pinned at 1600: draw can't hold c
        # to d as wide as a to b.
        pdk = pdks.load("gf180mcuD")
        layout = _placed(pdk, (1600, auto, auto, at_least(1800)))
        with self.assertRaisesRegex(
            PictureError,
            re.escape(
                "the gap c to d is placed 1800 nm apart (by the rules, or by its "
                "at_least), wider than its image under the picture's symmetry, a "
                "to b, which the layout pins at 1600 nm: state that one at least "
                "1800 nm, or let it widen (auto)"
            ),
        ):
            _draw(layout)

    def test_images_pinned_at_different_widths_are_refused(self) -> None:
        pdk = pdks.load("gf180mcuD")
        layout = _placed(pdk, (1600, auto, auto, 1700))
        with self.assertRaisesRegex(
            PictureError,
            re.escape(
                "the picture's declarations keep the gaps a to b 1600 nm, c to d "
                "1700 nm each other's images, but the layout places them at "
                "different widths, which it pins: state both 1700 nm, or each at least "
                "1700 nm"
            ),
        ):
            _draw(layout)


def _centroids(layout: Layout) -> set[float]:
    """M1's and M2's centroids across y, nm, as their channels place them."""
    found = fingers(layout.cell, layout.schematic.package)
    centroids = set()
    for member in ("M1", "M2"):
        own = [f.channel for f in found if f.device == member]
        area = sum(c.area for c in own)
        centroids.add(sum(c.area * (c.y0 + c.y1) / 2 for c in own) / area)
    return centroids


if __name__ == "__main__":
    unittest.main()
