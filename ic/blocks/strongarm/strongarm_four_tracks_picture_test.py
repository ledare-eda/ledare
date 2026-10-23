"""The StrongARM's four-track picture is kept formatted, symmetric but for
the clock's via under the tail's column, crosses its outputs with the rows
engine's gaps, and keeps its routing through every edit that the edit tools
accept, on both PDKs, but for the edits that change what its symmetry check
finds, which it pins.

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

from ic.blocks.strongarm import strongarm_four_tracks_picture
from ic.blocks.strongarm.strongarm import strongarm
from ic.blocks.strongarm.strongarm_four_tracks_picture import (
    DECLARATIONS,
    FOUR_TRACKS,
    draw_four_tracks,
    routing,
)
from ic.blocks.strongarm.strongarm_pb2 import StrongArmParams
from ic.blocks.strongarm.strongarm_picture import place_strongarm, undrawn
from ic.ledare import parameters
from ic.ledare.layout.layout import Layout, LayoutError, NativeRows
from ic.ledare.layout.routing import lowering
from ic.ledare.layout.routing.pictures import (
    Expansion,
    Picture,
    Symmetry,
    draw,
    expand,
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
# moves the half turn's centre half a line off them, and a column inserted
# between the steps and the axis (68, 69) moves the axis half a column off
# the steps, so that their bends and the ends that they hold lose their
# images, and the declarations refuse the picture: an end needs one. So do
# a swap of outn's step's column with the clock's via's beside it (73>74),
# and the moves of a trunk's column that the three levels refuse (47>45, 95>98).
# The two swaps that change the three levels' routing change this one's, as
# the picture says they would: 17>33 and 109>125 put the outer column's via
# at latch+1 (A, B) facing the vdd row, which the expansion then orders it
# below on every layer. The swaps that the three levels' tolerate, 50>58
# and 84>92, are tolerated here too.
EDITS = """
FOUR_TRACKS
  FOUR_TRACKS: 34 same, 50 symmetry
    moves and swaps: 27 symmetry, 2 changed
    symmetry: insert_columns 11 25-29 43-47 68 69 96-109 115-125 132, delete_columns 25 43 45 46 96 97 116, insert_lines 5 6 9 10, move_column 47>(45 46 49) 95>(94 97 98) 115>(117), swap_columns 17>125 27>29 29>33 29>35 33>35 50>51 50>54 50>58 51>54 54>58 73>74 84>88 84>92 88>91 88>92 91>92 107>109 107>113 109>113 113>115
    changed: swap_columns 17>33 109>125 (orders lost 0, gained 1)
    tolerated: insert_lines 11: wire.C10.L3-low+2 left of wire.G.low-pmos+3
    tolerated: insert_lines 16: wire.T.L1-pmos+3 left of wire.P.pmos+1-latch+2
    tolerated: swap_columns 50>58: via.G.pmos+5 below via.T.pmos+2
    tolerated: swap_columns 84>92: via.H.pmos+5 below via.T.pmos+2
