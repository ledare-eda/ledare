"""Ledare's pictures, routing and lowering on the preamplifier's picture,
its layout (ic/blocks/preamp/preamp_layout.py): its symmetry check's
report, what explain shows of the inputs' columns over the rows, the
orders that draw() completes, where the tail's columns land on the track
that collects its drains (pictures.md, "Landings on a track"), that names
move nothing, and that it keeps its routing through every edit that the
edit tools accept.

The block's own layout tests are in
ic/blocks/preamp/preamp_layout_test.py.
"""

import unittest
from collections.abc import Mapping, Sequence
from unittest import mock

from ic.blocks.preamp import preamp_layout, preamp_parameters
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
from ic.ledare.layout.layout import Gap, Layout, NativeRows, parameters_single_cuts
from ic.ledare.layout.routing import lowering
from ic.ledare.layout.routing.lowering.metric import ConstraintError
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

# The gaps that the block's, auto, come to: the first what the rules ask
# between the supply's tap and the loads, the others the room that the
# rows too near report, where since the lowering chooses the vias' cuts in
# its one solve (step 3 of proposals/lowering.md) vss's landing on its
# tap's rail holds its second cut too, which the passes before it found
# room for only with the last gap 150 nm wider. At G13's relaxed spaces,
# the second to the last 35 to 65 nm wider than at the PDK's least (1175,
# 1340, 1040 and 1175 nm).
BLOCK_GAPS = (100, 1235, 1375, 1105, 1235)


def params() -> PreampParameters:
    return preamp_parameters.parameters(PDK)


