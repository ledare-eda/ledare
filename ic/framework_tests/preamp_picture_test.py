"""Ledare's pictures, routing and lowering on the preamplifier's picture,
its layout (ic/blocks/preamp/preamp_layout.py): its symmetry check's
report, what explain shows of the inputs' columns over the rows, the
orders that draw() completes, where the tail's columns land on the tail's
track, which a collector can't draw yet (proposals/routing_pictures.md,
gap 7), that names move nothing, and that it keeps its routing through
every edit that the edit tools accept.

The block's own layout tests are in
ic/blocks/preamp/preamp_layout_test.py.
"""

import unittest
from collections.abc import Sequence
from pathlib import Path
from unittest import mock

from python.runfiles import runfiles

from ic.blocks.preamp import preamp_layout
from ic.blocks.preamp.preamp import preamp
from ic.blocks.preamp.preamp_layout import (
    COLUMNS,
    ROUTING,
    SYMMETRY,
    draw_preamp,
    place_preamp,
    routing,
)
from ic.blocks.preamp.preamp_pb2 import PreampParameters
from ic.ledare import parameters
from ic.ledare.layout.layout import Layout, NativeRows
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

PDK = "gf180mcuD"


def params() -> PreampParameters:
    files = runfiles.Create()
    assert files is not None
    path = files.Rlocation(f"_main/ic/blocks/preamp/parameters/{PDK}.textproto")
    assert path is not None
    return parameters.parse(Path(path).read_text(), PreampParameters)


# How many edits the tools accept on each picture, and what they do.
# Inserted or deleted in ROUTING alone, most lines and columns move it
# against COLUMNS, which overlay() then refuses, as does every edit of
# COLUMNS alone but one. In ROUTING alone, a line inserted at 4 or 5,
# between the inputs' top two tracks, takes the step's end at nothing
# there off its image under the half turn about them, and a move of the
# second drain's stub on the tail's track (column 23), or of its image
# (165), one place takes its via off its image under mirror_x. Made alike
# in both, the symmetry check finds otherwise after those, after columns
# inserted or deleted between two named columns on one side of the axis,
# which move the named pairs outside them and not those inside, so that
# their centres disagree, or beside the first drain's stub, and after lines
# inserted between a crossing's tracks. Swapped alike with B (29) or with
# the second drain's stub (23), vdd's column C (36), the nearest to the
# quad's lower row on its left, no longer is, and the column that then is
# is ordered against that row instead.
EDITS = """
ROUTING under COLUMNS
  ROUTING: 15 same, 2 symmetry, 150 misaligned
    moves and swaps: 4 symmetry, 27 misaligned
    symmetry: insert_lines 4 5, move_column 23>(22 25) 165>(164 167)
  COLUMNS: 1 same, 361 misaligned
    moves and swaps: 2145 misaligned
  all alike: 24 same, 126 symmetry
    moves and swaps: 29 symmetry, 2 changed
    symmetry: insert_columns 14-45 49-60 70-82 93 94 114-128 138-169, delete_columns 20 28 35 50 59 61 81 93 107 127 129 138 160 168, insert_lines 8 9 11 12 15 16, move_column 23>(22 25 48-51) 29>(28 31) 49>(51) 60>(59) 72>(74) 82>(81) 94>(96) 106>(105 108) 116>(115) 128>(130) 139>(138) 159>(161) 165>(138-141 164 167), swap_columns 23>29 104>106 152>159 159>165
    changed: swap_columns 23>36 29>36 (orders lost 1, gained 1)
    tolerated: insert_lines 10: wire.F.top-o3 left of wire.G.i0-quad1+1
"""


