"""A matched group whose members stand in several rows in unequal shares,
across a gap that the lowering derives, is refused unless a declaration
pairs each such gap with an image that moves the members' centroids back:
else the gap it derives moves them apart, as a declaration over the mirror
bank's middle rows alone let it (pictures.md, "Symmetry"). The mirror
bank's own declaration, which holds its array, is a block's
(ic/framework_tests)."""

from __future__ import annotations

import re
import unittest
from collections.abc import Sequence
from dataclasses import replace

from ic.ledare import units
from ic.ledare.layout.layout import Gap, Layout, NativeRows, auto, row, tap
from ic.ledare.layout.routing.pictures import (
    Expansion,
    PictureError,
    Symmetry,
    draw,
    expand,
    mirror_y,
    parse,
)
from ic.ledare.pdk import pdk as pdks
from ic.ledare.schematic.intents import CommonCentroid
from ic.ledare.schematic.schematic import Block, Netlist, ground, inout


def _block(pdk: pdks.Pdk, apart: bool) -> Block:
    """M1 and M2 a common-centroid pair, and with ``apart`` M3 too, in no
    group."""
    core = pdk.device_class("core")
    device = core.nmos(w=units.um(2), l=core.min_length_nm, fingers=2)
    netlist = Netlist()
    netlist.add("M1", device, d="o1", g="i", s="vss", b="vss")
    netlist.add("M2", device, d="o2", g="i", s="vss", b="vss")
    if apart:
        netlist.add("M3", device, d="o3", g="i", s="vss", b="vss")
    netlist.add_intents(CommonCentroid(members=("M1", "M2")))
    nets = ("o1", "o2", "o3", "i") if apart else ("o1", "o2", "i")
    return netlist.build("pair", [*(inout(net) for net in nets), ground("vss")])


def _drawn(
    places: Sequence[str],
    gap: Gap = auto,
    symmetry: Sequence[Symmetry] = (),
    *,
    paired: bool = False,
) -> None:
    """Draw a picture of the rows alone, a, b, ... from the top, which hold
    ``places``, ``gap`` apart, above a tap row: what the check reads is
    their places and the gaps. ``paired``: as if the picture drew points in
    the rows that each declaration pairs, as the mirror bank's does."""
    draw(*_prepared(places, gap, symmetry, paired=paired))


def _prepared(
    places: Sequence[str],
    gap: Gap = auto,
    symmetry: Sequence[Symmetry] = (),
    *,
    paired: bool = False,
) -> tuple[Layout, Expansion, NativeRows]:
    """`_drawn`'s layout, the picture's expansion and the rows, to draw."""
    names = "abcd"[: len(places)]
    picture = "".join(f"{n:<8}[                  ]\n" for n in names)
    picture += "vss     [────── vss ───────]\n"
    pdk = pdks.load("gf180mcuD")
    layout = Layout(_block(pdk, any("M3" in p for p in places)), pdk)
    native: NativeRows = layout.place_rows(
        *(
            row(p, name=n, sd="down" if k % 2 == 0 else "up")
            for k, (n, p) in enumerate(zip(names, places, strict=True))
        ),
        tap("vss", name="vss"),
        gaps=[*(gap for _ in places[1:]), auto],
    )
    expansion = expand(parse(picture), native, name="pair", symmetry=symmetry)
    if paired:
        expansion = replace(
            expansion, symmetry=tuple((d, 1, own) for d, _, own in expansion.symmetry)
        )
    return layout, expansion, native


class MirroredRowsTest(unittest.TestCase):
    def test_unequal_shares_across_a_free_gap_need_a_declaration(self) -> None:
        # M1's places both in a, M2's one in a and one in b: the gap between
        # them moves M2's centroid against M1's.
        with self.assertRaisesRegex(
            PictureError,
            re.escape(
                "M1/M2 stand in rows a to b in unequal shares, and the lowering "
                "derives the gap a to b, which could move the members' "
                "centroids apart"
            )
            + r".*state that gap, .*within=\('a', 'b'\)",
        ):
            _drawn(("M1 M2 M1", "M2"))

    def test_a_declaration_that_maps_nothing_holds_nothing(self) -> None:
        # M1 in a and c, M2 twice in b: a and c are each other's images, b
        # its own, but the picture draws no point for the declaration to
        # pair, so nothing keeps the gaps images.
        with self.assertRaisesRegex(
            PictureError, re.escape("derives the gaps a to b, b to c, which")
        ):
            _drawn(("M1", "M2 M2", "M1"), symmetry=(mirror_y(a="c"),))

    def test_a_refused_picture_leaves_the_cell_unmarked(self) -> None:
        # The picture declares itself its own image top to bottom as a
        # whole (mirror_y without within or frame), which marks the cell so
        # for its fill once its lowering draws: refused before that, as the
        # declaration maps nothing, it leaves the cell unmarked.
        layout, expansion, native = _prepared(
            ("M1", "M2 M2", "M1"), symmetry=(mirror_y(a="c"),)
        )
        with self.assertRaisesRegex(PictureError, "derives the gaps a to b"):
            draw(layout, expansion, native)
        self.assertFalse(layout.cell.top_to_bottom)

    def test_a_declaration_over_the_rows_pairs_their_gaps(self) -> None:
        # The gap a to b moves M1's centroid against M2's by half its
        # change, and its image, b to c, as much back.
        _drawn(("M1", "M2 M2", "M1"), symmetry=(mirror_y(a="c"),), paired=True)

    def test_a_declaration_about_another_middle_holds_nothing(self) -> None:
        # The group in a to c, the declaration's axis between b and c: it
        # pairs a to b with c to d, below which M1 has half of its places
        # and M2 all of its, and b to c with itself, below which M1 has half
        # and M2 none.
        with self.assertRaisesRegex(
            PictureError, re.escape("derives the gaps a to b, b to c, c to d, which")
        ):
            _drawn(
                ("M1", "M2 M2", "M1", "M3"),
                symmetry=(mirror_y(a="d", b="c"),),
                paired=True,
            )

    def test_unlike_places_in_a_row_and_its_image_hold_nothing(self) -> None:
        with self.assertRaisesRegex(PictureError, "unequal shares"):
            _drawn(("M1 M2 M1", "M2"), symmetry=(mirror_y(a="b"),), paired=True)

    def test_a_stated_gap_holds_them(self) -> None:
        _drawn(("M1 M2 M1", "M2"), 1000)

    def test_equal_shares_need_none(self) -> None:
        # Half of each member's places in each row: no gap moves their
        # centroids apart.
        _drawn(("M1 M2", "M2 M1"))


if __name__ == "__main__":
    unittest.main()
