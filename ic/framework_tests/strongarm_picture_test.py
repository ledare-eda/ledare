"""Ledare's pictures, routing and lowering on the StrongARM's layout's two
pictures (ic/blocks/strongarm/strongarm_layout.py), the three levels' and
the four tracks', which its parameters choose: their symmetry checks'
reports and explanations, what an overlay refuses after an edit of the
picture below alone, `about=` naming a dotted net, the default's stated
spacing of the clock from the outputs and what refuses its pair kept
clear, the orders that draw() completes on each PDK, the four tracks'
ends drawn a spacing of m2 from what faces them, that names move nothing,
and that each keeps its routing through every edit that the edit tools
accept, on both PDKs, but for the edits that change what its symmetry
check finds, which the test pins.

The block's own layout tests are in
ic/blocks/strongarm/strongarm_layout_test.py.
"""

import re
import textwrap
import unittest
from collections.abc import Mapping, Sequence
from unittest import mock

from ic.blocks.strongarm import strongarm_layout as layout_module
from ic.blocks.strongarm import strongarm_parameters
from ic.blocks.strongarm.strongarm import strongarm
from ic.blocks.strongarm.strongarm_layout import (
    FOUR_TRACKS,
    FOUR_TRACKS_SYMMETRY,
    ROUTING,
    SYMMETRY,
    TAIL,
    TECHNIQUES,
    draw_four_tracks,
    draw_strongarm,
    four_tracks_routing,
    place_strongarm,
    routing,
)
from ic.blocks.strongarm.strongarm_pb2 import StrongArmParameters
from ic.ledare.layout.layout import (
    Gap,
    Layout,
    NativeRows,
    auto,
    parameters_single_cuts,
)
from ic.ledare.layout.routing import lowering
from ic.ledare.layout.routing.metric import ConstraintError
from ic.ledare.layout.routing.pictures import (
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
)
from ic.ledare.layout.routing.pictures.editing import insert_lines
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
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdks
from tools.python import sharded_unittest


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
# every edit of TAIL alone but one. Made in both alike, as
# "all alike" counts them, they are checked as the others are. The symmetry
# check finds otherwise after these, those left of T made alike:
# - a column inserted or deleted between two named columns on one side of
#   the axis (between I and C, G and N, P and H, H and D, or D and J): it
#   moves the named pairs outside it and not those inside, so their centres
#   disagree; and one inserted between J's via and its label on the line of
#   the inputs' jogs (129, 130), which moves J's pair off its image;
# - a column inserted between the rails' arrows and the rows' brackets at
#   either end (9 to 12, 137 to 140), across which the rails grow, which
#   moves the arrows at that end off their images, and, inserted between
#   vss's landings beyond the brackets and the brackets (11, 12, 137, 138),
#   the landings of vss's columns on the vss and vss2 rails too;
# - a rail cell deleted between the arrows and vss's landings (9, 139),
#   which moves the arrows at that end off their images;
# - every move and swap of columns that the tools accept, each of which
#   moves a column off its image, with its edge arrow: N or P a place to
#   either side, column 118 a place right (its image, 30, can't move: the
#   kept form puts vdd.sd in that column on line 12), and two columns on
#   one side swapped.
# A rail cell beside N's or P's column across the vdd rail (49, 99) may be
# deleted, as one between two named columns on one side.
# The tools refuse the edits that would change which labels and elements
# overlap from one line to another, as the kept form writes each label's
# arrow against its word, so the words' columns differ from the spaced
# form's: between N and P, such as the latch's outp.g label over its outn
# drain's landing; and, as the inputs' labels stand outside their gates'
# vias, on the line of their jogs, and the tail band's labels between the
# inputs' own columns (E, F), a column inserted at either end of the vdd
# rail (14, 135) or between E and T (71 to 74), and the swaps of I's or J's
# column with an outer one (20>36, 112>128). Swapped with each other
# (20>128), I's and J's vias would pass the other ends of their jogs.
# A line inserted at 4 or 14 adds an order between two columns that then
# face each other, which the orders before imply only where a column stands
# at its ends. A swap of two columns between N and T, 53 and 61, or of
# their images, 87 and 95, adds one of G's (H's) via on the latch's gates'
# track below the clock's via, which they imply only where a track stands
# at its ends: G's column joins that via to the one on the PMOS gates'
# track, and the expansion orders no two vias that one column joins. A
# swap of C's column, 32, with the clock gate's access's, C+6 at 38, or of
# their images, D-6 at 110 and D at 116, brings the clock gate's access,
# with its label, over the latch's M1 drain's track (A to C+4): the track
# then faces the clock's track on the nearest line above it, against
# which the expansion orders it, rather than A's (B's) via on the PMOS
# row's track further up, an order that the orders after imply only where
# A's column stands at their ends.
EDITS = """
ROUTING under TAIL
  ROUTING: 26 same, 35 symmetry, 27 misaligned
    moves and swaps: 23 symmetry
    symmetry: insert_columns 99-112 118-130 137-140, delete_columns 99 100 119 139, move_column 50>(49 52) 98>(97 100) 118>(120), swap_columns 30>32 32>36 32>38 36>38 53>54 53>57 53>61 54>57 57>61 87>91 87>95 91>94 91>95 94>95 110>112 110>116 112>116 116>118
    tolerated: insert_lines 4: wire.P.top-upper left of wire.B+1.above-below
    tolerated: insert_lines 14: wire.T.top-pmos+3 left of wire.P.pmos+1-drain
    tolerated: swap_columns 32>38: lost wire.latch+1.A-I+16 below via.A.pmos+1
    tolerated: swap_columns 53>61: via.G.pmos+5 below via.T.pmos+2
    tolerated: swap_columns 87>95: via.H.pmos+5 below via.T.pmos+2
    tolerated: swap_columns 110>116: lost wire.latch+1.D+2-B below via.B.pmos+1
  TAIL: 1 same, 147 misaligned
    moves and swaps: 67 misaligned
  all alike: 8 same, 19 symmetry
    moves and swaps: 23 symmetry
    symmetry: insert_columns 9-12 28-32 46-50, delete_columns 9 28 46 48 49, move_column 50>(49 52) 98>(97 100) 118>(120), swap_columns 30>32 32>36 32>38 36>38 53>54 53>57 53>61 54>57 57>61 87>91 87>95 91>94 91>95 94>95 110>112 110>116 112>116 116>118
    tolerated: swap_columns 32>38: lost wire.latch+1.A-I+16 below via.A.pmos+1
    tolerated: swap_columns 53>61: via.G.pmos+5 below via.T.pmos+2
    tolerated: swap_columns 87>95: via.H.pmos+5 below via.T.pmos+2
    tolerated: swap_columns 110>116: lost wire.latch+1.D+2-B below via.B.pmos+1
"""