"""


class FourTracksPictureTest(unittest.TestCase):
    def test_picture_is_kept_formatted(self) -> None:
        source = textwrap.dedent(FOUR_TRACKS).strip("\n") + "\n"
        self.assertEqual(parse(FOUR_TRACKS).formatted(), source)

    def expanded(self, pdk_name: str) -> Expansion:
        pdk = pdks.load(pdk_name)
        native = place_strongarm(Layout(strongarm(params(pdk_name), pdk), pdk))
        return expand(routing(), native, name="strongarm", symmetry=DECLARATIONS)

    def test_only_the_clocks_via_is_asymmetric(self) -> None:
        # The steps and the ends that mirror_x pairs are drawn unlike each
        # other, but the half turn pairs each with its like.
        self.assertEqual(
            self.expanded("gf180mcuD").asymmetric,
            ("tail.clk.gate.access.via has no image (mirror_x 0)",),
        )

    def test_explain_gives_each_end_its_images(self) -> None:
        notes = dict(self.expanded("gf180mcuD").notes)
        self.assertEqual(
            notes[(9, 73)],
            "◦ end.T+3.low: wire.low.T+3-H ends at nothing, held at the image of "
            "bend.N+21.low (L10C68) under mirror_x 0, and at the image of "
            "end.N+21.high (L4C68) under half_turn 1",
        )
        self.assertEqual(
            notes[(7, 64)],
            "◦ end.N+18.high+4: wire.high+4.N-N+18 ends at nothing, held at the image of "
            "end.T+6.high+2 (L6C77) under half_turn 1",
        )

    def test_draws_the_crossing_with_the_rows_engines_gaps(self) -> None:
        # The orders draw() completes, all in one pass, by PDK, each on the
        # layers that the proof names: as the three levels' picture's
        # (strongarm_picture_test), but for its step, which the ends hold;
        # all of them by a digest, which the failure lists to re-pin.
        everywhere = [
            (
                "bottom_to_top",
                ("pair.inp.gate.access.via", "via.C.pair+2"),
                ("via2", "m2", "m3"),
            ),
            ("bottom_to_top", ("vdd.landing", "via.C10.low+1"), ("via2", "m2")),
            ("bottom_to_top", ("via.C.latch+3", "via.N.latch+2"), ("m3",)),
            (
                "bottom_to_top",
                ("via.N.latch+2", "latch.M1.d.sd.access.via"),
                ("m2",),
            ),
        ]
        completed = {
            "gf180mcuD": (
                97,
                [
                    *everywhere,
                    (
                        "bottom_to_top",
                        ("pair.M1.d.sd.collect.via0", "via.C.latch+3"),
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
                109,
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
                        ("pair.M1.d.sd.collect.via1", "via.C.latch+3"),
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
        digests = {"gf180mcuD": "6494c69cccc57dc1", "sky130A": "602ba32e3a5b27e5"}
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
                    ("wire.low.G-N+21", "wire.low.T+3-H"),
                    ("wire.high.G-N+21", "wire.high.T+3-H"),
                ):
                    left, right = shapes[step], shapes[end]
                    self.assertEqual(left.x1 + right.x0, 2 * axis, (step, end))
                    gap = right.x0 - left.x1
                    self.assertEqual(gap, 2 * (rows.jog - rows.track // 2))
                # ...and on the middle tracks, each stub a spacing short of
                # the other's step.
                for left, right in (
                    ("wire.high+4.N-N+18", "wire.high+4.N+21-P"),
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

    def test_takes_four_tracks_and_refuses_what_it_does_not_draw(self) -> None:
        # As the three levels' picture (strongarm_picture_test), but it
        # takes FOUR_TRACKS, which it draws, besides the parameter file's
        # choice: on gf180mcuD every crossing, and on sky130A, whose file
        # chooses four tracks, it refuses two.
        for pdk_name in ("gf180mcuD", "sky130A"):
            files = params(pdk_name)
            self.assertEqual(undrawn(files, pdk_name, crossing="four_tracks"), [])
            p = with_choice(files, "outputs_crossing", "FOUR_TRACKS")
            self.assertEqual(undrawn(p, pdk_name, crossing="four_tracks"), [])
        # gf180mcuD's file chooses two tracks, which it takes too, and it
        # draws with four.
        pdk = pdks.load("gf180mcuD")
        p = with_choice(params(pdk.name), "outputs_crossing", "FOUR_TRACKS")
        draw_four_tracks(p, Layout(strongarm(p, pdk), pdk))
        pdk = pdks.load("sky130A")
        for field, value in (
            ("outputs_crossing", "TWO_TRACKS"),
            ("outputs_pins", "BOTH"),
        ):
            with self.subTest(field=field, value=value):
                p = with_choice(params(pdk.name), field, value)
                layout = Layout(strongarm(p, pdk), pdk)
                with self.assertRaisesRegex(
                    LayoutError, f"doesn't draw {field}: {value}: .*--layout="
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
            return expand(picture, native, name="strongarm", symmetry=symmetry)

        assert_edits_keep_routing(
            self,
            strongarm_four_tracks_picture,
            [(Composition(("FOUR_TRACKS",)), routing())],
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
                    routing(), native, name="strongarm", symmetry=DECLARATIONS
                )
                first, renamed = fingerprints(placed, drawn(layout, expansion, native))
                self.assertEqual(renamed, first)

    def test_relabelled_columns_and_lines_draw_the_same(self) -> None:
        # The picture's columns and lines relabelled so that their names
        # sort the other way round, its half turn's centre and lines with
        # them, draw the same layout (ic/ledare/layout/routing/renaming.py).
        names = relabelling(FOUR_TRACKS)
        for pdk_name in ("gf180mcuD", "sky130A"):
            pdk = pdks.load(pdk_name)
            p = params(pdk_name)

            def draws(texts: Sequence[str], symmetry: Sequence[Symmetry]) -> str:
                layout = Layout(strongarm(p, pdk), pdk)
                native = place_strongarm(layout)
                (text,) = texts
                expansion = expand(
                    parse(text), native, name="strongarm", symmetry=symmetry
                )
                draw(layout, expansion, native)
                return layout.cell.fingerprint()

            with self.subTest(pdk=pdk_name):
                first, relabelled = relabelled_fingerprints(
                    draws, [FOUR_TRACKS], DECLARATIONS, names
                )
                self.assertEqual(relabelled, first)


if __name__ == "__main__":
    unittest.main()
