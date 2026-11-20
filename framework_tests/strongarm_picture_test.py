"""Ledare's pictures, routing and lowering on the StrongARM's layout's two
pictures (blocks/strongarm/strongarm_layout.py), the three levels'
and the four tracks', which its parameters choose: their symmetry
checks' reports and explanations, what an overlay refuses after an edit
of the picture below alone, `about=` naming a dotted net, a spacing of
the clock from the outputs stated on the default's picture, as the block
stated it until its dummy switches, and what refuses its pair kept
clear, the orders that draw() completes on each PDK, the four tracks'
ends drawn a spacing of m2 from what faces them, that names move
nothing, and that each keeps its routing through every edit that the
edit tools accept, on both PDKs, but for the edits that change what its
symmetry check finds, which the test pins.

The block's own layout tests are in
blocks/strongarm/strongarm_layout_test.py.
"""

import re
import textwrap
import unittest
from collections.abc import Mapping, Sequence
from unittest import mock

from blocks.strongarm import strongarm_four_tracks_parameters, strongarm_parameters
from blocks.strongarm import strongarm_layout as layout_module
from blocks.strongarm.strongarm import strongarm
from blocks.strongarm.strongarm_layout import (
    FOUR_TRACKS,
    FOUR_TRACKS_SYMMETRY,
    ROUTING,
    SYMMETRY,
    TAIL,
    draw_four_tracks,
    draw_strongarm,
    four_tracks_routing,
    place_strongarm,
    routing,
)
from blocks.strongarm.strongarm_pb2 import StrongArmParameters
from ledare.layout.layout import (
    Gap,
    Layout,
    NativeRows,
    auto,
    parameters_no_matched_enclosures,
    parameters_single_cuts,
)
from ledare.layout.routing import lowered
from ledare.layout.routing.lowering.metric import ConstraintError
from ledare.layout.routing.pictures import (
    Expansion,
    Picture,
    PictureError,
    Symmetry,
    clear,
    draw,
    expand,
    mirror_x,
    overlay,
    parse,
    spacing,
)
from ledare.layout.routing.pictures.editing import insert_lines
from ledare.layout.routing.pictures.testing import (
    Composition,
    assert_edits_keep_routing,
    completed_digest,
)
from ledare.layout.routing.renaming import (
    drawn,
    fingerprints,
    relabelled_fingerprints,
    relabelling,
)
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdks
from tools.python import sharded_unittest

# The clock's metal twice each layer's least spacing from the outputs',
# which the block's pictures stated until its dummy switches' clkb track,
# between the clock's track and the outputs' gate accesses, left it 4.2 to
# 4.5 aF of the clock's coupling into each output to take (the block's
# README, "The clock and the outputs"): a spacing on a real picture.
CLOCK_FROM_OUTPUTS = (spacing("clk", ("outp", "outn"), times=2),)


def params(name: str) -> StrongArmParameters:
    return strongarm_parameters.parameters(name)


def gaps(native: NativeRows) -> list[int]:
    """The gaps between `native`'s rows' envelopes, top to bottom."""
    return [
        upper.envelope.y0 - lower.envelope.y1
        for upper, lower in zip(native.rows, native.rows[1:])
    ]


# How many edits the tools accept on the default's picture, ROUTING under
# TAIL, and what they do, alike on both PDKs.
#
# An edit of ROUTING alone that moves it against TAIL, which composing or
# expanding them refuses, is misaligned: a column inserted or deleted left
# of T, which moves T, or a line among those that TAIL draws on; and so is
# every edit of TAIL alone but one. Made in both alike, as "all alike"
# counts them, they are checked as the others are. The symmetry check
# finds otherwise after these, those left of T made alike:
# - a column inserted or deleted between two named columns on one side of
#   the axis: it moves the named pairs outside it and not those inside, so
#   their centres disagree: N and P's (112 to 117 inserted, 112 and 113
#   deleted; 59 to 63, and 59, 61 and 62, alike), G and H's (118 to 125;
#   46 to 49 and 50 alike), C and D's (131 to 144; 30 to 45, and 38 and
#   39, alike), and K and L's (161, 162);
# - a column inserted or deleted between the rails' arrows and the rows'
#   brackets at either end (163 to 166 inserted, 163 and 165 deleted; 9 to
#   14, and 9 and 11, alike), across which the rails grow, which moves the
#   arrows at that end, or clkb's column there (K, L), off their images;
# - every move and swap of columns that the tools accept, each of which
#   moves a column off its image, with its edge arrow: K or L, clkb's
#   columns, a place or two to either side, N or P a place to either side,
#   and two columns on one side swapped, I's or J's with an outer one
#   (22>49, 125>152) among them.
# A line inserted at 4 or 14 adds an order between two columns that then
# face each other, which the orders before imply only where a column stands
# at its ends; and one inserted at 18, 19 or 20, below the internal nodes'
# step in to their columns within the PMOS row, an order of A's column
# left of G's or N's, which then face each other there. Since the dummy
# switches, the clock's gates are one track, with clkb's below it, and no
# column holds an access of the clock's gate: the swaps of two columns
# between N and T or their images that the tools accept (66>74, 100>108)
# move only the pairs.
EDITS = """
ROUTING under TAIL
  ROUTING: 27 same, 38 symmetry, 47 misaligned
    moves and swaps: 24 symmetry
    symmetry: insert_columns 112-125 131-144 161-166, delete_columns 112 113 163 165, move_column 12>(10 11 14) 63>(62 65) 111>(110 113) 162>(161 164 165), swap_columns 22>49 45>49 66>67 66>70 66>74 67>70 70>74 100>104 100>108 104>107 104>108 107>108 125>129 125>152
    tolerated: insert_lines 4: wire.P.top-upper left of wire.B+1.above-below
    tolerated: insert_lines 14: wire.T.top-pmos+3 left of wire.P.pmos+1-drain
    tolerated: insert_lines 18: wire.A.pmos+5-latch+1 left of wire.G.pmos+4-pmos+7
    tolerated: insert_lines 19: wire.A.pmos+5-latch+1 left of wire.N.pmos+1-drain
    tolerated: insert_lines 20: wire.A.pmos+5-latch+2 left of wire.N.pmos+1-drain
  TAIL: 1 same, 173 misaligned
    moves and swaps: 80 misaligned
  all alike: 8 same, 39 symmetry
    moves and swaps: 24 symmetry
    symmetry: insert_columns 9-14 30-49 59-63, delete_columns 9 11 38 39 50 59 61 62, move_column 12>(10 11 14) 63>(62 65) 111>(110 113) 162>(161 164 165), swap_columns 22>49 45>49 66>67 66>70 66>74 67>70 70>74 100>104 100>108 104>107 104>108 107>108 125>129 125>152
"""


