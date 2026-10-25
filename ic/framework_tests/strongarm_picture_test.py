"""Ledare's pictures, routing and lowering on the StrongARM's two layouts
(ic/blocks/strongarm), the default (strongarm_layout.py) and the
alternative (strongarm_four_tracks_layout.py): their symmetry checks'
reports and explanations, what an overlay refuses after an edit of the
picture below alone, `about=` naming a dotted net, the default's stated
spacing of the clock from the outputs and what refuses its pair kept
clear, the orders that draw() completes on each PDK, the four tracks'
ends drawn with the rows engine's gaps, that names move nothing, and that
each keeps its routing through every edit that the edit tools accept, on
both PDKs, but for the edits that change what its symmetry check finds,
which the test pins.

The block's own layout tests are in
ic/blocks/strongarm/strongarm_layout_test.py.
"""

import re
import textwrap
import unittest
from collections.abc import Sequence
from unittest import mock

from ic.blocks.strongarm import strongarm_four_tracks_layout as four_tracks_module
from ic.blocks.strongarm import strongarm_layout as default_module
from ic.blocks.strongarm import strongarm_parameters
from ic.blocks.strongarm.strongarm import strongarm
from ic.blocks.strongarm.strongarm_four_tracks_layout import (
    FOUR_TRACKS,
    FOUR_TRACKS_SYMMETRY,
    draw_four_tracks,
    four_tracks_routing,
)
from ic.blocks.strongarm.strongarm_layout import (
    _SPACED_GATES,
    ROUTING,
    SYMMETRY,
    TAIL,
    TECHNIQUES,
    draw_strongarm,
    place_strongarm,
    routing,
)
from ic.blocks.strongarm.strongarm_pb2 import StrongArmParameters
from ic.ledare.layout.layout import Gap, Layout, NativeRows, auto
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
from ic.ledare.layout.rows.dimensions import dimensions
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


def unspaced(layout: Layout) -> NativeRows:
    """The block's rows (`place_strongarm`) placed in `layout` with the gates'
    channel, the second gap, without the height that the clock's spacing
    from the outputs takes (the block's `_SPACED_GATES`): a placement of the
    test's own, derived from the block's rather than copied."""
    placed = place_strongarm(Layout(layout.schematic, layout.pdk))
    less = gaps(placed)
    less[1] -= _SPACED_GATES[layout.pdk.name]
    return layout.place_rows(*(row.declaration for row in placed.rows), gaps=less)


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
#   the inputs' jogs (126, 127), which moves J's pair off its image;
# - every move and swap of columns that the tools accept, each of which
#   moves a column off its image, with its edge arrow: N or P a place to
#   either side, column 115 a place right (its image, 27, can't move: the
#   kept form puts vdd.sd in that column on line 12), and two columns on
#   one side swapped.
# A rail cell beside N's or P's column across the vdd rail (46, 96) may be
# deleted, as one between two named columns on one side.
# The tools refuse the edits that would change which labels and elements
# overlap from one line to another, as the kept form writes each label's
# arrow against its word, so the words' columns differ from the spaced
# form's: between N and P, such as the latch's outp.g label over its outn
# drain's landing; and, as the inputs' labels stand outside their gates'
# vias, on the line of their jogs, and the tail band's labels between the
# inputs' own columns (E, F), a column inserted at either end of the vdd
# rail (11, 132) or between E and T (68 to 71), and the swaps of I's or J's
# column with an outer one (17>33, 109>125). Swapped with each other
# (17>125), I's and J's vias would pass the other ends of their jogs.
# A line inserted at 4 or 14 adds an order between two columns that then
# face each other, which the orders before imply only where a column stands
# at its ends. A swap of two columns between N and T, 50 and 58, or of
# their images, 84 and 92, adds one of G's (H's) via on the latch's gates'
# track below the clock's via, which they imply only where a track stands
# at its ends: G's column joins that via to the one on the PMOS gates'
# track, and the expansion orders no two vias that one column joins.
EDITS = """
ROUTING under TAIL
  ROUTING: 25 same, 30 symmetry, 22 misaligned
    moves and swaps: 23 symmetry
    symmetry: insert_columns 96-109 115-127, delete_columns 96 97 116, move_column 47>(46 49) 95>(94 97) 115>(117), swap_columns 27>29 29>33 29>35 33>35 50>51 50>54 50>58 51>54 54>58 84>88 84>92 88>91 88>92 91>92 107>109 107>113 109>113 113>115
    tolerated: insert_lines 4: wire.P.top-upper left of wire.B+1.above-below
    tolerated: insert_lines 14: wire.T.top-pmos+3 left of wire.P.pmos+1-drain
    tolerated: swap_columns 50>58: via.G.pmos+5 below via.T.pmos+2
    tolerated: swap_columns 84>92: via.H.pmos+5 below via.T.pmos+2
  TAIL: 1 same, 141 misaligned
    moves and swaps: 64 misaligned
  all alike: 8 same, 14 symmetry
    moves and swaps: 23 symmetry
    symmetry: insert_columns 25-29 43-47, delete_columns 25 43 45 46, move_column 47>(46 49) 95>(94 97) 115>(117), swap_columns 27>29 29>33 29>35 33>35 50>51 50>54 50>58 51>54 54>58 84>88 84>92 88>91 88>92 91>92 107>109 107>113 109>113 113>115
    tolerated: swap_columns 50>58: via.G.pmos+5 below via.T.pmos+2
    tolerated: swap_columns 84>92: via.H.pmos+5 below via.T.pmos+2
"""


