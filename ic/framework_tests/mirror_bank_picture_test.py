"""Ledare's pictures, routing and lowering on the mirror bank
(ic/blocks/mirror_bank): its native rows, dummies included, and their
routing, the orders that `draw` completes, its shield, which expand and
finish check, its symmetry report, and its routing kept through every edit
that the edit tools accept, on both PDKs, but for the edits that change
what its symmetry check finds, which it pins; the edit tool swaps its
output columns, and names don't move what it draws.

The block's own layout tests are in
ic/blocks/mirror_bank/mirror_bank_layout_test.py.
"""

import re
import unittest
from collections.abc import Mapping, Sequence

from ic.blocks.mirror_bank import mirror_bank_layout as bank_layout
from ic.blocks.mirror_bank import mirror_bank_parameters
from ic.blocks.mirror_bank.mirror_bank import mirror_bank
from ic.blocks.mirror_bank.mirror_bank_layout import (
    ROUTING,
    SYMMETRY,
    TECHNIQUES,
    draw_bank,
    mirror_bank_layout,
    place_bank,
)
from ic.blocks.mirror_bank.mirror_bank_pb2 import MirrorBankParameters
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import Layout, LayoutError, NativeRows
from ic.ledare.layout.routing.lowering.metric import ConstraintError
from ic.ledare.layout.routing.pictures import (
    Expansion,
    Picture,
    PictureError,
    Symmetry,
    draw,
    expand,
    mirror_y,
    parse,
)
from ic.ledare.layout.routing.pictures.editing import swap_columns
from ic.ledare.layout.routing.pictures.testing import (
    Composition,
    assert_edits_keep_routing,
)
from ic.ledare.layout.routing.renaming import (
    drawn,
    fingerprints,
    relabelled_fingerprints,
    relabelling,
)
from ic.ledare.pdk import pdk as pdks


def params(name: str) -> MirrorBankParameters:
    return mirror_bank_parameters.parameters(name)


def placed(name: str) -> NativeRows:
    pdk = pdks.load(name)
    p = params(name)
    return place_bank(p, Layout(mirror_bank(p, pdk), pdk))


# How many edits the tools accept on the picture, and what they do. The
# symmetry check finds otherwise after these:
# - a line inserted anywhere but beside the crossing's middle line, 19
#   (lines 2 to 18 and 21 to 37): the array's mirror_y's axis moves half a
#   line, and points lose their images, in the crossing between r3 and r2
#   the vias under the half turns too;
# - a column inserted between W and X, or Y and Z: it moves one column of a
#   named pair and not the other, so the half turns can't place their centre;
# - a column inserted or deleted between X and Y, right of the ibias
#   accesses at column 41: the half turns' axis moves half a column off
#   them, and the second loses their pair, which mirror_y still matches, so
#   the report stays the same.
# A line inserted above r4 or beside tap2 or tap1 adds an order between two
# columns that then face each other, which the orders before imply only
# where a column stands at its ends.
# Moves and swaps of columns: column 41, the ibias accesses' vias, moved
# off the half turns' axis loses their pair, as a column inserted there does;
# the swaps of X (29) with 41 and of Z (57) with 67 move one column of a
# named pair and not the other. The swap of I with T (77>80) trades orders
# between those columns and V, which the orders after imply only where a
# column stands at its ends.
# The swap of S (74) with I (77) changes the routing, as the picture says it
# would: the rows face the other column of the two, on every layer, and the
# one that moved away follows from them only through the two columns' order
# on m3, which keeps their pads on other layers unordered against the rows.
# It loses 6 orders between the rows and that column, and gains 6 with the
# other.
EDITS = """
ROUTING
  ROUTING: 74 same, 69 symmetry
    moves and swaps: 12 same, 22 symmetry, 1 changed
    symmetry: insert_columns 26-41 43-57, delete_columns 48-51, insert_lines 2-18 21-37, move_column 41>(19-24 31-38 43 48-52), swap_columns 29>41 57>67
    changed: swap_columns 74>77 (orders lost 6, gained 6)
    tolerated: insert_lines 7: wire.V.r5-r4 left of wire.C.r5+3-r1+2
    tolerated: insert_lines 10: wire.S.tap3-tap2 left of wire.I.r4+2-tap2+1
    tolerated: insert_lines 11: wire.I.r4+2-tap2+2 left of wire.T.tap2-tap1
    tolerated: insert_lines 28: wire.S.tap2-tap1 left of wire.I.r2+5-tap1+1
    tolerated: insert_lines 29: wire.I.r2+5-tap1+2 left of wire.T.tap1-tap0
    tolerated: swap_columns 77>80: lost wire.T.tap2-tap1 left of wire.V.r2+4-tap1, wire.I.r2+5-tap1+1 left of via.V.tap1, wire.I.r4+2-tap2+1 left of via.V.tap2
"""


