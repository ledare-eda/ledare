"""The StrongARM's four-track picture is kept formatted, draws what the
default picture does but for the crossing, is symmetric, crosses its
outputs with the rows engine's gaps, and keeps its routing through every
edit that the edit tools accept, on both PDKs, but for the edits that
change what its symmetry check finds, which it pins.

DRC, LVS and the parasitic-symmetry check are
:strongarm_four_tracks_picture_check_test_<pdk>, the matched groups'
geometry :strongarm_four_tracks_picture_matching_test_<pdk>, and what it
draws :strongarm_four_tracks_picture_layout_golden.
"""

import textwrap
import unittest
from collections.abc import Sequence
from pathlib import Path
from unittest import mock

from python.runfiles import runfiles

from ic.blocks.strongarm import strongarm_four_tracks_picture, strongarm_picture
from ic.blocks.strongarm.strongarm import strongarm
from ic.blocks.strongarm.strongarm_four_tracks_picture import (
    DECLARATIONS,
    FOUR_TRACKS,
    TAIL,
    draw_four_tracks,
    routing,
)
from ic.blocks.strongarm.strongarm_pb2 import StrongArmParams
from ic.blocks.strongarm.strongarm_picture import TECHNIQUES, place_strongarm, undrawn
from ic.ledare import parameters
from ic.ledare.layout.layout import Layout, LayoutError, NativeRows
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
from ic.ledare.layout.rows.dimensions import dimensions
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdks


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


# How many edits the tools accept on the picture, and what they do, alike on
# both PDKs: as for the three levels' picture (strongarm_picture_test), but
# for the crossing's. A line inserted among the four tracks (5, 6, 9 or 10)
# moves the half turn's centre half a line off them, so that the steps'
# bends and the ends that they hold lose their images, and the
# declarations refuse the picture: an end needs one. So do the moves of a
# trunk's column that the three levels refuse (47>45, 95>98). An edit of
# FOUR_TRACKS alone that moves it against TAIL is misaligned, as there, and
# made in both alike it is checked as the others are.
# A column inserted between the steps and the axis (68, 69), which would
# move the axis half a column off the steps, the tools refuse, as the
# three levels' picture's, for the tail band's labels below. The swaps
# that the three levels' tolerate, 50>58 and 84>92, are tolerated here
# too.
EDITS = """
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


class FourTracksPictureTest(unittest.TestCase):
    def test_pictures_are_kept_formatted(self) -> None:
        for text in (FOUR_TRACKS, TAIL):
            source = textwrap.dedent(text).strip("\n") + "\n"
            self.assertEqual(parse(text).formatted(), source)

    def expanded(self, pdk_name: str) -> Expansion:
        pdk = pdks.load(pdk_name)
        native = place_strongarm(Layout(strongarm(params(pdk_name), pdk), pdk))
        return expand(
            routing(),
            native,
            name="strongarm",
            symmetry=DECLARATIONS,
            techniques=TECHNIQUES,
        )

    def test_it_draws_what_the_default_picture_does_but_the_crossing(self) -> None:
        # The two pictures name the same columns, and draw the same pins
        # and everything from the vdd rail down, the tail's column that an
        # overlay draws there included: they differ in the lines between
        # the outputs' arrows and the vdd rail, where the outputs cross, on
        # three levels or on four tracks.
        default = strongarm_picture.ROUTING.split("\n")
        four = FOUR_TRACKS.split("\n")

        def at(lines: Sequence[str], label: str) -> int:
            return next(i for i, line in enumerate(lines) if line.startswith(label))

        # The columns' names; the outputs' and the clock's arrows and ports,
        # whose line the default names top.
        self.assertEqual(four[1], default[1])
        self.assertEqual(four[2:4], [default[2].replace("top", "   ", 1), default[3]])
        # From the vdd rail down.
        self.assertEqual(four[at(four, "vdd") :], default[at(default, "vdd") :])
        self.assertEqual(TAIL, strongarm_picture.TAIL)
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
        # (strongarm_picture_test), but for its step, which the ends hold;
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
        # As the three levels' picture (strongarm_picture_test): every
        # rows-engine choice, four tracks among them.
        choices = [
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
        pdk = pdks.load("sky130A")
        files = params(pdk.name)
        self.assertEqual(undrawn(files), [])
        for field, value in choices:
            with self.subTest(field=field, value=value):
                p = with_choice(files, field, value)
                layout = Layout(strongarm(p, pdk), pdk)
                with self.assertRaisesRegex(
                    LayoutError,
                    f"doesn't draw {field}: {value}: .*so these fields are deprecated",
                ):
                    draw_four_tracks(p, layout)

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

        assert_edits_keep_routing(
            self,
            strongarm_four_tracks_picture,
            [(Composition(("FOUR_TRACKS",), "TAIL"), routing())],
            expanded,
            symmetry=DECLARATIONS,
            expected=EDITS,
        )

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
                    routing(),
                    native,
                    name="strongarm",
                    symmetry=DECLARATIONS,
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
                    draws, [FOUR_TRACKS, TAIL], DECLARATIONS, names
                )
                self.assertEqual(relabelled, first)


if __name__ == "__main__":
    unittest.main()