# The same for the four tracks' picture, FOUR_TRACKS under the default's
# TAIL: as for the three levels' picture, but for the crossing's. A line
# inserted among the four tracks (5, 6, 9 or 10) moves the half turn's
# centre half a line off them, so that the steps' bends and the ends that
# they hold lose their images, and the declarations refuse the picture: an
# end needs one. So do the moves of a trunk's column that the three levels
# refuse (63>61, 111>114). An edit of FOUR_TRACKS alone that moves it
# against TAIL is misaligned, as there, and made in both alike it is
# checked as the others are. A column inserted between the steps and the
# axis (84, 85), which would move the axis half a column off the steps,
# the tools refuse, as the three levels' picture's, for the tail band's
# labels below. As there, no swap adds an order.
FOUR_TRACKS_EDITS = """
FOUR_TRACKS under TAIL
  FOUR_TRACKS: 25 same, 42 symmetry, 47 misaligned
    moves and swaps: 26 symmetry
    symmetry: insert_columns 112-125 131-144 161-166, delete_columns 112 113 163 165, insert_lines 5 6 9 10, move_column 12>(10 11 14) 63>(61 62 65) 111>(110 113 114) 162>(161 164 165), swap_columns 22>49 45>49 66>67 66>70 66>74 67>70 70>74 100>104 100>108 104>107 104>108 107>108 125>129 125>152
    tolerated: insert_lines 11: wire.K+3.L3-low+2 left of wire.G.low-pmos+4
    tolerated: insert_lines 16: wire.T.L1-pmos+3 left of wire.P.pmos+1-drain
    tolerated: insert_lines 20: wire.A.pmos+5-latch+1 left of wire.G.pmos+4-pmos+7
    tolerated: insert_lines 21: wire.A.pmos+5-latch+1 left of wire.N.pmos+1-drain
    tolerated: insert_lines 22: wire.A.pmos+5-latch+2 left of wire.N.pmos+1-drain
  TAIL: 1 same, 173 misaligned
    moves and swaps: 80 misaligned
  all alike: 8 same, 39 symmetry
    moves and swaps: 26 symmetry
    symmetry: insert_columns 9-14 30-49 59-63, delete_columns 9 11 38 39 50 59 61 62, move_column 12>(10 11 14) 63>(61 62 65) 111>(110 113 114) 162>(161 164 165), swap_columns 22>49 45>49 66>67 66>70 66>74 67>70 70>74 100>104 100>108 104>107 104>108 107>108 125>129 125>152
"""