class PreampPictureTest(unittest.TestCase):
    maxDiff = None

    def expanded(self) -> Expansion:
        pdk = pdks.load(PDK)
        layout = Layout(preamp(params(), pdk), pdk)
        return expand(routing(), place_preamp(layout), name="preamp", symmetry=SYMMETRY)

    def test_symmetric(self) -> None:
        # The crossings are their own images turned half a turn, which the
        # half turns pair, and everything else mirrors.
        self.assertEqual(self.expanded().asymmetric, ())

    def test_explain_draws_the_inputs_columns_over_the_rows(self) -> None:
        # Where COLUMNS covers ROUTING: the inputs' columns over the outputs'
        # crossing's tracks (lines 10 to 16), the supply's rail (17), and the
        # tracks and other nets' vias between the loads and the quad (20 to
        # 22), between the quad's rows (26, 27) and below it (29).
        text = self.expanded().explain()
        self.assertIn(
            "Where an overlay covers the picture below:\n"
            "  L10C82  an m3 run passes over an m2 run, without connecting\n"
            "  L10C106  an m3 run passes over an m2 run, without connecting\n"
            "  L12C60  an m3 run passes over an m2 run, without connecting\n"
            "  L12C82  an m3 run passes over an m2 run, without connecting\n"
            "  L12C106  an m3 run passes over an m2 run, without connecting\n"
            "  L12C128  an m3 run passes over an m2 run, without connecting\n"
            "  L14C60  an m3 run passes over an m2 run, without connecting\n"
            "  L14C82  an m3 run passes over an m2 run, without connecting\n"
            "  L14C106  an m3 run passes over an m2 run, without connecting\n"
            "  L14C128  an m3 run passes over an m2 run, without connecting\n"
            "  L16–17C82  an m3 run passes over an m2 run and the vdd rail, without connecting\n"
            "  L16–17C106  an m3 run passes over an m2 run and the vdd rail, without connecting\n"
            "  L17C60  an m3 run passes over the vdd rail, without connecting\n"
            "  L17C128  an m3 run passes over the vdd rail, without connecting\n"
            "  L20–22C60  an m3 run passes over a via and 2 m2 runs, without connecting\n"
            "  L20–22C82  an m3 run passes over an m2 run, a via and an m2 run, without connecting\n"
            "  L20–22C106  an m3 run passes over an m2 run, a via and an m2 run, without connecting\n"
            "  L20–22C128  an m3 run passes over a via and 2 m2 runs, without connecting\n"
            "  L26–27C60  an m3 run passes over a via and an m2 run, without connecting\n"
            "  L26–27C82  an m3 run passes over a via and an m2 run, without connecting\n"
            "  L26–27C106  an m3 run passes over a via and an m2 run, without connecting\n"
            "  L26–27C128  an m3 run passes over a via and an m2 run, without connecting\n"
            "  L29C82  an m3 run passes over a via, without connecting\n"
            "  L29C106  an m3 run passes over a via, without connecting\n"
            "Elements, by line and column:\n",
            text,
        )

    def test_draws(self) -> None:
        # The orders that draw() completes from the lowering's proof, all in
        # one pass, 20 of them: on m1, each of the upper row's drains on the
        # inputs' columns below the load's gate on the other side of that
        # column, and each of the lower row's gates on the inputs' columns
        # below that row's drain, the escapes of two contacts at one x that
        # the rows, on their own layers, keep apart only by a grid; on m2,
        # the feed from A to the lower row's tail below the tracks and vias
        # beside it, and that row's tail's vias below F's and R's tracks,
        # which the rows' room orders only by line; and the crossings' outer
        # vias left of the steps' columns beside them. All of them, by a
        # digest of the sorted list, which the failure lists to re-pin.
        among = [
            (
                "bottom_to_top",
                ("quad1.outp.sd.access.2.via", "load.outn.gate.access.via"),
                ("m1",),
            ),
            (
                "bottom_to_top",
                ("quad2.inp.gate.access.via", "quad2.outn.sd.access.via"),
                ("m1",),
            ),
            ("bottom_to_top", ("wire.quad1+4.A-C+2", "via.F.quad1+3"), ("m2",)),
            ("left_to_right", ("via.G.i0", "wire.G+9.i1-i0"), ("m2",)),
        ]
        pdk = pdks.load(PDK)
        layout = Layout(preamp(params(), pdk), pdk)
        counted = mock.patch(
            "ic.ledare.layout.routing.pictures.expansion.lower",
            wraps=lowering.lower,
        )
        with counted as lower:
            result = draw_preamp(params(), layout)
        self.assertEqual(lower.call_count, 2)
        orders = [(o.direction, o.items, o.layers) for o in result.completed]
        self.assertEqual(len(orders), 20)
        for order in among:
            self.assertIn(order, orders)
        digest, listed = completed_digest(result.completed)
        self.assertEqual(digest, "b1ffdbb84ab237a5", listed)

    def test_the_tails_columns_land_between_its_drains(self) -> None:
        # Each of the tail's six drains is on a stub down to a via of its own
        # on the tail's track, and A and Z join the track between the first
        # and second drains and the fifth and sixth: what a collector would
        # draw with its columns landing between its contacts (gap 7).
        pdk = pdks.load(PDK)
        layout = Layout(preamp(params(), pdk), pdk)
        result = draw_preamp(params(), layout)
        at = {name: (x, y) for name, x, y in result.lowered.points}
        drains = sorted(
            at[f"tail.tail.sd.access{n}.via"]
            for n in ("", ".2", ".3", ".4", ".5", ".6")
        )
        track = {y for _, y in drains}
        self.assertEqual(len(track), 1, drains)
        a, z = at["via.A.tail+3"], at["via.Z.tail+3"]
        self.assertEqual({a[1], z[1]}, track)
        self.assertLess(drains[0][0], a[0])
        self.assertLess(a[0], drains[1][0])
        self.assertLess(drains[4][0], z[0])
        self.assertLess(z[0], drains[5][0])
        self.assertEqual(a[0], -z[0])

    def test_reversed_names_draw_the_same(self) -> None:
        # The lowering draws the picture's graph the same whatever its
        # objects are called (ic/ledare/layout/routing/renaming.py).
        pdk = pdks.load(PDK)
        p = params()

        def placed() -> tuple[Layout, NativeRows]:
            layout = Layout(preamp(p, pdk), pdk)
            return layout, place_preamp(layout)

        layout, native = placed()
        expansion = expand(routing(), native, name="preamp", symmetry=SYMMETRY)
        first, renamed = fingerprints(placed, drawn(layout, expansion, native))
        self.assertEqual(renamed, first)

    def test_relabelled_columns_and_lines_draw_the_same(self) -> None:
        # The pictures' columns and lines relabelled so that their names
        # sort the other way round, in ROUTING and COLUMNS alike, the
        # declarations' with them, draw the same layout
        # (ic/ledare/layout/routing/renaming.py).
        pdk = pdks.load(PDK)
        p = params()

        def draws(texts: Sequence[str], symmetry: Sequence[Symmetry]) -> str:
            layout = Layout(preamp(p, pdk), pdk)
            native = place_preamp(layout)
            below, top = texts
            expansion = expand(
                overlay(parse(below), parse(top)),
                native,
                name="preamp",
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
        pdk = pdks.load(PDK)
        native = place_preamp(Layout(preamp(params(), pdk), pdk))

        def expanded(picture: Picture, symmetry: Sequence[Symmetry]) -> Expansion:
            return expand(picture, native, name="preamp", symmetry=symmetry)

        assert_edits_keep_routing(
            self,
            preamp_layout,
            [(Composition(("ROUTING",), "COLUMNS"), routing())],
            expanded,
            symmetry=SYMMETRY,
            expected=EDITS,
        )


if __name__ == "__main__":
    unittest.main()
