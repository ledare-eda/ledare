"""The StrongARM's two layouts, the default (strongarm_layout.py) and the
alternative (strongarm_four_tracks_layout.py), tested together, as the
alternative's picture, and so its tests, are the default's but for the
crossing. The default's picture is kept formatted,
symmetric but for the outputs' steps and trunks' vias in their crossing,
drawable, draws its inputs' pins where the parameters state and its rails to
its left and right edges, and refuses the parameters' choices that it
doesn't draw. The four tracks' picture, the alternative, is kept formatted,
draws what the default's does but for the crossing, is symmetric, crosses
its outputs with the rows engine's gaps, and refuses those choices too. Each
keeps its routing through every edit that the edit tools accept, on both
PDKs, but for the edits that change what its symmetry check finds, which the
test pins.

The default is the block's layout, so DRC, LVS and the parasitic-symmetry
check are the block's own (:strongarm_<pdk>_drc, :strongarm_<pdk>_lvs and
:strongarm_<pdk>_symmetry), and :strongarm_layout_golden pins what it
draws. The alternative's DRC, LVS and parasitic-symmetry check are
:strongarm_four_tracks_check_test_<pdk>, the matched groups' geometry
:strongarm_four_tracks_matching_test_<pdk>, and what it draws
:strongarm_four_tracks_layout_golden.
"""

import re
import textwrap
import unittest
from collections.abc import Sequence
from pathlib import Path
from unittest import mock

from python.runfiles import runfiles

from ic.blocks.strongarm import strongarm_four_tracks_layout as four_tracks_module
from ic.blocks.strongarm import strongarm_layout as default_module
from ic.blocks.strongarm.strongarm import strongarm
from ic.blocks.strongarm.strongarm_four_tracks_layout import (
    FOUR_TRACKS,
    FOUR_TRACKS_SYMMETRY,
    draw_four_tracks,
    four_tracks_routing,
)
from ic.blocks.strongarm.strongarm_layout import (
    ROUTING,
    SYMMETRY,
    TAIL,
    TECHNIQUES,
    draw_strongarm,
    place_strongarm,
    routing,
    undrawn,
)
from ic.blocks.strongarm.strongarm_pb2 import StrongArmParams
from ic.ledare import parameters, units
from ic.ledare.layout.layout import Layout, LayoutError, NativeRows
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


def params(name: str) -> StrongArmParams:
    files = runfiles.Create()
    assert files is not None
    path = files.Rlocation(f"_main/ic/blocks/strongarm/params/{name}.textproto")
    assert path is not None
    return parameters.parse(Path(path).read_text(), StrongArmParams)


def with_choice(p: StrongArmParams, field: str, value: str) -> StrongArmParams:
    """`p` with the enum `field` set to `value`, as a sweep's variant sets it."""
    changed = StrongArmParams()
    changed.CopyFrom(p)
    descriptor = changed.DESCRIPTOR
    assert descriptor is not None
    enum = descriptor.fields_by_name[field].enum_type
    assert enum is not None
    setattr(changed, field, enum.values_by_name[value].number)
    return changed