# How many edits the tools accept on each picture, and what they do.
# Inserted or deleted in ROUTING alone, most lines and columns move it
# against COLUMNS, which overlay() then refuses, as does every edit of
# COLUMNS alone but one. In ROUTING alone, a line inserted at 4 or 5,
# between the inputs' top two tracks, takes the step's end at nothing
# there off its image under the half turn about them. Made alike in both,
# the symmetry check finds otherwise after those, after columns inserted or
# deleted between two named columns on one side of the axis, which move
# the named pairs outside them and not those inside, so that their centres
# disagree, and after lines inserted between a crossing's tracks. Moved
# alike to just right of A (22 to 24), or swapped alike with B (29), vdd's
# column C (36), the nearest to the quad's lower row on its left, no longer
# is, and the column that then is is ordered against that row instead; and
# alike on the right, its image W (152) moved to just left of Z (166, 167)
# or swapped with Y (159), as the row is ordered against the nearest column
# beyond its bracket on that side too, past what stands within it.
EDITS = """
ROUTING under COLUMNS
  ROUTING: 13 same, 45 symmetry, 121 misaligned
    moves and swaps: 22 symmetry, 8 misaligned, 7 changed
    symmetry: insert_columns 138-169, delete_columns 129 138 160-168, insert_lines 4 5, move_column 29>(22-28 31) 49>(51) 72>(74 75) 94>(96) 116>(114 115) 139>(138) 159>(161-167)
    changed: move_column 36>(22-24) 152>(166 167) (orders lost 1, gained 1), swap_columns 29>36 152>159 (orders lost 1, gained 1)
  COLUMNS: 1 same, 290 misaligned
    moves and swaps: 474 misaligned
  all alike: 30 same, 91 symmetry
    moves and swaps: 30 symmetry, 7 changed
    symmetry: insert_columns 20-45 49-60 70-82 93 94 114-128, delete_columns 20-28 35 50 59 61 81 93 107 127, insert_lines 8 9 11 12 15 16, move_column 29>(22-28 31) 49>(51) 60>(59) 72>(74 75) 82>(80 81) 94>(96) 106>(105 108 109) 116>(114 115) 128>(130) 139>(138) 159>(161-167), swap_columns 104>106
    changed: move_column 36>(22-24) 152>(166 167) (orders lost 1, gained 1), swap_columns 29>36 152>159 (orders lost 1, gained 1)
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
        # The orders that draw()'s solve takes of those that the picture
        # leaves out, by the IR's rule, any relation that keeps two objects
        # apart (decisions/authored_routing.md, "A picture's layout completes
        # its orders in the lowering's solve, ..."), 34 of them: 28 of pairs
        # that the picture's rule, the relations that the picture draws,
        # related not, 22 of those against the rows' own objects; and the 6
        # that it took: on m1, and on m2 too since the load's gates'
        # first via1s' pads enclose their cuts by 0.12 um (!317), each of
        # the upper row's drains on the inputs' columns below the load's
        # gate on the other side of that column, the escapes of two contacts
        # at one x that the rows, on their own layers, keep apart only by a
        # grid; and on m2 the crossings' outer vias left of the steps'
        # columns beside them, diagonal neighbours. The others that draw()
        # completed when the expansion ordered an item only below the first
        # item that it found on the nearest line above it, the lower row's
        # gates below its drains and its tail's feed and vias below F's and
        # R's tracks, the expansion states, as it orders an item below every
        # one that faces it there. All of them, by a digest of the sorted
        # list, which the failure lists to re-pin.
        among = [
            (
                "bottom_to_top",
                ("quad1.outp.sd.access.2.via", "load.outn.gate.access.via"),
                ("m1", "m2"),
            ),
            ("left_to_right", ("via.G.i0", "wire.G+9.i1-i0"), ("m2",)),
        ]
        pdk = pdks.load(PDK)
        layout = Layout(preamp(params(), pdk), pdk)
        # As the block's layout draws it, with the nets that keep single
        # cuts stated, as in the tests below.
        layout.state(*parameters_single_cuts(params()))
        counted = mock.patch(
            "ic.ledare.layout.routing.pictures.expansion.lower",
            wraps=lowering.lower,
        )
        with counted as lower:
            result = draw_preamp(params(), layout)
        # One lowering, whose solve takes these orders with the vias' cuts
        # and the rows' gaps, the least at which its constraints hold
        # (BLOCK_GAPS).
        self.assertEqual(lower.call_count, 1)
        orders = [(o.direction, o.items, o.layers) for o in result.completed]
        self.assertEqual(len(orders), 34)
        for order in among:
            self.assertIn(order, orders)
        digest, listed = completed_digest(result.completed)
        self.assertEqual(digest, "c5c93562e98d2766", listed)

    def test_rows_too_near_report_the_room_that_the_picture_needs(self) -> None:
        # The rows pinned as near as the rules let them, alone or but for
        # the loads and the quad at least 590 nm apart, as the block placed
        # them before the solve chose the step of the latch-up distance: the
        # lowering's constraints need the least gaps that its error gives, as
        # the rows are placed (the supply's tap and the loads 100 nm apart,
        # which the rules ask, for a stated 0), with which the picture
        # draws. There the loads' n-well stands 1 um or more from the upper
        # quad row's n-diffusion, so that the solve holds that row to DF.14's
        # 20 um from the ground's tap rather than LU.4's 15 um, which the
        # matched rows, 0.165 um taller each since step 8c of proposals/done/
        # signoff.md, can't keep (decisions/rows.md, "As a lowering spreads
        # the rows, ..."). Before, those gaps gave a room whose order between
        # the load's outp gate and the upper quad's outn drain needed 50 nm
        # more between the load and the quad by line. At G13's relaxed spaces
        # the least gaps are 35 to 65 nm wider than at the PDK's least (100,
        # 1175, 1340, 1040 and 1175 nm).
        least = (100, 1235, 1375, 1105, 1235)
        pdk = pdks.load(PDK)

        def drawn(gaps: Sequence[Gap]) -> Layout:
            layout = Layout(preamp(params(), pdk), pdk)
            layout.state(*parameters_single_cuts(params()))
            with mock.patch.dict(preamp_layout._GAPS, {PDK: tuple(gaps)}):
                draw_preamp(params(), layout)
            return layout

        for given in ((0, 0, 0, 0, 0), (0, 590, 0, 0, 0)):
            with self.subTest(gaps=given):
                with self.assertRaises(ConstraintError) as caught:
                    drawn(given)
                room = caught.exception.room
                assert room is not None and room.gaps is not None
                self.assertEqual(tuple(g.least for g in room.gaps), least)
                self.assertTrue(
                    str(caught.exception).endswith(
                        "Layout.place_rows's gaps=[100, 1235, 1375, 1105, 1235] nm, "
                        "top to bottom."
                    ),
                    str(caught.exception),
                )
        fitting = drawn(least)
        native = fitting.native_rows
        assert native is not None
        rows = native.rows
        self.assertEqual(
            tuple(
                u.envelope.y0 - lower.envelope.y1 for u, lower in zip(rows, rows[1:])
            ),
            least,
        )
        # There vss's landing on its tap's rail holds its second cut too,
        # which the passes before the one solve (step 3 of
        # proposals/lowering.md) kept out between native pins that the rows
        # fix; the block's gaps derive the same, and at them, stated, it
        # draws what the derived gaps draw.
        self.assertEqual(fitting._cuts_kept, {})
        derived = drawn(preamp_layout._GAPS[PDK])
        native = derived.native_rows
        assert native is not None
        rows = native.rows
        self.assertEqual(
            tuple(
                u.envelope.y0 - lower.envelope.y1 for u, lower in zip(rows, rows[1:])
            ),
            BLOCK_GAPS,
        )
        self.assertEqual(derived._cuts_kept, {})
        self.assertEqual(
            drawn(BLOCK_GAPS).cell.fingerprint(), derived.cell.fingerprint()
        )

    def test_the_tails_columns_land_between_its_drains(self) -> None:
        # One collector takes the tail's six drains, and A and Z land on its
        # track (◆) where their columns stand, between the first and second
        # drains and the fifth and sixth, at the x where the six drains on
        # stubs, each on a via of its own, put them before landings were
        # drawn: -5.825 and 5.825 um, the same layout (-5.735 and 5.735 um
        # before G13's relaxed spaces); since the lowering chooses the vias'
        # cuts in its one solve (step 3 of proposals/lowering.md), between
        # the same drains, at -6.865 and 6.865 um.
        pdk = pdks.load(PDK)
        layout = Layout(preamp(params(), pdk), pdk)
        layout.state(*parameters_single_cuts(params()))
        result = draw_preamp(params(), layout)
        at = {name: (x, y) for name, x, y in result.lowered.points}
        drains = sorted(at[f"tail.tail.sd.collect.via{k}"] for k in range(6))
        track = {y for _, y in drains}
        self.assertEqual(len(track), 1, drains)
        a, z = at["landing.A.tail+1"], at["landing.Z.tail+1"]
        self.assertEqual({a[1], z[1]}, track)
        self.assertLess(drains[0][0], a[0])
        self.assertLess(a[0], drains[1][0])
        self.assertLess(drains[4][0], z[0])
        self.assertLess(z[0], drains[5][0])
        self.assertEqual((a[0], z[0]), (-6865, 6865))

    def test_reversed_names_draw_the_same(self) -> None:
        # The lowering draws the picture's graph the same whatever its
        # objects are called (ic/ledare/layout/routing/renaming.py).
        pdk = pdks.load(PDK)
        p = params()

        # The rows where the block's gaps put them, stated, so that the
        # graph lowers on them as drawn.
        def placed() -> tuple[Layout, NativeRows]:
            layout = Layout(preamp(p, pdk), pdk)
            with mock.patch.dict(preamp_layout._GAPS, {PDK: BLOCK_GAPS}):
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

        def draws(
            texts: Sequence[str],
            symmetry: Sequence[Symmetry],
            names: Mapping[str, str],
        ) -> str:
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
