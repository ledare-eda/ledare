"""Ledare's pictures, routing and lowering on the low-offset OTA's picture,
its layout (ic/blocks/ota/ota_low_offset_layout.py): its symmetry check's
report, what explain shows of the overlay, the lowerings that draw() makes
and the orders that it completes, that names move nothing, and that it
keeps its routing through every edit that the edit tools accept.

The block's own layout tests are in
ic/blocks/ota/ota_low_offset_layout_test.py.
"""

import unittest
from collections.abc import Mapping, Sequence
from unittest import mock

from ic.blocks.ota import ota_low_offset_layout, ota_low_offset_parameters
from ic.blocks.ota.ota import ota
from ic.blocks.ota.ota_low_offset_layout import (
    COLUMNS,
    ROUTING,
    SYMMETRY,
    TECHNIQUES,
    draw_ota_low_offset,
    place_ota_low_offset,
    routing,
)
from ic.blocks.ota.ota_pb2 import OtaParameters
from ic.ledare.layout.layout import Layout, NativeRows, parameters_single_cuts
from ic.ledare.layout.routing import lowering
from ic.ledare.layout.routing.pictures import (
    Expansion,
    Picture,
    Symmetry,
    draw,
    expand,
    overlay,
    parse,
)
from ic.ledare.layout.routing.pictures.testing import (
    Composition,
    assert_edits_keep_routing,
    completed_digest,
)
from ic.ledare.layout.routing.renaming import (
    drawn,
    fingerprints,
    relabelled_fingerprints,
    relabelling,
)
from ic.ledare.pdk import pdk as pdks

PDKS = ota_low_offset_parameters.PROCESSES

# The tests that lower the picture again under other names do so on
# gf180mcuD alone: a lowering takes 3 s there and 10 s on sky130A, and
# what they check doesn't depend on the PDK.
LOWERED = "gf180mcuD"


def params(name: str) -> OtaParameters:
    return ota_low_offset_parameters.parameters(name)


def expanded(name: str) -> Expansion:
    pdk = pdks.load(name)
    layout = Layout(ota(params(name), pdk), pdk)
    return expand(
        routing(),
        place_ota_low_offset(layout),
        name="ota_low_offset",
        symmetry=SYMMETRY,
        techniques=TECHNIQUES,
    )


# Where one of X and O ends on its track and the other goes on, which the
# half turn of the two tracks reports, and out's port, which has no image.
ASYMMETRIC = (
    "landing.O.out_top has no image (mirror_x 0); landing.O.out_top is drawn "
    "unlike its image landing.X.x_top (half_turn 1)",
    "landing.X.x_top has no image (mirror_x 0); landing.O.out_top is drawn "
    "unlike its image landing.X.x_top (half_turn 1)",
    "landing.O.out2 has no image (mirror_x 0); landing.O.out2 is drawn "
    "unlike its image landing.X.x2 (half_turn 5)",
    "landing.X.x2 has no image (mirror_x 0); landing.O.out2 is drawn unlike "
    "its image landing.X.x2 (half_turn 5)",
    "port @out on wire.O.out_low-out1 (out) has no image (mirror_x 0)",
)

# What explain lists of where COLUMNS covers ROUTING, on gf180mcuD: the
# strip of vss over the substrate tap's rail, over x's and out's columns
# there and the rail's name, and G's and P's columns over the pair's
# tracks below its upper row, the rail of the tap row between the pair's
# rows and the lower row's gates' accesses.
COVERED = (
    "  L12C32–82  an m2 run passes over the vss rail and an m3 run, without "
    "connecting\n"
    "  L12C84–86  an m2 run passes over vss, without connecting\n"
    "  L12C88–138  an m2 run passes over the vss rail and an m3 run, without "
    "connecting\n"
    "  L23–27C55  an m3 run passes over 3 m2 runs, the vss rail and a via, "
    "without connecting\n"
    "  L23–27C115  an m3 run passes over 3 m2 runs, the vss rail and a via, "
    "without connecting\n"
)