# The rows-engine layout's choices, deprecated fields that the parameter
# files don't set, which both pictures refuse.
DEPRECATED_CHOICES = [
    ("input_pair", "PLAIN"),
    ("input_pair", "CROSS_COUPLED_QUAD"),
    ("quad_crossings", "BELOW_QUAD"),
    ("input_pair_columns", "ANY"),
    ("input_pair_columns", "CLEAR"),
    ("outputs_reach", "TOP"),
    ("outputs_reach", "FULL"),
    ("inputs_reach", "BOTTOM"),
    ("outputs_pins", "ONE"),
    ("outputs_crossing", "TWO_TRACKS"),
    ("outputs_crossing", "FOUR_TRACKS"),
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


class StrongArmLayoutTest(unittest.TestCase):
    def test_pictures_are_kept_formatted(self) -> None:
        for text in (ROUTING, TAIL):
            source = textwrap.dedent(text).strip("\n") + "\n"
            self.assertEqual(parse(text).formatted(), source)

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
                self.assertEqual(
                    {p.net for p in layout.cell.pins},
                    {"inp", "inn", "outp", "outn", "clk", "vdd", "vss"},
                )
                # A port a parent joins at an edge has one pin, reaching it.
                box = layout.cell.bbox
                for net, edge in layout.schematic.edges.items():
                    (pin,) = [p for p in layout.cell.pins if p.net == net]
                    reach = (
                        pin.rect.y1 == box.y1
                        if edge == "top"
                        else (pin.rect.y0 == box.y0)
                    )
                    self.assertTrue(reach, (net, edge))

    def test_draws_the_pins_where_stated_and_the_rails_to_the_edges(self) -> None:
        for pdk_name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk_name):
                pdk = pdks.load(pdk_name)
                p = params(pdk_name)
                layout = Layout(strongarm(p, pdk), pdk)
                draw_strongarm(p, layout)
                cell = layout.finish()
                box = cell.bbox
                stated = {pin.port: units.length_nm(pin.at) for pin in p.pins}
                for port in ("inp", "inn"):
                    (pin,) = [q for q in cell.pins if q.net == port]
                    self.assertEqual(pin.rect.x0 + pin.rect.x1, 2 * stated[port])
                    self.assertEqual(pin.rect.y0, box.y0)
                # Each supply's pins are its rail's ends, at the left and
                # right edges.
                for net in ("vdd", "vss"):
                    left, right = sorted(
                        (q.rect for q in cell.pins if q.net == net),
                        key=lambda r: r.x0,
                    )
                    self.assertEqual((left.x0, right.x1), (box.x0, box.x1))
                    self.assertEqual((left.y0, left.y1), (right.y0, right.y1))
                self.assertEqual(layout.abutting, {"top", "bottom", "left", "right"})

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

    def test_refuses_the_choices_that_it_does_not_draw(self) -> None:
        # The rows-engine layout's choices (DEPRECATED_CHOICES) are refused,
        # by name, set to anything, the picture's own drawing among them, so
        # that a sweep over one fails rather than drawing the same picture
        # for each variant.
        for pdk_name in ("gf180mcuD", "sky130A"):
            pdk = pdks.load(pdk_name)
            files = params(pdk_name)
            self.assertEqual(undrawn(files), [])
            for field, value in DEPRECATED_CHOICES:
                with self.subTest(pdk=pdk_name, field=field, value=value):
                    p = with_choice(files, field, value)
                    layout = Layout(strongarm(p, pdk), pdk)
                    with self.assertRaisesRegex(
                        LayoutError,
                        f"doesn't draw {field}: {value}: .*so these fields are "
                        "deprecated",
                    ):
                        draw_strongarm(p, layout)

    def test_keeps_the_clock_from_the_outputs(self) -> None:
        # On each layer from m2 up where both are drawn, m2 and m3, twice the
        # layer's least spacing. On gf180mcuD the gates' channel is taller
        # for it (_SPACED_GATES): without, the clock's gate track stands too
        # near outp's gate access below it, and draw()'s
        # turn of the latch's and the PMOS row's outp gate accesses to stand
        # side by side instead contradicts their contacts.
        for pdk_name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk_name):
                pdk = pdks.load(pdk_name)
                p = params(pdk_name)
                layout = Layout(strongarm(p, pdk), pdk)
                native = place_strongarm(layout)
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
                layout = Layout(strongarm(p, pdk), pdk)
                draw_strongarm(p, layout)
                cell = layout.finish()
                tech = layout.tech
                for m in ("m2", "m3"):
                    gap = min(
                        max(
                            s.rect.x0 - f.rect.x1,
                            f.rect.x0 - s.rect.x1,
                            s.rect.y0 - f.rect.y1,
                            f.rect.y0 - s.rect.y1,
                        )
                        for f in cell.shapes
                        if f.layer == m and f.net == "clk"
                        for s in cell.shapes
                        if s.layer == m and s.net in ("outp", "outn")
                    )
                    self.assertGreaterEqual(gap, 2 * tech.space(m), m)
        pdk = pdks.load("gf180mcuD")
        layout = Layout(strongarm(params(pdk.name), pdk), pdk)
        native = place_strongarm(layout, spaced=False)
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

    def test_its_clock_over_the_pair_keeps_it_from_stating_it_clear(self) -> None:
        # The pair's matching shortfall, "no unrelated metal" (BUILD.bazel):
        # the clock's columns C and D rise over it, which expand names, on
        # either PDK, as the picture is one text.
        for pdk_name in ("gf180mcuD", "sky130A"):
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

    def test_reversed_names_draw_the_same(self) -> None:
        # The lowering draws the graph the same whatever its objects are
        # called (ic/ledare/layout/routing/renaming.py): renaming the column
        # G as Q once moved the outputs' steps.
        for pdk_name in ("gf180mcuD", "sky130A"):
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
        for pdk_name in ("gf180mcuD", "sky130A"):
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


