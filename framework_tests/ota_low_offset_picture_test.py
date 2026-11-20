"""Ledare's pictures, routing and lowering on the low-offset OTA's picture,
its layout (blocks/ota/ota_low_offset_layout.py): its symmetry check's
report, what explain shows of the overlay, that draw() lowers it once and
the orders that its solve takes, that names move nothing, and that it
keeps its routing through every edit that the edit tools accept.

The block's own layout tests are in
blocks/ota/ota_low_offset_layout_test.py.
"""

import unittest
from collections.abc import Mapping, Sequence
from unittest import mock

from blocks.ota import ota_low_offset_layout, ota_low_offset_parameters
from blocks.ota.ota import ota
from blocks.ota.ota_low_offset_layout import (
    COLUMNS,
    ROUTING,
    SYMMETRY,
    TECHNIQUES,
    draw_ota_low_offset,
    place_ota_low_offset,
    routing,
    techniques,
)
from blocks.ota.ota_pb2 import OtaParameters
from ledare.layout.layout import Layout, NativeRows, parameters_single_cuts
from ledare.layout.routing import lowered
from ledare.layout.routing.pictures import (
    Expansion,
    Picture,
    Symmetry,
    draw,
    expand,
    overlay,
    parse,
)
from ledare.layout.routing.pictures.testing import (
    Composition,
    assert_edits_keep_routing,
    completed_digest,
)
from ledare.layout.routing.renaming import (
    drawn,
    fingerprints,
    relabelled_fingerprints,
    relabelled_statements,
    relabelling,
)
from ledare.pdk import pdk as pdks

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

# By PDK: how many orders draw()'s one lowering takes of those that the
# picture leaves out, and their digest, which the failure lists to re-pin:
# each pair of drawn objects that the differences prove apart on no side, a
# row's own objects among them, with any relation that keeps them apart, by
# the IR's rule (decisions/authored_routing.md, "A picture's layout
# completes its orders in the lowering's solve, ..."), on the rows where the
# solve puts their gaps: on gf180mcuD 80 and on sky130A 34, the 35 and 14
# that the picture's rule, the relations that the picture draws, took,
# below, and 45 and 20 of pairs that it related not, by line, 39 and 18 of
# them against the rows' own objects. On gf180mcuD: 28 by line, on m1 and m2,
# the bias row's tail collector below the second pair's, each pair's out
# and x escapes below its gates' accesses, the loads' collectors against
# vdd's landings on their rails, out's landing below one of them, and the
# feed's vias and runs below vss's landings on the pairs' rail; and 7 left
# to right at the inputs' crossing on the tracks i0 to i3, on m2, between
# its runs and vias and the first pair's inputs' accesses. On sky130A:
# the loads' collectors' vias against vdd's landings, by line on m1, and 4
# of those at the crossing.
# On gf180mcuD the rooms of the end pads add candidates of their own
# (decisions/authored_routing.md, "The lowering keeps the room of the end
# pad ..."), which the count and the digest pin with the rest: 100, and 86
# since the rooms read the metal at G13's far stations.
DRAWS = {
    "gf180mcuD": (86, "42f1dd76491dbb04"),
    "sky130A": (34, "ce439bbf202d2e1e"),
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
        # On each PDK, in one lowering, whose solve derives the least gaps
        # at which its constraints hold with the orders that it takes
        # (DRAWS). The expansion orders the accesses of the upper row's
        # gates below the crossing's tracks on the line above them, as it
        # orders an item below every item that faces it on the nearest line
        # above it: when it ordered only the first that it found there, the
        # accesses' orders against the crossing's vias on their columns, a
        # pad and a spacing apart, were left to draw. All of the orders that
        # the solve takes, by a digest of the sorted list, which the failure
        # lists to re-pin.
        for name, (count, digest) in DRAWS.items():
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
                    "ledare.layout.routing.pictures.expansion.lower",
                    wraps=lowered.lower,
                )
                with counted as lower:
                    result = draw_ota_low_offset(layout)
                self.assertEqual(lower.call_count, 1)
                self.assertEqual(len(result.completed), count)
                got, listed = completed_digest(result.completed)
                self.assertEqual(got, digest, listed)

    def test_reversed_names_draw_the_same(self) -> None:
        # The lowering draws the picture's graph the same whatever its
        # objects are called (ledare/layout/routing/renaming.py), on the
        # rows where the block's gaps put them, stated, so that the graph
        # lowers on them as drawn, with the block's techniques stated as
        # draw states them: the lowering keeps the routing off the pair's
        # gates, which x's and out's m3 columns fit beside only at the
        # least space on gf180mcuD.
        pdk = pdks.load(LOWERED)
        p = params(LOWERED)
        gaps = drawn_gaps(LOWERED)

        def placed() -> tuple[Layout, NativeRows]:
            layout = Layout(ota(p, pdk), pdk)
            native = place_ota_low_offset(layout, gaps)
            layout.state(*techniques(LOWERED))
            return layout, native

        layout, native = placed()
        expansion = expand(
            routing(),
            native,
            name="ota_low_offset",
            symmetry=SYMMETRY,
            techniques=techniques(LOWERED),
        )
        first, renamed = fingerprints(placed, drawn(layout, expansion, native))
        self.assertEqual(renamed, first)

    def test_relabelled_columns_and_lines_draw_the_same(self) -> None:
        # The pictures' columns and lines relabelled so that their names
        # sort the other way round, in ROUTING and COLUMNS alike, the
        # declarations' with them, draw the same layout
        # (ledare/layout/routing/renaming.py), with the block's
        # techniques.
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
            # The techniques that name vias (`no_end_pads`' `at`) named as
            # the relabelled picture names them.
            expansion = expand(
                overlay(parse(below), parse(top)),
                native,
                name="ota_low_offset",
                symmetry=symmetry,
                techniques=relabelled_statements(techniques(LOWERED), names),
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