# By PDK: the lowerings that draw() makes, how many orders it completes,
# and their digest. With every via two cuts but on the nets that its
# parameters state keep single cuts, two lowerings more on gf180mcuD and
# six more on sky130A than while every via was one cut (3 and 4), the
# second cuts' pads needing the rows further apart, a step a lowering. On
# sky130A it then completed two orders more, the landings of vdd's columns
# on their well tap's rail left of vss's on the substrate tap's, which the
# two rails' rows left no room to stand above one another; now it
# completes those that it completes on gf180mcuD. sky130A's outer tap rows
# of two rows of contacts (`_OUTER_CONTACT_ROWS`) took three lowerings off
# its ten: at the rules' least they stand vdd2's and vss2's rails 310 nm
# apart, where one row's stood them 160 nm apart, which the routing
# widened to 505 nm in a step of its own, and the rows beside them reach
# the room that the routing needs in one step, where one row's took two.
# Since G22 (proposals/done/pdk_rules.md), whose matched straps on sky130A
# stand their mcons and m1 inside their ends, five lowerings there, where
# seven.
DRAWS = {
    "gf180mcuD": (5, 2, "62152662e8c47086"),
    "sky130A": (5, 2, "62152662e8c47086"),
}

# How many edits the tools accept on each picture, and what they do.
# Inserted or deleted in ROUTING alone, most lines and columns move it
# against COLUMNS, which overlay() then refuses, as does every edit of
# COLUMNS alone but two. A line inserted beside the inputs' crossing's
# steps (14, 15, 18, 19) takes their ends off their images under the half
# turn about the four tracks; one inserted at 10, between the load's two
# tracks below it, adds an order of X's column left of O's there, which
# only the wires at its ends imply, as one inserted at 26, between the
# pair's upper row's tail track and the tap row below it, does of R's
# column left of Q's. Made alike in both, columns inserted or deleted
# between two named columns on one side of the axis move the named pairs
# outside them and not those inside, so that their centres disagree, which
# the symmetry check finds, as it does moves and swaps that move a column
# off its image. COLUMNS omits unused header names: edits outside its
# drawing can now reach the symmetry check without moving that overlay.
EDITS = """
ROUTING under COLUMNS
  ROUTING: 28 same, 26 symmetry, 133 misaligned
    moves and swaps: 12 symmetry, 43 misaligned
    symmetry: insert_columns 140-148 151-157, delete_columns 140-142 153 154 156, insert_lines 14 15 18 19, move_column 13>(15-17) 27>(29 30) 143>(141 142) 157>(153-156), swap_columns 13>157
    tolerated: insert_lines 10: wire.X.x_top-x_low left of wire.O.out_low-out1
  COLUMNS: 2 same, 266 misaligned
    moves and swaps: 745 misaligned
  all alike: 13 same, 121 symmetry
    moves and swaps: 55 symmetry
    symmetry: insert_columns 14-55 63-73 75-83 89-97 106-127 135-139, delete_columns 14 16 26 28-30 32 54 56 75 87 89 90 92-96 114 116 136-138, move_column 13>(15-17 153-156) 27>(29 30 33) 31>(29 30 33) 43>(45 46) 55>(57-63) 97>(93-96) 115>(110-114 117) 127>(125 126) 139>(136-138 141 142) 143>(136-138 141 142) 157>(15-17 153-156), swap_columns 13>157 27>31 85>88 139>143
    tolerated: insert_lines 26: wire.R.vss2-vss_pair left of wire.Q.tail1-tail2
"""