class StrongArmPictureTest(unittest.TestCase):
    def test_an_edit_of_routing_alone_names_tail(self) -> None:
        # A line inserted in ROUTING above the tail row and not in TAIL
        # leaves TAIL's lowest via on the row's label, right above the tail's
        # spine, which overlay() refuses, in TAIL's lines, before the tail's
        # collector, which the column no longer rises from, could say that
        # it has no spine.
        lines = textwrap.dedent(ROUTING).strip("\n").split("\n")
        tail = next(i for i, line in enumerate(lines) if line.startswith("tail "))
        with self.assertRaisesRegex(
            PictureError,
            re.escape(
                "line 7, column 87: the overlay's via touches a via below, a line "
                "or a column away"
            ),
        ):
            overlay(parse(insert_lines(ROUTING, tail)), parse(TAIL))

    def test_only_the_crossing_is_asymmetric(self) -> None:
        # The outputs cross on three levels: each steps from the middle one,
        # outp up and outn down, and joins its trunk on its own, so the
        # steps' bends and the trunks' vias are reported. The clock's via to
        # the tail's gate is on the axis, under the tail's column, which TAIL
        # draws over it.
        pdk = pdks.load("gf180mcuD")
        layout = Layout(strongarm(params(pdk.name), pdk), pdk)
        expansion = expand(
            routing(),
            place_strongarm(params(pdk.name), layout),
            name="strongarm",
            symmetry=[SYMMETRY],
        )
        self.assertEqual(
            expansion.asymmetric,
            (
                "bend.G+3.upper has no image",
                "via.P.upper has no image",
                "bend.G+3.mid is drawn unlike its image bend.P+3.mid",
                "via.N.lower has no image",
                "bend.P+3.lower has no image",
            ),
        )

    def test_explain_gives_the_declaration_as_written(self) -> None:
        # The dotted nets are in the mapping, as no keyword can name them.
        pdk = pdks.load("gf180mcuD")
        native = place_strongarm(
            params(pdk.name), Layout(strongarm(params(pdk.name), pdk), pdk)
        )
        expansion = expand(
            routing(),
            native,
            name="strongarm",
            symmetry=[SYMMETRY],
        )
        self.assertIn(
            "\nSymmetry:\n"
            "  mirror_x 0, 32 pairs and 6 points on its axis: "
            'mirror_x({"M1.d": "M10.d"}, inp="inn", outp="outn", A="B", I="J", '
            'C="D", G="H", N="P", E="F", K="L")\n',
            expansion.explain(),
        )

    def test_draws_on_both_pdks(self) -> None:
        # The orders that draw()'s one lowering takes of those that the
        # picture leaves out, by PDK, on the rows where its solve puts their
        # gaps, which are auto: each pair of drawn objects that the
        # differences prove apart on no side, a row's own objects among
        # them, with any relation that keeps them apart, by the IR's rule
        # (decisions/authored_routing.md, "A picture's layout completes its
        # orders in the lowering's solve, ..."), each with its mirror image,
        # 189 on gf180mcuD, 174 by line and 15 left to right, 89 of them
        # against the rows' own objects or what the picture draws no place
        # for, and 82 on sky130A, 61 and 21, 26 so. On both, the PMOS row's internal nodes' collectors below
        # vdd's landings on its rail, on m1 and m2, and the internal nodes'
        # landing columns' tops and the runs to them below those landings
        # and the runs down to them, on m3; the outputs' drain
        # tracks below the internal nodes' accesses in the latch, on m2; and
        # at the crossing, G's via on the middle track left of outp's step,
        # on m2. On gf180mcuD, where the PMOS row reaches past the pair's
        # drains, also the clock's and clkb's gates' collectors against the
        # drains' in the PMOS row, on m1 and m2; the internal node's step in
        # (the run on line 18 to its landing column) below G's via on the
        # gates' channel's track above it and left of the one below it, and
        # clkb's feed from K below the clock's gates' vias, on m2, as it runs
        # on under them (left of them, its first segment's
        # relation, held that segment alone until an order along a run named
        # the run's end); the latch's outputs' drain accesses below M1's and
        # M10's, the clock's jog vias on C and D below those accesses, and the
        # crossing's middle track, G's and H's vias and its runs, above the
        # lower track's and below the upper track's, on m2. C's top is
        # below outn's trunk's foot there, two m2 to m3 vias that the
        # expansion orders on m2, where they face, and left of it on
        # sky130A, where the rows stand nearer. On sky130A also the clock's
        # columns' feet beside the inputs' columns' tops, C's left of E's, on
        # m3, where their pads face, which on gf180mcuD the clock's spacing
        # from the tail's metal (_CLOCK_COLUMNS) keeps apart already; and
        # the latch's gates below the PMOS row's, on m1. Some of them, and
        # all of them by a digest of the sorted list, which the failure lists
        # to re-pin.
        everywhere = [
            ("left_to_right", ("via.G.mid", "wire.G+3.upper-mid"), ("m2",)),
            (
                "bottom_to_top",
                ("wire.drain.N-N+11", "latch.M1.d.sd.access.via"),
                ("m2",),
            ),
            (
                "bottom_to_top",
                ("landing.I+18.pmos+1", "vdd.landing"),
                ("via2", "m2", "m3"),
            ),
        ]
        # On gf180mcuD the rooms of the end pads add candidates of their own
        # (decisions/authored_routing.md, "The lowering keeps the room of the
        # end pad ..."): 209 where 189 were taken before them, 205 since the
        # rooms read the metal at G13's far stations.
        completed = {
            "gf180mcuD": (
                205,
                [
                    *everywhere,
                    # With the rooms of the end pads, their own orders keep
                    # C's jog and N's drain, and I's and G's vias, apart.
                ],
            ),
            "sky130A": (
                82,
                [
                    ("left_to_right", ("via.C.clock", "via.E.clock+1"), ("m3",)),
                    *everywhere,
                    ("left_to_right", ("via.C.jog", "via.N.drain"), ("m3",)),
                    (
                        "bottom_to_top",
                        ("latch.outp.gate.access.via", "pmos.outp.gate.access.via"),
                        ("m1",),
                    ),
                ],
            ),
        }
        digests = {"gf180mcuD": "9dbcc88796f3b442", "sky130A": "05bedcddb20bd188"}
        for pdk_name, (count, among) in completed.items():
            with self.subTest(pdk=pdk_name):
                pdk = pdks.load(pdk_name)
                layout = Layout(strongarm(params(pdk_name), pdk), pdk)
                # As the block's layout draws it, with the nets that keep
                # single cuts stated.
                layout.state(*parameters_single_cuts(params(pdk_name)))
                counted = mock.patch(
                    "ledare.layout.routing.pictures.expansion.lower",
                    wraps=lowered.lower,
                )
                with counted as lower:
                    drawn = draw_strongarm(params(pdk_name), layout)
                self.assertEqual(lower.call_count, 1)
                orders = [(o.direction, o.items, o.layers) for o in drawn.completed]
                self.assertEqual(len(orders), count)
                for order in among:
                    self.assertIn(order, orders)
                # And all of them, by their digest.
                digest, listed = completed_digest(drawn.completed)
                self.assertEqual(digest, digests[pdk_name], listed)

    def test_rows_too_near_report_the_room_that_draws(self) -> None:
        # Rows pinned too near for the picture: the lowering's one solve
        # can't hold there, and its error gives the least gaps at which its
        # constraints would, the orders that the solve stated on the nearer
        # rows among them, at which the picture draws. On gf180mcuD, with
        # the matched rows' taller heads and straps (step 8c of
        # proposals/done/signoff.md) and their first via1s enclosing their
        # cuts by 0.12 um (!317), they need the tail's channel 210 nm wider
        # at G13's relaxed spaces, with the jog's channel at the 1110 nm that
        # its first via1s' pads need too. On sky130A they need the gates'
        # channel 405 nm wider than 500 nm, for clkb's gate track, which
        # stands in it between the clock's and the outputs', as a landing
        # keeps the layer's space from native metal of its own net that it
        # can't join (lowering/graph_rows.rs's `unjoinable`).
        cases = {
            # The tail's channel 1055 nm with the rooms of the end pads
            # (decisions/authored_routing.md, "The lowering keeps the room
            # of the end pad ..."), 925 nm before them; 1225 nm since the
            # rooms read the metal at G13's far stations, the clock's and
            # the outputs' channels 80 and 90 nm wider too.
            "gf180mcuD": (
                (160, 1545, 1110, 160, 715, 160),
                (160, 1625, 1200, 160, 1225, 160),
                (),
            ),
            "sky130A": (
                (65, 500, 695, 65, 300, 65),
                (65, 905, 695, 65, 300, 65),
                (),
            ),
        }
        # How the error's last line starts, on both PDKs: the room of the
        # failed solve.
        start = "More room between the rows would let them all hold"
        for pdk_name, (near, room, less) in cases.items():
            pdk = pdks.load(pdk_name)
            p = params(pdk_name)

            def drawn_at(gaps: Sequence[int]) -> Layout:
                layout = Layout(strongarm(p, pdk), pdk)
                layout.state(*parameters_single_cuts(p))

                def placed(q: StrongArmParameters, at: Layout) -> NativeRows:
                    rows = place_strongarm(q, Layout(at.schematic, at.pdk)).rows
                    # The rows' least spaces, which place_strongarm states in
                    # the layout that it places them in, here another
                    # (_LEAST_ROWS).
                    at.state(*layout_module._LEAST_ROWS.get(at.pdk.name, ()))
                    return at.place_rows(*(r.declaration for r in rows), gaps=gaps)

                with mock.patch.object(layout_module, "place_strongarm", placed):
                    draw_strongarm(p, layout)
                return layout

            with self.subTest(pdk=pdk_name):
                with self.assertRaises(ConstraintError) as caught:
                    drawn_at(near)
                found = caught.exception.room
                assert found is not None and found.gaps is not None
                self.assertEqual(tuple(g.least for g in found.gaps), room)
                last = str(caught.exception).split("\n")[-1]
                self.assertTrue(last.startswith(start), last)
                for gaps_drawn in (room, *less):
                    native = drawn_at(gaps_drawn).native_rows
                    assert native is not None
                    self.assertEqual(tuple(gaps(native)), gaps_drawn)

    def test_auto_gaps_derive_the_least_that_draw(self) -> None:
        # The rows placed as near as the rules let them, auto: draw widens
        # them by the room that the picture's own orders and those that it
        # added that the conflict names need, and draws from scratch; the
        # room of every order that it added on the nearer rows would widen
        # the pair's channel 100 nm more on gf180mcuD and 25 nm on sky130A
        # than the picture draws in. On gf180mcuD, where the gates' channel
        # was bound to at least 1100 nm while the latch's matched outp head
        # left a notch at the 1000 nm that auto derived (step 8c of
        # proposals/done/signoff.md), the first via1s' pads on the matched
        # rows' metal, which enclose their cuts by 0.12 um (!317), widened
        # it to 1410 nm, so it has no bound, and clkb's gate track, which
        # stands in it between the clock's gate track and the outputs'
        # accesses, widened it to 1425 nm, 1330 nm since the reset switches
        # are two fingers, 1400 nm at G13's relaxed spaces and 1290 nm since
        # the orders that the lowering completes keep their objects' own
        # shapes apart alone, not their wires' ends' pads, and on sky130A
        # from 1025 to 1390 nm, and to 905 nm since G22's li around its
        # matched mcons shortened their m1. Since the clock is no longer kept
        # from the outputs, nothing widens the jog's channel past the 860 nm
        # on gf180mcuD (830 nm before G13's relaxed spaces) and 555 nm on
        # sky130A that its own tracks and vias need (1110 and 695 nm with the
        # spacing, test_the_rows_widen_for_the_clocks_spacing); the tail's
        # channel is 1335 nm on gf180mcuD, 1285 nm before G13's relaxed
        # spaces. With the nets that
        # its parameters state keep single cuts,
        # the derived gaps are the least that draw every via two cuts: the
        # gates' channel a grid step narrower, pinned, doesn't draw (the
        # others are as near as the constraints let them be, the first
        # room's from the rules' gaps), and on gf180mcuD the tail's channel
        # a grid step narrower draws with the clock's via one cut. With
        # the GF180MCU tail reduced from 4 to 2 um for the energy budget,
        # its channel derives 1480 nm rather than 1445 nm: the narrower
        # row changes the landing pads' room. On
        # gf180mcuD the gates' channel derives 260 nm wider than the least
        # that draws, 1290 nm, for the rooms that
        # stand along their lines, as the pads' line ends come before the
        # rows' span. The
        # decision allows gaps that aren't the least
        # (decisions/authored_routing.md, "A gap between native rows is
        # pinned, or at least a value, ..."): with M1's and M10's drains two
        # cuts, the channel between the pair and the ground tap row above it
        # on gf180mcuD derived 235 nm, where the rules' 160 nm drew too.
        # With the rooms of the end pads on gf180mcuD the channels derive
        # wider than this account gives: 1810, 1200 and 1715 nm (1705, 1010
        # and 1715 nm before the rooms read the metal at G13's far stations),
        # the pair at the least from vss2 with M1's and M10's drain
        # collectors' ends released (_END_PADS in strongarm_layout.py).
        derived = {
            "gf180mcuD": (100, 1810, 1200, 160, 1715, 160),
            "sky130A": (65, 905, 555, 65, 300, 65),
        }
        # The least gates' channel that draws.
        # On gf180mcuD 1385 nm with the rooms of the end pads, 1290 before;
        # 1625 since the rooms read the metal at G13's far stations.
        least = {"gf180mcuD": 1625, "sky130A": 905}
        for pdk_name, gaps_derived in derived.items():
            with self.subTest(pdk=pdk_name):
                pdk = pdks.load(pdk_name)
                p = params(pdk_name)
                grid = pdk.descriptor.grid_nm

                def drawn_at(gaps: Sequence[Gap]) -> Layout:
                    layout = Layout(strongarm(p, pdk), pdk)
                    layout.state(*parameters_single_cuts(p))

                    def placed(q: StrongArmParameters, at: Layout) -> NativeRows:
                        rows = place_strongarm(q, Layout(at.schematic, at.pdk)).rows
                        # The rows' least spaces, which place_strongarm
                        # states in the layout that it places them in,
                        # here another (_LEAST_ROWS).
                        at.state(*layout_module._LEAST_ROWS.get(at.pdk.name, ()))
                        return at.place_rows(*(r.declaration for r in rows), gaps=gaps)

                    with mock.patch.object(layout_module, "place_strongarm", placed):
                        draw_strongarm(p, layout)
                    return layout

                everywhere: list[Gap] = [auto] * len(gaps_derived)
                native = drawn_at(everywhere).native_rows
                assert native is not None
                self.assertEqual(tuple(gaps(native)), gaps_derived)
                narrower = list(gaps_derived)
                narrower[1] = least[pdk_name]
                drawn_at(narrower)
                narrower[1] -= grid
                with self.assertRaises(ConstraintError):
                    drawn_at(narrower)

    def test_keeps_the_clock_from_the_outputs_as_stated(self) -> None:
        # The clock's metal twice each layer's least spacing from the
        # outputs' (CLOCK_FROM_OUTPUTS), on m2 and m3, holds on both PDKs.
        for pdk_name in strongarm_parameters.PROCESSES:
            with self.subTest(pdk=pdk_name):
                pdk = pdks.load(pdk_name)
                native = place_strongarm(
                    params(pdk_name), Layout(strongarm(params(pdk_name), pdk), pdk)
                )
                expansion = expand(
                    routing(),
                    native,
                    name="strongarm",
                    symmetry=[SYMMETRY],
                    techniques=CLOCK_FROM_OUTPUTS,
                )
                (verdict,) = expansion.techniques
                self.assertEqual(verdict.problems, ())
                self.assertEqual(verdict.layers, ("m2", "m3"))

    def test_the_rows_widen_for_the_clocks_spacing(self) -> None:
        # The block's gaps are auto (place_strongarm), so the lowering
        # widens the rows for the spacing (CLOCK_FROM_OUTPUTS, stated here
        # on the block's picture): the latch's and vss2's, where the clock's
        # jog stands below the outputs' drain tracks, by 140 nm on sky130A
        # and by 250 nm on gf180mcuD (280 nm before G13's relaxed spaces),
        # where the first via1s on the matched rows' metal, whose pads
        # enclose their cuts by 0.12 um (!317), stand there too. The gates'
        # channel, where the clock's gate track stands below the outputs'
        # gate accesses, it widened 140 nm too until the dummy switches,
        # whose clkb gate track stands between the two and sets the channel,
        # 905 nm on sky130A with the spacing and without since G22 (1390 nm
        # before it, 1025 and 885 nm before the dummy switches), and 1290 nm
        # on gf180mcuD (1400 nm before the orders that the lowering completes
        # kept their objects' own shapes apart alone, 1330 nm before G13's
        # relaxed spaces, 1425 nm with one-finger reset switches; 1410 and
        # 1130 nm before the dummy switches). With every via two cuts but on
        # the nets that
        # its parameters state keep single cuts, the tail's channel on
        # gf180mcuD and the gates' on sky130A are wider than with single
        # cuts (875 nm on gf180mcuD), as the derived gaps are
        # (test_auto_gaps_derive_the_least_that_draw). With the spacing and
        # without, top to bottom:
        derived = {
            # The pair at the least from vss2, as the block pins it there
            # on gf180mcuD (_GAPS in strongarm_layout.py).
            "gf180mcuD": (
                (100, 1810, 1450, 160, 1715, 160),
                (100, 1810, 1200, 160, 1715, 160),
            ),
            "sky130A": (
                (65, 905, 695, 65, 300, 65),
                (65, 905, 555, 65, 300, 65),
            ),
        }
        for pdk_name, expected in derived.items():
            with self.subTest(pdk=pdk_name):
                pdk = pdks.load(pdk_name)
                p = params(pdk_name)
                found = []
                for techniques in (CLOCK_FROM_OUTPUTS, ()):
                    layout = Layout(strongarm(p, pdk), pdk)
                    layout.state(*parameters_single_cuts(p))
                    stated = layout_module._CLOCK_COLUMNS.get(pdk_name, ())
                    with mock.patch.dict(
                        layout_module._CLOCK_COLUMNS,
                        {pdk_name: (*stated, *techniques)},
                    ):
                        draw_strongarm(p, layout)
                    assert layout.native_rows is not None
                    found.append(tuple(gaps(layout.native_rows)))
                self.assertEqual(tuple(found), expected)

    def test_its_clock_over_the_pair_keeps_it_from_stating_it_clear(self) -> None:
        # The pair's matching shortfall, "no unrelated conductors" (the block's
        # BUILD.bazel): the clock's columns C and D rise over it, which
        # expand names, on either PDK, as the picture is one text.
        for pdk_name in strongarm_parameters.PROCESSES:
            with self.subTest(pdk=pdk_name):
                pdk = pdks.load(pdk_name)
                p = params(pdk.name)
                native = place_strongarm(p, Layout(strongarm(p, pdk), pdk))
                with self.assertRaisesRegex(
                    PictureError,
                    "^"
                    + re.escape(
                        'clear("pair"): clk\'s m3 column at L24C45 is within '
                        "pair's brackets; clk's m3 column at L24C129 is within "
                        "pair's brackets (pair's brackets, L24–25C15–159, hold the "
                        "metal of M1.d, M10.d, inn, inp, tail and vss only, the "
                        "rows' devices' terminals and bulks and their taps' nets)"
                    )
                    + "$",
                ):
                    expand(
                        routing(),
                        native,
                        name="strongarm",
                        symmetry=[SYMMETRY],
                        techniques=[clear("pair")],
                    )

    def test_about_names_a_dotted_net(self) -> None:
        pdk = pdks.load("gf180mcuD")
        native = place_strongarm(
            params(pdk.name), Layout(strongarm(params(pdk.name), pdk), pdk)
        )
        stated = mirror_x(
            {"M1.d": "M10.d"},
            inp="inn",
            outp="outn",
            A="B",
            I="J",
            C="D",
            G="H",
            N="P",
            E="F",
            about=("pair.M1.d.sd", "pair.M10.d.sd"),
        )
        expansion = expand(
            routing(),
            native,
            name="strongarm",
            symmetry=[stated],
        )
        self.assertTrue(expansion.graph.correspondences)
        with self.assertRaisesRegex(PictureError, "renamed twice: inp"):
            mirror_x({"inp": "inn"}, inp="inn")