# The same for the four tracks' picture, FOUR_TRACKS under the default's
# TAIL: as for the three levels' picture, but for the crossing's. A line
# inserted among the four tracks (5, 6, 9 or 10) moves the half turn's
# centre half a line off them, so that the steps' bends and the ends that
# they hold lose their images, and the declarations refuse the picture: an
# end needs one. So do the moves of a trunk's column that the three levels
# refuse (47>45, 95>98). An edit of
# FOUR_TRACKS alone that moves it against TAIL is misaligned, as there, and
# made in both alike it is checked as the others are.
# A column inserted between the steps and the axis (68, 69), which would
# move the axis half a column off the steps, the tools refuse, as the
# three levels' picture's, for the tail band's labels below. The swaps
# that the three levels' tolerate, 50>58 and 84>92, are tolerated here
# too.
FOUR_TRACKS_EDITS = """
FOUR_TRACKS under TAIL
  FOUR_TRACKS: 23 same, 34 symmetry, 22 misaligned
    moves and swaps: 25 symmetry
    symmetry: insert_columns 96-109 115-127, delete_columns 96 97 116, insert_lines 5 6 9 10, move_column 47>(45 46 49) 95>(94 97 98) 115>(117), swap_columns 27>29 29>33 29>35 33>35 50>51 50>54 50>58 51>54 54>58 84>88 84>92 88>91 88>92 91>92 107>109 107>113 109>113 113>115
    tolerated: insert_lines 11: wire.C10.L3-low+2 left of wire.G.low-pmos+3
    tolerated: insert_lines 16: wire.T.L1-pmos+3 left of wire.P.pmos+1-drain
    tolerated: swap_columns 50>58: via.G.pmos+5 below via.T.pmos+2
    tolerated: swap_columns 84>92: via.H.pmos+5 below via.T.pmos+2
  TAIL: 1 same, 141 misaligned
    moves and swaps: 64 misaligned
  all alike: 8 same, 14 symmetry
    moves and swaps: 25 symmetry
    symmetry: insert_columns 25-29 43-47, delete_columns 25 43 45 46, move_column 47>(45 46 49) 95>(94 97 98) 115>(117), swap_columns 27>29 29>33 29>35 33>35 50>51 50>54 50>58 51>54 54>58 84>88 84>92 88>91 88>92 91>92 107>109 107>113 109>113 113>115
    tolerated: swap_columns 50>58: via.G.pmos+5 below via.T.pmos+2
    tolerated: swap_columns 84>92: via.H.pmos+5 below via.T.pmos+2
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
                "line 7, column 71: the overlay's via touches a via below, a line "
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
            '  mirror_x 0, 27 pairs: mirror_x({"M1.d": "M10.d"}, inp="inn", '
            'outp="outn", A="B", I="J", C="D", G="H", N="P", E="F")\n',
            expansion.explain(),
        )

    def test_draws_on_both_pdks(self) -> None:
        # The orders draw() completes from the lowering's proof, all in one
        # pass, by PDK: 117 on gf180mcuD and 105 on sky130A (95 and 109
        # without the clock's spacing from the outputs), most of them the
        # collectors' vias and buses below the clock's jog and the internal
        # nodes' drains, on m2, which the proof lacks pair by pair. Among
        # them, on both: the top of the input's column E below the foot of
        # the clock's column C, on m3, where their pads face; G's via on the crossing's middle
        # track left of outp's step, on m2; vdd's landing on the rail's left
        # end below the via and the track above it, which the vdd row, on
        # its own layers, keeps only a grid off it, on via2 and m2 but not
        # m3, on which their column C10 joins them; and C's foot below outn's
        # trunk's foot, two m2 to m3 vias that the expansion orders on m2,
        # where they face, whose m3 pads the proof needs apart too. On both,
        # the latch's gate is below the PMOS row's on the left, on m1 (on
        # sky130A on the right too); on sky130A the internal node's column's
        # top below vdd's landing, on m3, and the latch's outn drain below
        # its source, on m2, which doesn't keep the trunk's foot clear too.
        # All of them, by a digest of the sorted list, which the failure
        # lists to re-pin.
        everywhere = [
            ("bottom_to_top", ("via.E.clock+1", "via.C.clock"), ("m3",)),
            ("left_to_right", ("via.G.mid", "wire.G+3.upper-mid"), ("m2",)),
            ("bottom_to_top", ("vdd.landing", "via.C10.below"), ("via2", "m2")),
            ("bottom_to_top", ("via.C.jog", "via.N.drain"), ("m3",)),
            ("bottom_to_top", ("via.N.drain", "latch.M1.d.sd.access.via"), ("m2",)),
        ]
        completed = {
            "gf180mcuD": (
                117,
                [
                    *everywhere,
                    (
                        "bottom_to_top",
                        ("latch.outp.gate.access.via", "pmos.outp.gate.access.via"),
                        ("m1",),
                    ),
                ],
            ),
            "sky130A": (
                105,
                [
                    *everywhere,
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
        digests = {"gf180mcuD": "275d4419c97c0425", "sky130A": "2b11a0b07052fb09"}
        for pdk_name, (count, among) in completed.items():
            with self.subTest(pdk=pdk_name):
                pdk = pdks.load(pdk_name)
                layout = Layout(strongarm(params(pdk_name), pdk), pdk)
                counted = mock.patch(
                    "ic.ledare.layout.routing.pictures.expansion.lower",
                    wraps=lowering.lower,
                )
                with counted as lower:
                    drawn = draw_strongarm(params(pdk_name), layout)
                self.assertEqual(lower.call_count, 2)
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
        # with the turns that held, in which the picture draws: on
        # gf180mcuD the gates' channel 5 nm wider; on sky130A it and the
        # tail's channel. The room of the first turned orders, which counts
        # orders that a later pass turned and that hold so, asked 100 nm
        # more of two other channels on gf180mcuD and 370 nm on sky130A. The
        # room is the least for the orders that draw added on the nearer
        # rows, which wider rows don't all need: on sky130A the picture
        # draws with the tail's channel 5 nm narrower than it asks.
        cases = {
            "gf180mcuD": (
                (160, 1545, 790, 715, 160),
                (160, 1550, 790, 715, 160),
                (),
            ),
            "sky130A": (
                (65, 980, 640, 370, 65),
                (65, 1020, 640, 395, 65),
                ((65, 1020, 640, 390, 65),),
            ),
        }
        for pdk_name, (near, room, less) in cases.items():
            pdk = pdks.load(pdk_name)
            p = params(pdk_name)

            def drawn_at(gaps: Sequence[int]) -> Layout:
                layout = Layout(strongarm(p, pdk), pdk)

                def placed(at: Layout) -> NativeRows:
                    rows = place_strongarm(Layout(at.schematic, at.pdk)).rows
                    return at.place_rows(*(r.declaration for r in rows), gaps=gaps)

                with mock.patch.object(default_module, "place_strongarm", placed):
                    draw_strongarm(p, layout)
                return layout

            with self.subTest(pdk=pdk_name):
                with self.assertRaises(ConstraintError) as caught:
                    drawn_at(near)
                found = caught.exception.room
                assert found is not None and found.gaps is not None
                self.assertEqual(tuple(g.least for g in found.gaps), room)
                self.assertTrue(
                    str(caught.exception)
                    .split("\n")[-1]
                    .startswith("Kept by line rather than turned left to right")
                )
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
        # than the picture draws in. The derived gaps are the least that
        # draw: with the gates' channel a grid step narrower, pinned, the
        # picture doesn't (the others are as near as the constraints let
        # them be, the first room's from the rules' gaps).
        derived = {
            "gf180mcuD": (160, 1550, 790, 715, 160),
            "sky130A": (65, 1020, 640, 370, 65),
        }
        for pdk_name, gaps_derived in derived.items():
            with self.subTest(pdk=pdk_name):
                pdk = pdks.load(pdk_name)
                p = params(pdk_name)
                grid = pdk.descriptor.grid_nm

                def drawn_at(gaps: Sequence[Gap]) -> Layout:
                    layout = Layout(strongarm(p, pdk), pdk)

                    def placed(at: Layout) -> NativeRows:
                        rows = place_strongarm(Layout(at.schematic, at.pdk)).rows
                        return at.place_rows(*(r.declaration for r in rows), gaps=gaps)

                    with mock.patch.object(default_module, "place_strongarm", placed):
                        draw_strongarm(p, layout)
                    return layout

                native = drawn_at([auto] * len(gaps_derived)).native_rows
                assert native is not None
                self.assertEqual(tuple(gaps(native)), gaps_derived)
                narrower = list(gaps_derived)
                narrower[1] -= grid
                with self.assertRaises(ConstraintError):
                    drawn_at(narrower)

    def test_keeps_the_clock_from_the_outputs_as_stated(self) -> None:
        # The picture states the clock's metal twice each layer's least
        # spacing from the outputs' (TECHNIQUES), on m2 and m3, which holds
        # on both PDKs. On gf180mcuD the block's gates' channel is taller for
        # it (_SPACED_GATES): without, the clock's gate track stands too near
        # outp's gate access below it, and draw()'s turn of the latch's and
        # the PMOS row's outp gate accesses to stand side by side instead
        # contradicts their contacts.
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
        pdk = pdks.load("gf180mcuD")
        layout = Layout(strongarm(params(pdk.name), pdk), pdk)
        native = unspaced(layout)
        expansion = expand(
            routing(),
            native,
            name="strongarm",
            symmetry=[SYMMETRY],
            techniques=TECHNIQUES,
        )
        with self.assertRaisesRegex(
            ConstraintError, "latch.outp.gate.access.via .* left of pmos.outp.gate"
        ):
            draw(layout, expansion, native)

    def test_unspaced_is_the_blocks_placement_but_for_the_gates_channel(
        self,
    ) -> None:
        # Placed again from its rows' envelopes, the block's placement is
        # the same, so that unspaced() differs from it only where it means
        # to.
        for pdk_name in strongarm_parameters.PROCESSES:
            with self.subTest(pdk=pdk_name):
                pdk = pdks.load(pdk_name)
                block = strongarm(params(pdk_name), pdk)
                placed = place_strongarm(Layout(block, pdk))
                again = Layout(block, pdk).place_rows(
                    *(row.declaration for row in placed.rows), gaps=gaps(placed)
                )
                self.assertEqual(again.shapes, placed.shapes)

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
                        'clear("pair"): clk\'s m3 column at L22C29 is within '
                        "pair's brackets; clk's m3 column at L22C113 is within "
                        "pair's brackets (pair's brackets, L22–23C10–132, hold the "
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

            def draws(texts: Sequence[str], symmetry: Sequence[Symmetry]) -> str:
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
            notes[(9, 73)],
            "◦ end.T+3.low: wire.low.T+3-H ends at nothing, held at the image of "
            "bend.E+4.low (L10C68) under mirror_x 0, and at the image of "
            "end.E+4.high (L4C68) under half_turn 1",
        )
        self.assertEqual(
            notes[(7, 64)],
            "◦ end.E+1.high+4: wire.high+4.N-E+1 ends at nothing, held at the image of "
            "end.T+6.high+2 (L6C77) under half_turn 1",
        )

    def test_draws_the_crossing_with_the_rows_engines_gaps(self) -> None:
        # The orders draw() completes, all in one pass, by PDK, each on the
        # layers that the proof names: as the three levels' picture's
        # (StrongArmPictureTest), but for its step, which the ends hold;
        # all of them by a digest, which the failure lists to re-pin. With
        # the clock kept from the outputs, 115 and 103 (93 and 107 without).
        everywhere = [
            ("bottom_to_top", ("via.E.clock+1", "via.C.clock"), ("m3",)),
            ("bottom_to_top", ("vdd.landing", "via.C10.low+1"), ("via2", "m2")),
            ("bottom_to_top", ("via.C.jog", "via.N.drain"), ("m3",)),
            (
                "bottom_to_top",
                ("via.N.drain", "latch.M1.d.sd.access.via"),
                ("m2",),
            ),
        ]
        completed = {
            "gf180mcuD": (
                115,
                [
                    *everywhere,
                    (
                        "bottom_to_top",
                        ("pair.M1.d.sd.collect.via0", "via.C.jog"),
                        ("m2",),
                    ),
                    (
                        "bottom_to_top",
                        ("latch.outp.gate.access.via", "pmos.outp.gate.access.via"),
                        ("m1",),
                    ),
                ],
            ),
            "sky130A": (
                103,
                [
                    *everywhere,
                    ("bottom_to_top", ("via.A.pmos+1", "vdd.landing"), ("m3",)),
                    (
                        "bottom_to_top",
                        ("latch.outp.gate.access.via", "pmos.outp.gate.access.via"),
                        ("m1",),
                    ),
                    (
                        "bottom_to_top",
                        ("pair.M1.d.sd.collect.via1", "via.C.jog"),
                        ("m2",),
                    ),
                    (
                        "bottom_to_top",
                        ("latch.outn.sd.access.via", "latch.M1.d.sd.access.via"),
                        ("m2",),
                    ),
                ],
            ),
        }
        digests = {"gf180mcuD": "412cda80834cf870", "sky130A": "fe1637ab97d3cf6d"}
        for pdk_name, (count, among) in completed.items():
            with self.subTest(pdk=pdk_name):
                pdk = pdks.load(pdk_name)
                layout = Layout(strongarm(params(pdk_name), pdk), pdk)
                counted = mock.patch(
                    "ic.ledare.layout.routing.pictures.expansion.lower",
                    wraps=lowering.lower,
                )
                with counted as lower:
                    drawn = draw_four_tracks(params(pdk_name), layout)
                self.assertEqual(lower.call_count, 2)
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
                rows = dimensions(Tech(pdk))
                # The rows engine's tracks are as wide as a via's pad, which
                # on sky130A is wider than m2's least width that the
                # picture draws, so the metal's edges are compared: on the
                # outer tracks, each step and the end at its image across
                # the axis as far apart as rows/crossing.py puts them...
                for step, end in (
                    ("wire.low.G-E+4", "wire.low.T+3-H"),
                    ("wire.high.G-E+4", "wire.high.T+3-H"),
                ):
                    left, right = shapes[step], shapes[end]
                    self.assertEqual(left.x1 + right.x0, 2 * axis, (step, end))
                    gap = right.x0 - left.x1
                    self.assertEqual(gap, 2 * (rows.jog - rows.track // 2))
                # ...and on the middle tracks, each stub a spacing short of
                # the other's step.
                for left, right in (
                    ("wire.high+4.N-E+1", "wire.high+4.E+4-P"),
                    ("wire.high+2.N-T+3", "wire.high+2.T+6-P"),
                ):
                    gap = shapes[right].x0 - shapes[left].x1
                    self.assertEqual(gap, rows.track_space, (left, right))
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

            def draws(texts: Sequence[str], symmetry: Sequence[Symmetry]) -> str:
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
    """Each layout's pictures, with its declarations, a check per file, as
    the check needs every picture of the module that it checks. The four
    tracks' file draws the default's TAIL over its own picture, which its
    check reads from the default's file (``imported``)."""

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

        with self.subTest(module="strongarm_layout"):
            assert_edits_keep_routing(
                self,
                default_module,
                [(Composition(("ROUTING",), "TAIL"), routing())],
                expanded,
                symmetry=[SYMMETRY],
                expected=EDITS,
            )
        with self.subTest(module="strongarm_four_tracks_layout"):
            assert_edits_keep_routing(
                self,
                four_tracks_module,
                [(Composition(("FOUR_TRACKS",), "TAIL"), four_tracks_routing())],
                expanded,
                symmetry=FOUR_TRACKS_SYMMETRY,
                expected=FOUR_TRACKS_EDITS,
                imported=[default_module],
            )


if __name__ == "__main__":
    sharded_unittest.main()