class OtaLowOffsetPictureTest(unittest.TestCase):
    maxDiff = None

    def test_symmetric_but_for_x_and_outs_ends_and_the_output(self) -> None:
        for name in PDKS:
            with self.subTest(pdk=name):
                self.assertEqual(expanded(name).asymmetric, ASYMMETRIC)

    def test_explain_shows_the_overlay_over_the_picture(self) -> None:
        # COLUMNS's strip of vss over the substrate tap's rail, which it
        # lands on at S and R, passes over x's and out's columns there;
        # G's and P's columns pass over the tracks between the pair's rows
        # and the accesses of the lower row's gates on their x.
        text = expanded(LOWERED).explain()
        covered = text.split("Where an overlay covers the picture below:\n")[1]
        covered = covered.split("Elements, by line and column:")[0]
        self.assertEqual(covered, COVERED)

    def test_draws(self) -> None:
        # On each PDK: on the rows as near as the rules let them, which the
        # routing doesn't fit; and at the least gaps that its constraints
        # need, where it draws, the proof wanting a few orders left to
        # right between the crossing's diagonal neighbours, which draw
        # completes. The expansion orders the accesses of the upper row's
        # gates below the crossing's tracks on the line above them, as it
        # orders an item below every item that faces it on the nearest line
        # above it: when
        # it ordered only the first that it found there, draw completed the
        # accesses' orders against the crossing's vias on their columns, a
        # pad and a spacing apart, on the nearer rows, and placed the rows
        # once more for the room that they need. All of the completed
        # orders, by a digest of the sorted list, which the failure lists to
        # re-pin.
        for name, (lowerings, count, digest) in DRAWS.items():
            with self.subTest(pdk=name):
                self.assertIn(
                    ("bottom_to_top", ("pair1.inp.gate.access.via", "wire.i1.E-X+6")),
                    [(o.direction, o.items) for o in expanded(name).graph.orders],
                )
                pdk = pdks.load(name)
                layout = Layout(ota(params(name), pdk), pdk)
                # As the block's layout draws it, with the nets that keep
                # single cuts stated.
                layout.state(*parameters_single_cuts(params(name)))
                counted = mock.patch(
                    "ic.ledare.layout.routing.pictures.expansion.lower",
                    wraps=lowering.lower,
                )
                with counted as lower:
                    result = draw_ota_low_offset(layout)
                self.assertEqual(lower.call_count, lowerings)
                self.assertEqual(len(result.completed), count)
                got, listed = completed_digest(result.completed)
                self.assertEqual(got, digest, listed)

    def test_reversed_names_draw_the_same(self) -> None:
        # The lowering draws the picture's graph the same whatever its
        # objects are called (ic/ledare/layout/routing/renaming.py), on the
        # rows where the block's gaps put them, stated, so that the graph
        # lowers on them as drawn.
        pdk = pdks.load(LOWERED)
        p = params(LOWERED)
        gaps = drawn_gaps(LOWERED)

        def placed() -> tuple[Layout, NativeRows]:
            layout = Layout(ota(p, pdk), pdk)
            return layout, place_ota_low_offset(layout, gaps)

        layout, native = placed()
        expansion = expand(routing(), native, name="ota_low_offset", symmetry=SYMMETRY)
        first, renamed = fingerprints(placed, drawn(layout, expansion, native))
        self.assertEqual(renamed, first)

    def test_relabelled_columns_and_lines_draw_the_same(self) -> None:
        # The pictures' columns and lines relabelled so that their names
        # sort the other way round, in ROUTING and COLUMNS alike, the
        # declarations' with them, draw the same layout
        # (ic/ledare/layout/routing/renaming.py).
        pdk = pdks.load(LOWERED)
        p = params(LOWERED)

        def draws(
            texts: Sequence[str],
            symmetry: Sequence[Symmetry],
            names: Mapping[str, str],
        ) -> str:
            layout = Layout(ota(p, pdk), pdk)
            native = place_ota_low_offset(layout)
            below, top = texts
            expansion = expand(
                overlay(parse(below), parse(top)),
                native,
                name="ota_low_offset",
                symmetry=symmetry,
            )
            draw(layout, expansion, native)
            return layout.cell.fingerprint()

        texts = [ROUTING, COLUMNS]
        first, relabelled = relabelled_fingerprints(
            draws, texts, SYMMETRY, relabelling(*texts)
        )
        self.assertEqual(relabelled, first)

    def test_accepted_edits_keep_the_routing(self) -> None:
        for name in PDKS:
            with self.subTest(pdk=name):
                pdk = pdks.load(name)
                native = place_ota_low_offset(Layout(ota(params(name), pdk), pdk))

                def expanded(
                    picture: Picture,
                    symmetry: Sequence[Symmetry],
                    native: NativeRows = native,
                ) -> Expansion:
                    return expand(
                        picture, native, name="ota_low_offset", symmetry=symmetry
                    )

                assert_edits_keep_routing(
                    self,
                    ota_low_offset_layout,
                    [(Composition(("ROUTING",), "COLUMNS"), routing())],
                    expanded,
                    symmetry=SYMMETRY,
                    expected=EDITS,
                )


def drawn_gaps(name: str) -> tuple[int, ...]:
    """The gaps between the rows' envelopes, top to bottom, where the
    block's layout, its gaps auto, draws them."""
    pdk = pdks.load(name)
    drawn = ota_low_offset_layout.ota_low_offset_layout.draw(params(name), pdk)
    native = drawn.native_rows
    assert native is not None
    rows = native.rows
    return tuple(
        rows[i].envelope.y0 - rows[i + 1].envelope.y1 for i in range(len(rows) - 1)
    )


if __name__ == "__main__":
    unittest.main()