# The gaps at which the bank draws without the block's least spaces and
# spacings, which draw_bank states and the tests' expansions don't, by PDK,
# where they are wider than those that draw_bank derives: those that the
# array's mirror_y derives without them, at which the middle rows'
# declaration alone draws too (test_states_the_orders_between_its_
# collectors).
MIDDLE_ROOM = {"gf180mcuD": (405, 760, 405, 255, 1090, 255, 405, 760, 405)}


class BankPictureTest(unittest.TestCase):
    def test_drawn_on_native_rows(self) -> None:
        # Native rows with a dummy at each end, tied where the rows end on
        # vss, and authored routing: the native placement draws none of the
        # routing's layers.
        for name in mirror_bank_parameters.PROCESSES:
            with self.subTest(pdk=name):
                drawn = mirror_bank_layout.draw(params(name), pdks.load(name))
                native = drawn.native_rows
                assert native is not None
                self.assertEqual(sum(d.mosfet.fingers for d in drawn.cell.dummies), 12)
                self.assertFalse(
                    any(s.layer in ("m2", "m3", "via1", "via2") for s in native.shapes)
                )

    def test_states_the_orders_between_its_collectors(self) -> None:
        # In r1 and r5 the output's collector, on the row's edge, stands
        # below the ground's, over the row, on the line above it, which the
        # row, on its own layers, doesn't keep a spacing apart: the
        # expansion orders the two through their columns' vias, as it orders
        # an item below every item that faces it on the nearest line above
        # it. So the lowering's solve takes none of those, with the array's
        # mirror_y or without it, the middle rows' alone. The orders that it
        # takes, each pair of drawn objects that the differences prove apart
        # on no side, a row's own objects among them, with any relation that
        # keeps them apart, by the IR's rule (decisions/authored_routing.md,
        # "A picture's layout completes its orders in the lowering's solve,
        # ..."): 92 with the array's mirror_y on gf180mcuD and 44 on sky130A,
        # 62 and 34 of them of pairs that the picture's rule, the relations
        # that the picture draws, related not, most against the rows' own
        # objects, and 83 and 44 with the middle rows' declaration alone. Of
        # those that the picture's rule took: on both PDKs, Y's via and
        # column left of Z's where
        # their vias face, on m3, and where the rows stand at the gaps that
        # draw_bank derives, the ibias gates' accesses against vss's
        # landings on the tap rows beside them, on m1, its 10 on sky130A
        # with either declaration; on gf180mcuD also, as the first via1s
        # on the matched rows' metal enclose their cuts by 0.12 um since
        # !317, and their 0.5 um pads face what the picture draws beside
        # them, r0's and r4's outer collectors' vias below r1's and r5's, on
        # m1 and m2, and the middle pair's outputs' accesses against the
        # tracks and vias of W, X, Y and Z beside them, on m2: 30 with the
        # array's mirror_y, and 27 with the middle rows' alone at
        # MIDDLE_ROOM's wider gaps, under that rule. Drawn at the gaps that the array's
        # mirror_y derives, stated, as at its auto gaps the middle rows'
        # alone is refused (test_a_declaration_over_part_of_the_array).
        middle = (mirror_y(r2="r3", within=("r3", "r2")), *SYMMETRY[1:])
        completing = {"gf180mcuD": (92, 83), "sky130A": (44, 44)}
        for name in mirror_bank_parameters.PROCESSES:
            with self.subTest(pdk=name):
                pdk = pdks.load(name)
                p = params(name)
                full = Layout(mirror_bank(p, pdk), pdk)
                self.assertEqual(len(draw_bank(p, full).completed), completing[name][0])
                derived = full.native_rows
                assert derived is not None
                gaps = [
                    upper.envelope.y0 - lower.envelope.y1
                    for upper, lower in zip(derived.rows, derived.rows[1:])
                ]
                # The middle rows' declaration alone holds fewer images
                # alike than the array's mirror_y. Drawn without the block's
                # least spaces and spacings, on gf180mcuD it needs more room
                # than the gaps that draw_bank derives, as the array's
                # mirror_y does: r1 to r0 and r5 to r4 760 nm, not 730, and
                # r3 to r2 1090 nm, not 920 (MIDDLE_ROOM).
                gaps = [max(g, r) for g, r in zip(gaps, MIDDLE_ROOM.get(name, gaps))]
                layout = Layout(mirror_bank(p, pdk), pdk)
                native = layout.place_rows(
                    *(r.declaration for r in derived.rows),
                    gaps=gaps,
                )
                expansion = expand(
                    parse(ROUTING),
                    native,
                    name="bank",
                    symmetry=middle,
                    techniques=TECHNIQUES,
                )
                orders = [(o.direction, o.items) for o in expansion.graph.orders]
                for output, ground in (
                    ("via.C.r1+2", "via.V.r1+1"),
                    ("via.D.r5+1", "via.V.r5"),
                ):
                    self.assertIn(("bottom_to_top", (output, ground)), orders)
                self.assertEqual(
                    len(draw(layout, expansion, native).completed),
                    completing[name][1],
                )

    def test_a_declaration_over_part_of_the_array(self) -> None:
        # The array's members stand in all six rows, in unequal shares, and
        # its gaps are auto: the middle rows' mirror_y alone would let the
        # gaps that the lowering derives put the middle pair off the
        # array's middle, as it did 35 nm at 3.6 um units on gf180mcuD
        # (test_derived_gaps_keep_the_array_symmetric), so draw refuses it.
        middle = (mirror_y(r2="r3", within=("r3", "r2")), *SYMMETRY[1:])
        for name in mirror_bank_parameters.PROCESSES:
            with self.subTest(pdk=name):
                pdk = pdks.load(name)
                p = params(name)
                layout = Layout(mirror_bank(p, pdk), pdk)
                native = place_bank(p, layout)
                expansion = expand(
                    parse(ROUTING),
                    native,
                    name="bank",
                    symmetry=middle,
                    techniques=TECHNIQUES,
                )
                with self.assertRaisesRegex(
                    PictureError,
                    re.escape(
                        "stand in rows r5 to r0 in unequal shares, and the lowering "
                        "derives the gaps r5 to r4, r4 to tap2, tap2 to r3, r2 to "
                        "tap1, tap1 to r1, r1 to r0, which could move"
                    )
                    + r".*declare mirror_y \(or half_turn\) within=\('r5', 'r0'\)",
                ):
                    draw(layout, expansion, native)

    def test_states_its_shield_which_a_swap_of_its_columns_breaks(self) -> None:
        # expand checks the shield against the picture: S and T flank I.
        # The edit tool's swap of S and I keeps the routing, but puts ibias's
        # column outermost, with no vss column on its left.
        native = placed("gf180mcuD")

        def expanded(text: str) -> Expansion:
            return expand(
                parse(text),
                native,
                name="bank",
                symmetry=SYMMETRY,
                techniques=TECHNIQUES,
            )

        self.assertEqual(
            [str(verdict) for verdict in expanded(ROUTING).techniques],
            [
                'shield("ibias", by="vss"): holds: ibias\'s column at L2–36C77 '
                "flanked along each line by vss's metal of its layer, nearest on "
                "both sides, landing on vss's rails or being its port, with no other "
                "net's column over it or between them on a neighbouring layer"
            ],
        )
        with self.assertRaisesRegex(
            PictureError,
            "^"
            + re.escape(
                'shield("ibias", by="vss"): ibias\'s column at L2C74 has no vss '
                "column on its left (ibias's column at L2–36C74 flanked along "
            ),
        ):
            expanded(swap_columns(ROUTING, "S", "I"))

    def test_finish_checks_the_shield_in_the_drawn_cell(self) -> None:
        # Metal of outc between I and T, drawn after the picture.
        pdk = pdks.load("gf180mcuD")
        p = params(pdk.name)
        drawn = Layout(mirror_bank(p, pdk), pdk)
        draw_bank(p, drawn)
        ibias = [
            s.rect for s in drawn.cell.shapes if s.layer == "m3" and s.net == "ibias"
        ]
        column = max(ibias, key=lambda r: r.height)
        shields = [
            s.rect
            for s in drawn.cell.shapes
            if s.layer == "m3" and s.net == "vss" and s.rect.x0 >= column.x1
        ]
        right = min(shields, key=lambda r: r.x0)
        grid = drawn.tech.grid
        between = Rect(column.x1 + grid, column.y0, right.x0 - grid, column.y1)
        drawn.cell.add("m3", between, "outc")
        with self.assertRaisesRegex(
            LayoutError,
            re.escape(
                f'shield("ibias", by="vss"): ibias\'s m3 column at x = '
                f"{column.cx / 1000:g} um has outc's m3 nearest on its right"
            ),
        ):
            drawn.finish()

    def test_derived_gaps_keep_the_array_symmetric(self) -> None:
        # The picture states the array's symmetry top to bottom (SYMMETRY's
        # mirror_y), so that the gaps that the lowering derives read the same
        # from the top as from the bottom, the rows' centroids at the
        # array's middle, at the qualification's unit widths too: without
        # it, 3.6 um units on gf180mcuD derived the middle pair 35 nm
        # nearer one tap row (350 against 280 nm), and the matching test's
        # common centroid failed. On sky130A the middle tap rows hold two
        # rows of contacts each, which the channels beside them widen for.
        derived = {
            # The middle channel 1120 nm and the end gaps 405 nm, since the
            # lowering's one solve chose the vias' cuts with the gaps (step 3
            # of proposals/lowering.md): 3720 and 415 nm while its passes
            # made room for each second cut in turn, r2's and r3's ibias
            # accesses at the least space from other nets; and 3720 and 925
            # nm with the pads' line ends, which come before the rows' span,
            # and ibias twice the least spacing from the outputs.
            "gf180mcuD": (925, 1250, 925, 480, 3720, 480, 925, 1250, 925),
            "sky130A": (200, 710, 170, 170, 500, 170, 170, 710, 200),
        }
        for name, gaps in derived.items():
            with self.subTest(pdk=name):
                pdk = pdks.load(name)
                p = params(name)
                p.unit.w.nm = 3600
                layout = Layout(mirror_bank(p, pdk), pdk)
                draw_bank(p, layout)
                native = layout.native_rows
                assert native is not None
                found = tuple(
                    upper.envelope.y0 - lower.envelope.y1
                    for upper, lower in zip(native.rows, native.rows[1:])
                )
                self.assertEqual(found, gaps)

    def test_rows_too_near_report_the_room_of_every_channel(self) -> None:
        # The rows as near as the rules let them leave the channels short,
        # each gate's channel between a row and its tap row and each drain's
        # channel between a pair's rows, seven of the nine: the middle
        # pair's gates' channels, between r3 and r2 and their tap rows, are
        # as wide as the picture needs at the rules' least. On gf180mcuD,
        # the matched rows' heads and straps, which enclose their contacts
        # by 0.12 um (step 8c of proposals/done/signoff.md), reach further
        # into them, where all nine were short before; on sky130A the
        # middle tap rows' two rows of contacts do, where all nine were
        # short with one, and since G22 (proposals/done/pdk_rules.md), whose
        # matched straps stand their mcons and m1 inside their ends, the
        # channels beside the middle tap rows are wide enough too, five of
        # the nine short. The room,
        # which reflects the bank's half turns about its pairs' rows, widens
        # every short one, the array's outer channels as its inner ones,
        # mirror images. On gf180mcuD at G13's relaxed spaces, which this
        # picture keeps on m2 too, as it states no least_spaces (draw_bank
        # does), 25 to 220 nm wider than at the PDK's least (370, 620, 370,
        # 230 and 650 nm to the middle). The room is the least for the
        # failed solve's constraints, the orders that it stated on the rows
        # as placed among them, which on gf180mcuD isn't enough: there the
        # bank draws at 760 nm for the drains' channels and 1090 nm for the
        # middle (MIDDLE_ROOM), and at the room the solve, whose orders
        # differ there, fails again, its error saying that no gaps would do.
        rooms = {
            "gf180mcuD": (405, 650, 405, 255, 870, 255, 405, 650, 405),
            "sky130A": (200, 710, 170, 170, 500, 170, 170, 710, 200),
        }
        for pdk_name, room in rooms.items():
            with self.subTest(pdk=pdk_name):
                pdk = pdks.load(pdk_name)
                p = params(pdk_name)
                rows = place_bank(p, Layout(mirror_bank(p, pdk), pdk)).rows
                layout = Layout(mirror_bank(p, pdk), pdk)
                native = layout.place_rows(
                    *(r.declaration for r in rows), gaps=[0] * (len(rows) - 1)
                )
                expansion = expand(
                    parse(ROUTING),
                    native,
                    name="bank",
                    symmetry=SYMMETRY,
                    techniques=TECHNIQUES,
                )
                with self.assertRaises(ConstraintError) as caught:
                    draw(layout, expansion, native)
                found = caught.exception.room
                assert found is not None and found.gaps is not None
                self.assertEqual(tuple(g.least for g in found.gaps), room)
                enough = {"gf180mcuD": {3, 5}, "sky130A": {2, 3, 5, 6}}[pdk_name]
                self.assertEqual(
                    {k for k, g in enumerate(found.gaps) if g.least <= g.placed},
                    enough,
                )
                for k in enough:
                    self.assertEqual(found.gaps[k].least, found.gaps[k].placed)

    def test_only_the_output_crossover_is_asymmetric(self) -> None:
        # Its two feeds (lines 18 and 20, r3+6 and r3+8), their vias and
        # their ports, which no declared symmetry maps.
        expansion = expand(
            parse(ROUTING), placed("gf180mcuD"), name="bank", symmetry=SYMMETRY
        )
        self.assertTrue(expansion.asymmetric)
        for problem in expansion.asymmetric:
            self.assertRegex(
                problem, r"^(via\.[A-Z]\.|port @out[ab] on wire\.)r3\+[68]\b"
            )

    def test_the_edit_tool_swaps_the_output_columns(self) -> None:
        # The agent test's column task, done by the edit tool: outc's and
        # outd's columns swap places, and each row's feeds still reach their
        # own net's column, whose port goes along with it.
        swapped = parse(swap_columns(ROUTING, "C", "D"))
        self.assertLess(swapped.column("D"), swapped.column("C"))
        expansion = expand(swapped, placed("gf180mcuD"), name="bank", symmetry=SYMMETRY)
        exported = {export.segment: export.net for export in expansion.graph.exports}
        segments = {segment.name: segment for segment in expansion.graph.segments}
        # Each column keeps its name, as its header name goes along with it.
        for name, net, column in (
            ("C", "outc", "wire.C.r5+3-r1+2"),
            ("D", "outd", "wire.D.r5+1-r1+4"),
        ):
            self.assertEqual(exported[column], net)
            col = swapped.column(name)
            feeds = [
                r
                for r in swapped.runs
                if r.horizontal and r.end is not None and r.end[1] == col
            ]
            self.assertEqual(len(feeds), 2)
            for feed in feeds:
                assert feed.end is not None
                segment = segments[expansion.wires[feed.index]]
                self.assertIn(f".{net}.sd.collect.", segment.start)
                self.assertEqual(segment.end, expansion.points[feed.end])

    def test_accepted_edits_keep_the_routing(self) -> None:
        for name in mirror_bank_parameters.PROCESSES:
            with self.subTest(pdk=name):
                native = placed(name)

                def expanded(
                    picture: Picture,
                    symmetry: Sequence[Symmetry],
                    native: NativeRows = native,
                ) -> Expansion:
                    return expand(picture, native, name="bank", symmetry=symmetry)

                assert_edits_keep_routing(
                    self,
                    bank_layout,
                    [(Composition(("ROUTING",)), parse(ROUTING))],
                    expanded,
                    symmetry=SYMMETRY,
                    expected=EDITS,
                )

    def test_reversed_names_draw_the_same(self) -> None:
        # The lowering draws the picture's graph the same whatever its
        # objects are called (ic/ledare/layout/routing/renaming.py).
        for name in mirror_bank_parameters.PROCESSES:
            pdk = pdks.load(name)
            p = params(name)

            def rows(p: MirrorBankParameters = p) -> tuple[Layout, NativeRows]:
                layout = Layout(mirror_bank(p, pdk), pdk)
                return layout, place_bank(p, layout)

            layout, native = rows()
            expansion = expand(parse(ROUTING), native, name="bank", symmetry=SYMMETRY)
            graph = drawn(layout, expansion, native)
            with self.subTest(pdk=name):
                first, renamed = fingerprints(rows, graph)
                self.assertEqual(renamed, first)

    def test_relabelled_columns_and_lines_draw_the_same(self) -> None:
        # The picture's columns and lines relabelled so that their names
        # sort the other way round draw the same layout
        # (ic/ledare/layout/routing/renaming.py).
        names = relabelling(ROUTING)
        for name in mirror_bank_parameters.PROCESSES:
            pdk = pdks.load(name)
            p = params(name)

            def draws(
                texts: Sequence[str],
                symmetry: Sequence[Symmetry],
                names: Mapping[str, str],
                p: MirrorBankParameters = p,
            ) -> str:
                layout = Layout(mirror_bank(p, pdk), pdk)
                native = place_bank(p, layout)
                (text,) = texts
                expansion = expand(parse(text), native, name="bank", symmetry=symmetry)
                draw(layout, expansion, native)
                return layout.cell.fingerprint()

            with self.subTest(pdk=name):
                first, relabelled = relabelled_fingerprints(
                    draws, [ROUTING], SYMMETRY, names
                )
                self.assertEqual(relabelled, first)


if __name__ == "__main__":
    unittest.main()