# The same for the four tracks' picture, FOUR_TRACKS under the default's
# TAIL: as for the three levels' picture, but for the crossing's. A line
# inserted among the four tracks (5, 6, 9 or 10) moves the half turn's
# centre half a line off them, so that the steps' bends and the ends that
# they hold lose their images, and the declarations refuse the picture: an
# end needs one. So do the moves of a trunk's column that the three levels
# refuse (50>48, 98>101). An edit of
# FOUR_TRACKS alone that moves it against TAIL is misaligned, as there, and
# made in both alike it is checked as the others are.
# A column inserted between the steps and the axis (71, 72), which would
# move the axis half a column off the steps, the tools refuse, as the
# three levels' picture's, for the tail band's labels below. The swaps
# that the three levels' tolerate, 32>38, 53>61, 87>95 and 110>116, are
# tolerated here too.
FOUR_TRACKS_EDITS = """
FOUR_TRACKS under TAIL
  FOUR_TRACKS: 24 same, 39 symmetry, 27 misaligned
    moves and swaps: 25 symmetry
    symmetry: insert_columns 99-112 118-130 137-140, delete_columns 99 100 119 139, insert_lines 5 6 9 10, move_column 50>(48 49 52) 98>(97 100 101) 118>(120), swap_columns 30>32 32>36 32>38 36>38 53>54 53>57 53>61 54>57 57>61 87>91 87>95 91>94 91>95 94>95 110>112 110>116 112>116 116>118
    tolerated: insert_lines 11: wire.C13.L3-low+2 left of wire.G.low-pmos+3
    tolerated: insert_lines 16: wire.T.L1-pmos+3 left of wire.P.pmos+1-drain
    tolerated: swap_columns 32>38: lost wire.latch+1.A-I+16 below via.A.pmos+1
    tolerated: swap_columns 53>61: via.G.pmos+5 below via.T.pmos+2
    tolerated: swap_columns 87>95: via.H.pmos+5 below via.T.pmos+2
    tolerated: swap_columns 110>116: lost wire.latch+1.D+2-B below via.B.pmos+1
  TAIL: 1 same, 147 misaligned
    moves and swaps: 67 misaligned
  all alike: 8 same, 19 symmetry
    moves and swaps: 25 symmetry
    symmetry: insert_columns 9-12 28-32 46-50, delete_columns 9 28 46 48 49, move_column 50>(48 49 52) 98>(97 100 101) 118>(120), swap_columns 30>32 32>36 32>38 36>38 53>54 53>57 53>61 54>57 57>61 87>91 87>95 91>94 91>95 94>95 110>112 110>116 112>116 116>118
    tolerated: swap_columns 32>38: lost wire.latch+1.A-I+16 below via.A.pmos+1
    tolerated: swap_columns 53>61: via.G.pmos+5 below via.T.pmos+2
    tolerated: swap_columns 87>95: via.H.pmos+5 below via.T.pmos+2
    tolerated: swap_columns 110>116: lost wire.latch+1.D+2-B below via.B.pmos+1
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
                "line 7, column 74: the overlay's via touches a via below, a line "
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
            place_strongarm(layout),
            name="strongarm",
            symmetry=[SYMMETRY],
            techniques=TECHNIQUES,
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
        native = place_strongarm(Layout(strongarm(params(pdk.name), pdk), pdk))
        expansion = expand(
            routing(),
            native,
            name="strongarm",
            symmetry=[SYMMETRY],
            techniques=TECHNIQUES,
        )
        self.assertIn(
            "\nSymmetry:\n"
            "  mirror_x 0, 29 pairs and 6 points on its axis: "
            'mirror_x({"M1.d": "M10.d"}, inp="inn", outp="outn", A="B", I="J", '
            'C="D", G="H", N="P", E="F")\n',
            expansion.explain(),
        )

    def test_draws_on_both_pdks(self) -> None:
        # The orders draw() completes from the lowering's proof, by PDK,
        # once it has widened the rows, whose gaps are auto, and drawn again
        # (8 lowerings on gf180mcuD and 11 on sky130A): 26 on gf180mcuD (24
        # before the first via1s on the matched rows' metal enclosed their
        # cuts by 0.12 um, !317) and 32 on sky130A, most of them the
        # outputs' drains' vias and tracks below the internal nodes'
        # accesses and tracks, on m2, and the clock's columns and vias
        # beside the outputs' trunks' and the inputs', on m3, which the
        # proof lacks pair by pair. (They were 85 and 83 before the tap row
        # vss2 stood between the clock's jog and the pair, most of them the
        # pair's collectors' vias and buses below the jog.) Among them, on
        # sky130A, the foot of the clock's column C left of the top of the
        # input's column E, on m3, where their pads face, which on gf180mcuD
        # the clock's spacing from the tail's metal (_CLOCK_COLUMNS) keeps
        # apart already; on both, G's via on the crossing's middle track
        # left of outp's step, on m2; and outn's trunk's foot below the
        # internal node's drain's access, on m2. vdd's landing on the rail's
        # left end, which the vdd row, on its own layers, keeps only a grid
        # off the via and the track above it, the expansion orders below
        # that track, on m2, as it orders an item below every one that faces
        # it on the nearest line above it: when it ordered only the first
        # that it found there, draw completed the landing's orders against
        # the track and its via, on via2 and m2 but not m3, on which their
        # column C10 joins them. C's top is below outn's trunk's foot on
        # gf180mcuD, two m2 to m3 vias that the expansion orders on m2,
        # where they face, whose m3 pads the proof needs apart too, and left
        # of it on sky130A, where the rows stand nearer. On both, the
        # latch's gate is below the PMOS row's on the left, on m1 (on
        # sky130A on the right too); on sky130A the internal node's column's
        # top below vdd's landing, on m3, and the latch's outn drain below
        # its source, on m2, which doesn't keep the trunk's foot clear too.
        # All of them, by a digest of the sorted list, which the failure
        # lists to re-pin. The lowerings, with the nets that keep single
        # cuts stated as the block's layout states them: on gf180mcuD 2
        # more than when every via was one cut, as the inputs' vias,
        # which it states only on sky130A, are two cuts each, whose second
        # cuts' pads need the tail's channel wider (stated single there
        # too, they draw in 6); on sky130A 7 fewer than when a landing
        # could stand nearer native metal of its own net that it can't
        # join than the layer's space (lowering.py's _unjoinable).
        clock_input = ("left_to_right", ("via.C.clock", "via.E.clock+1"), ("m3",))
        everywhere = [
            ("left_to_right", ("via.G.mid", "wire.G+3.upper-mid"), ("m2",)),
            ("bottom_to_top", ("via.N.drain", "latch.M1.d.sd.access.via"), ("m2",)),
        ]
        completed = {
            "gf180mcuD": (
                8,
                26,
                [
                    *everywhere,
                    ("bottom_to_top", ("via.C.jog", "via.N.drain"), ("m3",)),
                    (
                        "bottom_to_top",
                        ("latch.outp.gate.access.via", "pmos.outp.gate.access.via"),
                        ("m1", "m2"),
                    ),
                ],
            ),
            "sky130A": (
                11,
                32,
                [
                    clock_input,
                    *everywhere,
                    ("left_to_right", ("via.C.jog", "via.N.drain"), ("m3",)),
                    ("bottom_to_top", ("via.A.pmos+1", "vdd.landing"), ("m3",)),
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
        digests = {"gf180mcuD": "0ac6f7c33e240b9f", "sky130A": "4647893333ecf7c4"}
        for pdk_name, (lowerings, count, among) in completed.items():
            with self.subTest(pdk=pdk_name):
                pdk = pdks.load(pdk_name)
                layout = Layout(strongarm(params(pdk_name), pdk), pdk)
                # As the block's layout draws it, with the nets that keep
                # single cuts stated.
                layout.state(*parameters_single_cuts(params(pdk_name)))
                counted = mock.patch(
                    "ic.ledare.layout.routing.pictures.expansion.lower",
                    wraps=lowering.lower,
                )
                with counted as lower:
                    drawn = draw_strongarm(params(pdk_name), layout)
                self.assertEqual(lower.call_count, lowerings)
                orders = [(o.direction, o.items, o.layers) for o in drawn.completed]
                self.assertEqual(len(orders), count)
                for order in among:
                    self.assertIn(order, orders)
                # And all of them, by their digest.
                digest, listed = completed_digest(drawn.completed)
                self.assertEqual(digest, digests[pdk_name], listed)

    def test_rows_too_near_report_room_by_line_that_draws(self) -> None:
        # Rows too near for the picture: the proof wants orders, which draw
        # adds by line; some contradict the rows' gaps, and draw turns them
        # left to right, which holds for some and not for the last ones. The
        # error gives the room that the last turned orders need by line,
        # with the turns that held, in which the picture draws, or that the
        # rows' own constraints need before any order that draw adds. On
        # gf180mcuD, since the matched rows' taller heads and straps (step
        # 8c of proposals/done/signoff.md), the rows' own constraints need
        # the tail's channel 50 nm wider, where before the turned orders
        # needed the gates' channel 5 nm wider; and since the first via1s on
        # the matched rows' metal enclose their cuts by 0.12 um (!317),
        # 160 nm wider, with the jog's channel at the 1110 nm that its first
        # via1s' pads need too. On sky130A they need the gates' channel
        # 45 nm wider, as a landing keeps the layer's space from native
        # metal of its own net that it can't join (lowering.py's
        # _unjoinable), where before the turned orders needed the gates'
        # and the tail's channels wider, and the picture drew with the
        # tail's channel 5 nm narrower than they asked, as the room is the
        # least for the orders that draw added on the nearer rows, which
        # wider rows don't all need. The room of the first turned orders,
        # which counts orders that a later pass turned and that hold so,
        # asked 100 nm more of two other channels on gf180mcuD before step
        # 8c and 370 nm on sky130A.
        cases = {
            "gf180mcuD": (
                (160, 1545, 1110, 160, 715, 160),
                (160, 1545, 1110, 160, 875, 160),
                (),
            ),
            "sky130A": (
                (65, 980, 695, 65, 370, 65),
                (65, 1025, 695, 65, 370, 65),
                (),
            ),
        }
        # How the error's last line starts: the room by line of the turned
        # orders, or of the rows' own constraints alone.
        starts = {
            "gf180mcuD": "More room between the rows would let them all hold",
            "sky130A": "More room between the rows would let them all hold",
        }
        for pdk_name, (near, room, less) in cases.items():
            start = starts[pdk_name]
            pdk = pdks.load(pdk_name)
            p = params(pdk_name)

            def drawn_at(gaps: Sequence[int]) -> Layout:
                layout = Layout(strongarm(p, pdk), pdk)
                layout.state(*parameters_single_cuts(p))

                def placed(at: Layout) -> NativeRows:
                    rows = place_strongarm(Layout(at.schematic, at.pdk)).rows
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
                self.assertTrue(str(caught.exception).split("\n")[-1].startswith(start))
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
        # rows' metal, which enclose their cuts by 0.12 um (!317), widen it
        # to 1410 nm, so it has no bound. With the nets that its parameters
        # state keep single cuts, the derived gaps are the least that draw
        # every via two cuts: the gates' channel a grid step narrower,
        # pinned, doesn't draw (the others are as near as the constraints
        # let them be, the first room's from the rules' gaps), and on
        # gf180mcuD the tail's channel a grid step narrower draws with the
        # clock's via one cut. The decision allows gaps that aren't the
        # least (decisions/authored_routing.md, "A gap between native rows
        # is pinned, or at least a value, ..."): with M1's and M10's drains
        # two cuts, the channel between the pair and the ground tap row
        # above it on gf180mcuD derived 235 nm, where the rules' 160 nm
        # drew too.
        derived = {
            "gf180mcuD": (100, 1410, 1110, 160, 1285, 160),
            "sky130A": (65, 1025, 695, 65, 370, 65),
        }
        for pdk_name, gaps_derived in derived.items():
            with self.subTest(pdk=pdk_name):
                pdk = pdks.load(pdk_name)
                p = params(pdk_name)
                grid = pdk.descriptor.grid_nm

                def drawn_at(gaps: Sequence[Gap]) -> Layout:
                    layout = Layout(strongarm(p, pdk), pdk)
                    layout.state(*parameters_single_cuts(p))

                    def placed(at: Layout) -> NativeRows:
                        rows = place_strongarm(Layout(at.schematic, at.pdk)).rows
                        return at.place_rows(*(r.declaration for r in rows), gaps=gaps)

                    with mock.patch.object(layout_module, "place_strongarm", placed):
                        draw_strongarm(p, layout)
                    return layout

                everywhere: list[Gap] = [auto] * len(gaps_derived)
                native = drawn_at(everywhere).native_rows
                assert native is not None
                self.assertEqual(tuple(gaps(native)), gaps_derived)
                narrower = list(gaps_derived)
                narrower[1] -= grid
                with self.assertRaises(ConstraintError):
                    drawn_at(narrower)

    def test_keeps_the_clock_from_the_outputs_as_stated(self) -> None:
        # The picture states the clock's metal twice each layer's least
        # spacing from the outputs' (TECHNIQUES), on m2 and m3, which holds
        # on both PDKs.
        for pdk_name in strongarm_parameters.PROCESSES:
            with self.subTest(pdk=pdk_name):
                pdk = pdks.load(pdk_name)
                native = place_strongarm(Layout(strongarm(params(pdk_name), pdk), pdk))
                expansion = expand(
                    routing(),
                    native,
                    name="strongarm",
                    symmetry=[SYMMETRY],
                    techniques=TECHNIQUES,
                )
                (verdict,) = expansion.techniques
                self.assertEqual(verdict.problems, ())
                self.assertEqual(verdict.layers, ("m2", "m3"))

    def test_the_rows_widen_for_the_clocks_spacing(self) -> None:
        # The block's gaps are auto (on gf180mcuD but the latch's and the
        # tap row's below it, vss2, at least 1.2 um, place_strongarm), so
        # the lowering widens the rows for the spacing: on sky130A the
        # gates' channel, where the clock's gate track stands below the
        # outputs' gate accesses, 140 nm, and the latch's and vss2's, where
        # the clock's jog stands below the outputs' drain tracks, 140 nm. On
        # gf180mcuD the jog's bound, which the ceiling on the clock's
        # coupling sets, is auto here, as on sky130A, and the spacing widens
        # the gates' channel to 1410 nm, from 1130 nm without it, and the
        # jog's to 1110 nm, from 830 nm, as the first via1s on the matched
        # rows' metal, whose pads enclose their cuts by 0.12 um (!317),
        # stand there. With every via two cuts but on the nets that its
        # parameters state keep single cuts, the tail's channel on
        # gf180mcuD and the gates' on sky130A are wider than with single
        # cuts (875 nm on gf180mcuD), as the derived gaps are
        # (test_auto_gaps_derive_the_least_that_draw). With the spacing and
        # without, top to bottom:
        derived = {
            "gf180mcuD": (
                (100, 1410, 1110, 160, 1285, 160),
                (100, 1130, 830, 160, 1285, 160),
            ),
            "sky130A": (
                (65, 1025, 695, 65, 370, 65),
                (65, 885, 555, 65, 370, 65),
            ),
        }
        for pdk_name, expected in derived.items():
            with self.subTest(pdk=pdk_name):
                pdk = pdks.load(pdk_name)
                p = params(pdk_name)
                found = []
                for techniques in (TECHNIQUES, ()):
                    layout = Layout(strongarm(p, pdk), pdk)
                    layout.state(*parameters_single_cuts(p))
                    with (
                        mock.patch.object(layout_module, "TECHNIQUES", techniques),
                        mock.patch.object(layout_module, "_LATCH_TO_TAP", {}),
                    ):
                        draw_strongarm(p, layout)
                    assert layout.native_rows is not None
                    found.append(tuple(gaps(layout.native_rows)))
                self.assertEqual(tuple(found), expected)

    def test_its_clock_over_the_pair_keeps_it_from_stating_it_clear(self) -> None:
        # The pair's matching shortfall, "no unrelated metal" (the block's
        # BUILD.bazel): the clock's columns C and D rise over it, which
        # expand names, on either PDK, as the picture is one text.
        for pdk_name in strongarm_parameters.PROCESSES:
            with self.subTest(pdk=pdk_name):
                pdk = pdks.load(pdk_name)
                p = params(pdk.name)
                native = place_strongarm(Layout(strongarm(p, pdk), pdk))
                with self.assertRaisesRegex(
                    PictureError,
                    "^"
                    + re.escape(
                        'clear("pair"): clk\'s m3 column at L23C32 is within '
                        "pair's brackets; clk's m3 column at L23C116 is within "
                        "pair's brackets (pair's brackets, L23–24C13–135, hold the "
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
                        techniques=[*TECHNIQUES, clear("pair")],
                    )

    def test_about_names_a_dotted_net(self) -> None:
        pdk = pdks.load("gf180mcuD")
        native = place_strongarm(Layout(strongarm(params(pdk.name), pdk), pdk))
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
            techniques=TECHNIQUES,
        )
        self.assertTrue(expansion.graph.correspondences)
        with self.assertRaisesRegex(PictureError, "renamed twice: inp"):
            mirror_x({"inp": "inn"}, inp="inn")

    def test_reversed_names_draw_the_same(self) -> None:
        # The lowering draws the graph the same whatever its objects are
        # called (ic/ledare/layout/routing/renaming.py): renaming the column
        # G as Q once moved the outputs' steps.
        for pdk_name in strongarm_parameters.PROCESSES:
            pdk = pdks.load(pdk_name)
            p = params(pdk_name)

            def placed() -> tuple[Layout, NativeRows]:
                layout = Layout(strongarm(p, pdk), pdk)
                return layout, place_strongarm(layout)

            with self.subTest(pdk=pdk_name):
                layout, native = placed()
                expansion = expand(
                    routing(),
                    native,
                    name="strongarm",
                    symmetry=[SYMMETRY],
                    techniques=TECHNIQUES,
                )
                first, renamed = fingerprints(placed, drawn(layout, expansion, native))
                self.assertEqual(renamed, first)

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
                native = place_strongarm(layout)
                below, top = texts
                expansion = expand(
                    overlay(parse(below), parse(top)),
                    native,
                    name="strongarm",
                    symmetry=symmetry,
                    techniques=TECHNIQUES,
                )
                draw(layout, expansion, native)
                return layout.cell.fingerprint()

            for names in ({"G": "Q"}, relabelling(ROUTING, TAIL)):
                with self.subTest(pdk=pdk_name, G=names["G"]):
                    first, relabelled = relabelled_fingerprints(
                        draws, [ROUTING, TAIL], [SYMMETRY], names
                    )
                    self.assertEqual(relabelled, first)


class FourTracksPictureTest(unittest.TestCase):
    def expanded(self, pdk_name: str) -> Expansion:
        pdk = pdks.load(pdk_name)
        native = place_strongarm(Layout(strongarm(params(pdk_name), pdk), pdk))
        return expand(
            four_tracks_routing(),
            native,
            name="strongarm",
            symmetry=FOUR_TRACKS_SYMMETRY,
            techniques=TECHNIQUES,
        )

    def test_symmetric(self) -> None:
        # The steps and the ends that mirror_x pairs are drawn unlike each
        # other, but the half turn pairs each with its like.
        self.assertEqual(self.expanded("gf180mcuD").asymmetric, ())

    def test_explain_gives_each_end_its_images(self) -> None:
        notes = dict(self.expanded("gf180mcuD").notes)
        self.assertEqual(
            notes[(9, 76)],
            "◦ end.T+3.low: wire.low.T+3-H ends at nothing, held at the image of "
            "bend.E+4.low (L10C71) under mirror_x 0, and at the image of "
            "end.E+4.high (L4C71) under half_turn 1",
        )
        self.assertEqual(
            notes[(7, 67)],
            "◦ end.E+1.high+4: wire.high+4.N-E+1 ends at nothing, held at the image of "
            "end.T+6.high+2 (L6C80) under half_turn 1",
        )

    def test_draws_the_crossing_a_spacing_apart(self) -> None:
        # The orders draw() completes, by PDK, once it has widened the rows
        # and drawn again, each on the layers that the proof names: as the
        # three levels' picture's (StrongArmPictureTest), but for its step,
        # which the ends hold; all of them by a digest, which the failure
        # lists to re-pin. With the clock kept from the outputs, 24 and 30
        # (22 on gf180mcuD before !317),
        # where they were 83 and 81 before the tap row vss2 stood between the
        # clock's jog and the pair's collectors, whose vias the proof then
        # lacked below the jog. It lowers 8 times on gf180mcuD and 11 on
        # sky130A, as the three levels' picture does, for the same reasons
        # (6 and 18 before).
        clock_input = ("left_to_right", ("via.C.clock", "via.E.clock+1"), ("m3",))
        everywhere = [
            (
                "bottom_to_top",
                ("via.N.drain", "latch.M1.d.sd.access.via"),
                ("m2",),
            ),
        ]
        completed = {
            "gf180mcuD": (
                8,
                24,
                [
                    *everywhere,
                    ("bottom_to_top", ("via.C.jog", "via.N.drain"), ("m3",)),
                    (
                        "bottom_to_top",
                        ("latch.outp.gate.access.via", "pmos.outp.gate.access.via"),
                        ("m1", "m2"),
                    ),
                ],
            ),
            "sky130A": (
                11,
                30,
                [
                    clock_input,
                    *everywhere,
                    ("left_to_right", ("via.C.jog", "via.N.drain"), ("m3",)),
                    ("bottom_to_top", ("via.A.pmos+1", "vdd.landing"), ("m3",)),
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
        digests = {"gf180mcuD": "ec1c996000875437", "sky130A": "f462c70cdb56f714"}
        for pdk_name, (lowerings, count, among) in completed.items():
            with self.subTest(pdk=pdk_name):
                pdk = pdks.load(pdk_name)
                layout = Layout(strongarm(params(pdk_name), pdk), pdk)
                # As the block's layout draws it, with the nets that keep
                # single cuts stated.
                layout.state(*parameters_single_cuts(params(pdk_name)))
                counted = mock.patch(
                    "ic.ledare.layout.routing.pictures.expansion.lower",
                    wraps=lowering.lower,
                )
                with counted as lower:
                    drawn = draw_four_tracks(params(pdk_name), layout)
                self.assertEqual(lower.call_count, lowerings)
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
                space = tech.space("m2")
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
                # The four tracks are a pitch of m2 apart, the middle two
                # too, whose vias on N and on P one column joins: their m3
                # pads, which are wider, aren't kept a spacing apart.
                vias = ("via.G.high", "via.N.high+2", "via.N.high+4", "via.G.low")
                ys = [at_y[via] for via in vias]
                self.assertEqual(len({a - b for a, b in zip(ys, ys[1:])}), 1, ys)

    def test_reversed_names_draw_the_same(self) -> None:
        # The lowering draws the graph the same whatever its objects are
        # called (ic/ledare/layout/routing/renaming.py), the ends that the
        # pulls hold included.
        for pdk_name in strongarm_parameters.PROCESSES:
            pdk = pdks.load(pdk_name)
            p = params(pdk_name)

            def placed() -> tuple[Layout, NativeRows]:
                layout = Layout(strongarm(p, pdk), pdk)
                return layout, place_strongarm(layout)

            with self.subTest(pdk=pdk_name):
                layout, native = placed()
                expansion = expand(
                    four_tracks_routing(),
                    native,
                    name="strongarm",
                    symmetry=FOUR_TRACKS_SYMMETRY,
                    techniques=TECHNIQUES,
                )
                first, renamed = fingerprints(placed, drawn(layout, expansion, native))
                self.assertEqual(renamed, first)

    def test_relabelled_columns_and_lines_draw_the_same(self) -> None:
        # The picture's columns and lines relabelled so that their names
        # sort the other way round, its half turn's centre and lines with
        # them, draw the same layout (ic/ledare/layout/routing/renaming.py).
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
                native = place_strongarm(layout)
                below, top = texts
                expansion = expand(
                    overlay(parse(below), parse(top)),
                    native,
                    name="strongarm",
                    symmetry=symmetry,
                    techniques=TECHNIQUES,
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
        native = place_strongarm(Layout(strongarm(params(pdk.name), pdk), pdk))

        def expanded(picture: Picture, symmetry: Sequence[Symmetry]) -> Expansion:
            return expand(
                picture,
                native,
                name="strongarm",
                symmetry=symmetry,
                techniques=TECHNIQUES,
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