class FourTracksPictureTest(unittest.TestCase):
    def expanded(self, pdk_name: str) -> Expansion:
        pdk = pdks.load(pdk_name)
        native = place_strongarm(
            params(pdk_name), Layout(strongarm(params(pdk_name), pdk), pdk)
        )
        return expand(
            four_tracks_routing(),
            native,
            name="strongarm",
            symmetry=FOUR_TRACKS_SYMMETRY,
        )

    def test_symmetric(self) -> None:
        # The steps and the ends that mirror_x pairs are drawn unlike each
        # other, but the half turn pairs each with its like.
        self.assertEqual(self.expanded("gf180mcuD").asymmetric, ())

    def test_explain_gives_each_end_its_images(self) -> None:
        notes = dict(self.expanded("gf180mcuD").notes)
        self.assertEqual(
            notes[(9, 89)],
            "◦ end.T+3.low: wire.low.T+3-H ends at nothing, held at the image of "
            "bend.E+4.low (L10C84) under mirror_x 0, and at the image of "
            "end.E+4.high (L4C84) under half_turn 1",
        )
        self.assertEqual(
            notes[(7, 80)],
            "◦ end.E+1.high+4: wire.high+4.N-E+1 ends at nothing, held at the image of "
            "end.T+6.high+2 (L6C93) under half_turn 1",
        )

    def test_draws_the_crossing_a_spacing_apart(self) -> None:
        # The orders that draw()'s one lowering takes, by PDK, each on the
        # layers where the two face: as the three levels' picture's
        # (StrongArmPictureTest), but for its crossing, whose ends hold its
        # steps, and whose middle tracks' vias the solve orders beside the
        # steps next to them, left to right; all of them by a digest, which
        # the failure lists to re-pin: 175 on gf180mcuD and 126 on sky130A,
        # by the IR's rule, the rows' own objects among them.
        clock_input = ("left_to_right", ("via.C.clock", "via.E.clock+1"), ("m3",))
        everywhere = [
            (
                "bottom_to_top",
                ("wire.drain.N-N+11", "latch.M1.d.sd.access.via"),
                ("m2",),
            ),
            ("left_to_right", ("via.N.high+2", "wire.T+3.high-high+2"), ("m2",)),
        ]
        # On gf180mcuD, with the rooms of the end pads, 199 where 175 were
        # taken before them, 195 since the rooms read the metal at G13's far
        # stations.
        completed = {
            "gf180mcuD": (
                195,
                [
                    *everywhere,
                ],
            ),
            "sky130A": (
                126,
                [
                    clock_input,
                    *everywhere,
                    ("left_to_right", ("via.C.jog", "via.N.drain"), ("m3",)),
                    (
                        "bottom_to_top",
                        ("landing.I+18.pmos+1", "vdd.landing"),
                        ("via2", "m2", "m3"),
                    ),
                    (
                        "bottom_to_top",
                        ("latch.outp.gate.access.via", "pmos.outp.gate.access.via"),
                        ("m1",),
                    ),
                    (
                        "bottom_to_top",
                        ("latch.outn.sd.access.via", "latch.M1.d.sd.access.via"),
                        ("m2",),
                    ),
                ],
            ),
        }
        digests = {"gf180mcuD": "7fd39663ef3e8527", "sky130A": "de810fd73bed74da"}
        for pdk_name, (count, among) in completed.items():
            with self.subTest(pdk=pdk_name):
                pdk = pdks.load(pdk_name)
                layout = Layout(strongarm(params(pdk_name), pdk), pdk)
                # As the block's layout draws it, with the nets that keep
                # single cuts stated, and the matched devices that keep
                # their cuts' least enclosures, as the variant that draws
                # this picture states them (strongarm_four_tracks).
                layout.state(
                    *parameters_single_cuts(params(pdk_name)),
                    *parameters_no_matched_enclosures(
                        strongarm_four_tracks_parameters.parameters(pdk_name)
                    ),
                )
                counted = mock.patch(
                    "ledare.layout.routing.pictures.expansion.lower",
                    wraps=lowered.lower,
                )
                with counted as lower:
                    drawn = draw_four_tracks(params(pdk_name), layout)
                self.assertEqual(lower.call_count, 1)
                orders = [(o.direction, o.items, o.layers) for o in drawn.completed]
                self.assertEqual(len(orders), count)
                for order in among:
                    self.assertIn(order, orders)
                # And all of them, by their digest.
                digest, listed = completed_digest(drawn.completed)
                self.assertEqual(digest, digests[pdk_name], listed)
                at = {n: x for n, x, _ in drawn.lowered.points}
                at_y = {n: y for n, _, y in drawn.lowered.points}
                shapes = {owner: s.rect for owner, s in drawn.lowered.shapes}
                axis = (at["via.G.low"] + at["via.H.low"]) // 2
                tech = Tech(pdk)
                # The space at which the layout draws two nets' m2 apart,
                # G13's relaxed space on gf180mcuD (Tech.drawn_space).
                space = tech.drawn_space("m2")
                # The metal's edges: on the outer tracks, each step and the
                # end at its image across the axis half m2's spacing from
                # it, rounded up to the grid...
                for step, end in (
                    ("wire.low.G-E+4", "wire.low.T+3-H"),
                    ("wire.high.G-E+4", "wire.high.T+3-H"),
                ):
                    left, right = shapes[step], shapes[end]
                    self.assertEqual(left.x1 + right.x0, 2 * axis, (step, end))
                    gap = right.x0 - left.x1
                    self.assertEqual(gap, 2 * tech.snap_up(-(-space // 2)))
                # ...and on the middle tracks, each stub a spacing short of
                # the other's step.
                for left, right in (
                    ("wire.high+4.N-E+1", "wire.high+4.E+4-P"),
                    ("wire.high+2.N-T+3", "wire.high+2.T+6-P"),
                ):
                    gap = shapes[right].x0 - shapes[left].x1
                    self.assertEqual(gap, space, (left, right))
                # The four tracks are a pitch of m2 apart on sky130A, the
                # middle two too, whose vias on N and on P one column joins:
                # their m3 pads, which are wider, aren't kept a spacing
                # apart. On gf180mcuD the outer two stand further out alike,
                # 995 nm from the middle two, which stand 770 nm apart, as
                # their vias keep the rooms of the end pads that the metal
                # at G13's far stations may ask (decisions/
                # authored_routing.md, "The lowering keeps the room of the
                # end pad ...").
                vias = ("via.G.high", "via.N.high+2", "via.N.high+4", "via.G.low")
                ys = [at_y[via] for via in vias]
                steps = [a - b for a, b in zip(ys, ys[1:])]
                self.assertEqual(steps[0], steps[2], ys)
                if pdk_name == "sky130A":
                    self.assertEqual(len(set(steps)), 1, ys)
                else:
                    self.assertEqual(steps, [995, 770, 995], ys)


class StrongArmReversedTest(unittest.TestCase):
    """StrongArmPictureTest's picture drawn with its objects' names
    reversed, a shard of its own (BUILD.bazel)."""

    def test_reversed_names_draw_the_same(self) -> None:
        # The lowering draws the graph the same whatever its objects are
        # called (ledare/layout/routing/renaming.py): renaming the column
        # G as Q once moved the outputs' steps.
        for pdk_name in strongarm_parameters.PROCESSES:
            pdk = pdks.load(pdk_name)
            p = params(pdk_name)

            def placed() -> tuple[Layout, NativeRows]:
                layout = Layout(strongarm(p, pdk), pdk)
                return layout, place_strongarm(p, layout)

            with self.subTest(pdk=pdk_name):
                layout, native = placed()
                expansion = expand(
                    routing(),
                    native,
                    name="strongarm",
                    symmetry=[SYMMETRY],
                )
                first, renamed = fingerprints(placed, drawn(layout, expansion, native))
                self.assertEqual(renamed, first)


class StrongArmRelabelledTest(unittest.TestCase):
    """StrongArmPictureTest's picture drawn relabelled, a shard of its own
    (BUILD.bazel)."""

    def test_relabelled_columns_and_lines_draw_the_same(self) -> None:
        # The expansion names its objects after the picture's columns and
        # lines. Relabelling them, G as Q, or each so that their names sort
        # the other way round, draws the same layout: neither the graph's
        # order nor the lowering follows names.
        for pdk_name in strongarm_parameters.PROCESSES:
            pdk = pdks.load(pdk_name)
            p = params(pdk_name)

            def draws(
                texts: Sequence[str],
                symmetry: Sequence[Symmetry],
                names: Mapping[str, str],
            ) -> str:
                layout = Layout(strongarm(p, pdk), pdk)
                native = place_strongarm(p, layout)
                below, top = texts
                expansion = expand(
                    overlay(parse(below), parse(top)),
                    native,
                    name="strongarm",
                    symmetry=symmetry,
                )
                draw(layout, expansion, native)
                return layout.cell.fingerprint()

            for names in ({"G": "Q"}, relabelling(ROUTING, TAIL)):
                with self.subTest(pdk=pdk_name, G=names["G"]):
                    first, relabelled = relabelled_fingerprints(
                        draws, [ROUTING, TAIL], [SYMMETRY], names
                    )
                    self.assertEqual(relabelled, first)


class FourTracksReversedTest(unittest.TestCase):
    """FourTracksPictureTest's picture drawn with its objects' names
    reversed, a shard of its own (BUILD.bazel)."""

    def test_reversed_names_draw_the_same(self) -> None:
        # The lowering draws the graph the same whatever its objects are
        # called (ledare/layout/routing/renaming.py), the ends that the
        # pulls hold included.
        for pdk_name in strongarm_parameters.PROCESSES:
            pdk = pdks.load(pdk_name)
            p = params(pdk_name)

            def placed() -> tuple[Layout, NativeRows]:
                layout = Layout(strongarm(p, pdk), pdk)
                return layout, place_strongarm(p, layout)

            with self.subTest(pdk=pdk_name):
                layout, native = placed()
                expansion = expand(
                    four_tracks_routing(),
                    native,
                    name="strongarm",
                    symmetry=FOUR_TRACKS_SYMMETRY,
                )
                first, renamed = fingerprints(placed, drawn(layout, expansion, native))
                self.assertEqual(renamed, first)


class FourTracksRelabelledTest(unittest.TestCase):
    """FourTracksPictureTest's picture drawn relabelled, a shard of its own
    (BUILD.bazel)."""

    def test_relabelled_columns_and_lines_draw_the_same(self) -> None:
        # The picture's columns and lines relabelled so that their names
        # sort the other way round, its half turn's centre and lines with
        # them, draw the same layout (ledare/layout/routing/renaming.py).
        names = relabelling(FOUR_TRACKS, TAIL)
        for pdk_name in strongarm_parameters.PROCESSES:
            pdk = pdks.load(pdk_name)
            p = params(pdk_name)

            def draws(
                texts: Sequence[str],
                symmetry: Sequence[Symmetry],
                names: Mapping[str, str],
            ) -> str:
                layout = Layout(strongarm(p, pdk), pdk)
                native = place_strongarm(p, layout)
                below, top = texts
                expansion = expand(
                    overlay(parse(below), parse(top)),
                    native,
                    name="strongarm",
                    symmetry=symmetry,
                )
                draw(layout, expansion, native)
                return layout.cell.fingerprint()

            with self.subTest(pdk=pdk_name):
                first, relabelled = relabelled_fingerprints(
                    draws, [FOUR_TRACKS, TAIL], FOUR_TRACKS_SYMMETRY, names
                )
                self.assertEqual(relabelled, first)


class AcceptedEditsTest(unittest.TestCase):
    """The layout's pictures, each composition with its declarations, a
    check of the module, as the check needs every picture of the module
    that it checks: the four tracks' picture draws TAIL over it as the
    three levels' does."""

    def test_accepted_edits_keep_the_routing(self) -> None:
        for pdk_name in strongarm_parameters.PROCESSES:
            with self.subTest(pdk=pdk_name):
                self.edits_keep_the_routing(pdk_name)

    def edits_keep_the_routing(self, pdk_name: str) -> None:
        pdk = pdks.load(pdk_name)
        native = place_strongarm(
            params(pdk.name), Layout(strongarm(params(pdk.name), pdk), pdk)
        )

        def expanded(picture: Picture, symmetry: Sequence[Symmetry]) -> Expansion:
            return expand(
                picture,
                native,
                name="strongarm",
                symmetry=symmetry,
            )

        three_levels = Composition(("ROUTING",), "TAIL")
        four_tracks = Composition(("FOUR_TRACKS",), "TAIL")
        assert_edits_keep_routing(
            self,
            layout_module,
            [(three_levels, routing()), (four_tracks, four_tracks_routing())],
            expanded,
            symmetry={three_levels: [SYMMETRY], four_tracks: FOUR_TRACKS_SYMMETRY},
            expected=EDITS + FOUR_TRACKS_EDITS.lstrip("\n"),
        )


if __name__ == "__main__":
    sharded_unittest.main()