class FourTracksLayoutTest(unittest.TestCase):
    def test_picture_is_kept_formatted(self) -> None:
        # TAIL, drawn over it too, is StrongArmLayoutTest's.
        source = textwrap.dedent(FOUR_TRACKS).strip("\n") + "\n"
        self.assertEqual(parse(FOUR_TRACKS).formatted(), source)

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

    def test_it_draws_what_the_default_picture_does_but_the_crossing(self) -> None:
        # The two pictures name the same columns, and draw the same pins
        # and everything from the vdd rail down, the tail's column that an
        # overlay draws there included (TAIL, over both): they differ in the
        # lines between the outputs' arrows and the vdd rail, where the
        # outputs cross, on three levels or on four tracks.
        default = ROUTING.split("\n")
        four = FOUR_TRACKS.split("\n")

        def at(lines: Sequence[str], label: str) -> int:
            return next(i for i, line in enumerate(lines) if line.startswith(label))

        # The columns' names; the outputs' and the clock's arrows and ports,
        # whose line the default names top.
        self.assertEqual(four[1], default[1])
        self.assertEqual(four[2:4], [default[2].replace("top", "   ", 1), default[3]])
        # From the vdd rail down.
        self.assertEqual(four[at(four, "vdd") :], default[at(default, "vdd") :])
        # Twenty-one lines and the text's last line break.
        self.assertEqual(len(default) - at(default, "vdd"), 22)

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
        # (StrongArmLayoutTest), but for its step, which the ends hold;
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

    def test_refuses_the_choices_that_it_does_not_draw(self) -> None:
        # As the three levels' picture (StrongArmLayoutTest): every
        # rows-engine choice, four tracks among them.
        pdk = pdks.load("sky130A")
        files = params(pdk.name)
        self.assertEqual(undrawn(files), [])
        for field, value in DEPRECATED_CHOICES:
            with self.subTest(field=field, value=value):
                p = with_choice(files, field, value)
                layout = Layout(strongarm(p, pdk), pdk)
                with self.assertRaisesRegex(
                    LayoutError,
                    f"doesn't draw {field}: {value}: .*so these fields are deprecated",
                ):
                    draw_four_tracks(p, layout)

    def test_reversed_names_draw_the_same(self) -> None:
        # The lowering draws the graph the same whatever its objects are
        # called (ic/ledare/layout/routing/renaming.py), the ends that the
        # pulls hold included.
        for pdk_name in ("gf180mcuD", "sky130A"):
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
        for pdk_name in ("gf180mcuD", "sky130A"):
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
        for pdk_name in ("gf180mcuD", "sky130A"):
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
