"""Ledare's pictures, routing and lowering on the double tail's pictures,
its layout (ic/blocks/double_tail/double_tail_layout.py): their symmetry
check's report, symmetric but for their crossing, which is its own image
turned half a turn, what explain shows of the crossing under the latch, the
orders that draw() completes on both PDKs, that they keep their routing
through every edit that the edit tools accept, and that names move nothing.

The block's own layout tests are in
ic/blocks/double_tail/double_tail_layout_test.py.
"""

import unittest
from collections.abc import Mapping, Sequence

from ic.blocks.double_tail import double_tail_layout, double_tail_parameters
from ic.blocks.double_tail.double_tail import double_tail
from ic.blocks.double_tail.double_tail_layout import (
    FEEDBACK,
    INPUT,
    LATCH,
    SYMMETRY,
    draw_double_tail,
    place_double_tail,
    routing,
)
from ic.blocks.double_tail.double_tail_pb2 import DoubleTailParameters
from ic.ledare.layout.layout import Layout, NativeRows, parameters_single_cuts
from ic.ledare.layout.routing.pictures import (
    Expansion,
    Picture,
    Symmetry,
    draw,
    expand,
    overlay,
    parse,
    stack,
)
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


def params(name: str) -> DoubleTailParameters:
    return double_tail_parameters.parameters(name)


# How many edits the tools accept on each picture, and what they do. A line
# inserted at 3 or 7 of the latch adds an order between two columns that
# then face each other, which the orders before imply only where a column
# stands at its ends.
# A move in one stage moves or passes a column that another picture names
# or draws in on its lines, but for 15 of the input stage's, which move a
# column off its image. The crossing's turns T (40) and U (74), moved alone,
# keep the routing but leave their images; its other moves pass the latch's
# columns on its lines. Made in all three pictures alike, every move or swap
# that each accepts moves a column off its image under mirror_x, and two
# swaps put the crossing's bends on the latch's metal, which overlay()
# refuses.
# Inserted or deleted in one picture, most lines and columns move it against
# another. Made alike in each picture where they fall, the symmetry check
# finds otherwise after 64 of them: columns inserted or deleted between two
# named columns on one side of the axis, which move the named pairs outside
# them and not those inside, so that their centres disagree.
# The swap of 13 with 16 in all three pictures alike puts one of the two
# columns behind the other, and loses its order with latch_p's row, which
# the orders after imply only where a column stands at its ends, as the row
# is ordered against the nearer column on every layer; and so does its
# image, the swap of 98 with 101.
EDITS = """
LATCH + INPUT under FEEDBACK
  LATCH: 13 same, 77 misaligned
    moves and swaps: 18 misaligned
    tolerated: insert_lines 3: wire.V.vdd_top-vdd_bottom left of wire.K.vdd_top+1-latch_p+4
    tolerated: insert_lines 7: wire.O.latch_p+1-high left of wire.K.vdd_top+1-latch_p+5
  INPUT: 10 same, 102 misaligned
    moves and swaps: 15 symmetry, 23 misaligned
    symmetry: move_column 48>(23 24 45-47 50 51) 66>(64 65 68-70 91 92), swap_columns 37>48
  FEEDBACK: 1 same, 178 misaligned
    moves and swaps: 42 symmetry, 108 misaligned
    symmetry: move_column 40>(18 20-39) 74>(76-95 97)
  all alike: 4 same, 64 symmetry
    moves and swaps: 23 symmetry, 2 misaligned
    symmetry: insert_columns 14-46 80-87 91-101, delete_columns 14 15 18 20 21 34 80 93 94 96 99 100, move_column 13>(15) 16>(15 18) 19>(18 21) 95>(94 97) 98>(97 100) 101>(100 103), swap_columns 13>16 27>32 32>37 37>40 37>45 37>48 48>49 65>66 74>77 77>82 82>87 98>101
    tolerated: swap_columns 13>16: lost wire.O.latch_p+1-high left of row.latch_p
    tolerated: swap_columns 98>101: lost row.latch_p left of wire.Q.latch_p+1-high
"""


class DoubleTailPictureTest(unittest.TestCase):
    maxDiff = None

    def expanded(self, pdk_name: str) -> Expansion:
        pdk = pdks.load(pdk_name)
        layout = Layout(double_tail(params(pdk_name), pdk), pdk)
        return expand(
            routing(), place_double_tail(layout), name="double_tail", symmetry=SYMMETRY
        )

    def test_only_the_crossing_is_asymmetric(self) -> None:
        # The stages mirror, and so do the crossing's turns T and U, both
        # tees, and its ends at nothing, which its half turn holds. Its vias
        # on N and P are the rest, each pair reported at its left element:
        # under the mirror image, they stack m4 on N's via on high but on
        # P's on low; under the half turn, the gates' accesses that they
        # join on m2 are on the same side of both, which the turn would put
        # on opposite sides.
        self.assertEqual(
            [problem.split()[0] for problem in self.expanded("gf180mcuD").asymmetric],
            ["via.N.high", "via.N.high", "via.N.low", "via.N.low"],
        )

    def test_explain_draws_the_crossing_under_the_latch(self) -> None:
        # The crossing's lines under high, the line between and low, and its
        # turns' names under the header; then where its m4 passes over the
        # latch's gate accesses and their labels, which still access.
        text = self.expanded("gf180mcuD").explain()
        rows = [
            " 8  high        ║  ║                             •━━•               •━━•"
            "                             ║  ║",
            "m4  high           •┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┳┅◦   •┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅"
            "┳┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅•",
            " 9              ║  ║                             ║                     ║"
            "                             ║  ║",
            "m4                 ║                       ┇                                 ┇"
            "                       ║",
            "10  low         ║  ║                  outn.g↑ •━━•                     •━━•"
            " outp.g↑                  ║  ║",
            "m4  low            •┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┻┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅•"
            "   ◦┅┻┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅•",
            "11              ║  ║@ •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━• fn.g↑   fp.g↑ "
            "•━━━━━━━━━━━━━━━━━━━━━━━━━━━━━• @║  ║",
        ]
        self.assertIn("\n".join(rows), text)
        self.assertIn(
            "\nm4                                         T"
            "                                 U\n 1  vdd_top",
            text,
        )
        self.assertIn(
            "\nWhere an overlay covers the picture below:\n"
            "  L8C47–49  an m4 run passes over an m2 run and a via, without "
            "connecting\n"
            "  L8C65–68  an m4 run passes over a via, an m2 run and a via, without "
            "connecting\n"
            "  L10C35–41  an m4 run, an m4 bend and an m4 run pass over outn.g↑, "
            "without connecting\n"
            "  L10C43–46  an m4 run passes over a via, an m2 run and a via, without "
            "connecting\n"
            "  L10C73–79  an m4 run, an m4 bend and an m4 run pass over outp.g↑, "
            "without connecting\n"
            "Elements, by line and column:\n",
            text,
        )
        for access in ("L10C35  outn.g↑: access", "L10C73  outp.g↑: access"):
            self.assertIn(access, text)

    def test_draws_on_both_pdks(self) -> None:
        # The orders that draw() completes from the lowering's proof, by PDK,
        # all in one pass, with their mirror images: the clkb gate accesses,
        # and the risers K and L that land on them, against the lifts to high
        # on N and P, the tracks they leave and the columns N and P, which
        # stand nearer the latch_n gates that they rise from than a wire of
        # their own minimum area since the pads of the vias that a run joins
        # may overlap; and the m4 vias on O and Q, at high and low, beside the
        # turns T (F+21) and U (L+3). On sky130A, the latch's output
        # collectors below its fn and fp gates' accesses, on m1, which their
        # orders against the latch_n row don't prove apart, as they keep the
        # row's own layers apart. The rows, whose gaps are auto, as near as
        # the rules let them, leave no room for N's top below the clkb access
        # and K, so draw turns those orders by line, which contradict the
        # rows' gaps, to the order left to right that the picture draws them
        # in too, which holds; it needs the rows further apart for other
        # constraints (place_double_tail). On gf180mcuD, since the first
        # via1s on the latch_n gates' heads, and at their escapes' ends,
        # enclose their cuts by 0.12 um (!317), their pads stand where the
        # clkb access's orders against N's and P's lows were, and draw keeps
        # the low tracks below the outputs' gate accesses and the fn and fp
        # gate accesses below N's and P's lows instead, on m2, by line; and
        # with fn's and fp's vias two cuts, which its parameters no longer
        # state keep one, N's and P's highs, their tracks and the columns N
        # and P below the clkb accesses and the risers K and L that land on
        # them, by line, rather than beside them.
        beside, above = "left_to_right", "bottom_to_top"
        access = "latch_p.clkb.gate.access.via"
        access2 = "latch_p.clkb.gate.access.2.via"
        k, l = "wire.K.vdd_top+1-latch_p+4", "wire.L.vdd_top+1-latch_p+4"
        n, p = "wire.N.high-low", "wire.P.high-low"
        t, u = "wire.F+21.high-low", "wire.L+3.high-low"
        completed: dict[str, list[tuple[str, tuple[str, ...]]]] = {
            "gf180mcuD": [
                (above, ("via.N.high", access)),
                (above, ("wire.high.N-N+3", access)),
                (above, (n, access)),
                (above, ("via.P.high", access2)),
                (above, ("wire.high.N+19-P", access2)),
                (above, (p, access2)),
                (above, ("wire.low+1.F-N+3", "latch_n.outn.gate.access.via")),
                (above, ("wire.low+1.N+19-G", "latch_n.outp.gate.access.via")),
                (above, ("latch_n.fn.gate.access.via", "via.N.low")),
                (above, ("latch_n.fn.gate.access.via", "wire.low.K-N")),
                (above, ("latch_n.fp.gate.access.via", "via.P.low")),
                (above, ("latch_n.fp.gate.access.via", "wire.low.P-L")),
                (beside, ("via.O.high", t)),
                (above, ("via.N.high", k)),
                (above, ("via.P.high", l)),
                (beside, (u, "via.Q.high")),
                (beside, ("via.O.low", t)),
                (beside, (u, "via.Q.low")),
                (above, (n, k)),
                (above, (p, l)),
            ],
            "sky130A": [
                (
                    "bottom_to_top",
                    ("latch_n.outp.sd.collect.via1", "latch_n.fn.gate.access.via"),
                ),
                (
                    "bottom_to_top",
                    ("latch_n.outn.sd.collect.via0", "latch_n.fp.gate.access.via"),
                ),
                (beside, (access, "via.N.high")),
                (beside, (access, "wire.high.N-N+3")),
                (beside, (access, "via.N.low")),
                (beside, (access, n)),
                (beside, ("via.P.high", access2)),
                (beside, ("wire.high.N+19-P", access2)),
                (beside, ("via.P.low", access2)),
                (beside, (p, access2)),
                (beside, ("via.O.high", t)),
                (beside, (k, "via.N.high")),
                (beside, ("via.P.high", l)),
                (beside, (u, "via.Q.high")),
                (beside, ("via.O.low", t)),
                (beside, (k, "via.N.low")),
                (beside, ("via.P.low", l)),
                (beside, (u, "via.Q.low")),
                (beside, (k, n)),
                (beside, (p, l)),
            ],
        }
        for pdk_name, orders in completed.items():
            with self.subTest(pdk=pdk_name):
                pdk = pdks.load(pdk_name)
                layout = Layout(double_tail(params(pdk_name), pdk), pdk)
                # As the block's layout draws it, with the nets that keep
                # single cuts stated.
                layout.state(*parameters_single_cuts(params(pdk_name)))
                result = draw_double_tail(params(pdk_name), layout)
                self.assertEqual(
                    [(o.direction, o.items) for o in result.completed], orders
                )

    def test_accepted_edits_keep_the_routing(self) -> None:
        # An edit to one of the stacked stages or to the crossing alone may
        # move it against the others, which stack(), overlay() or expand()
        # then refuses.
        for pdk_name in double_tail_parameters.PROCESSES:
            with self.subTest(pdk=pdk_name):
                self.edits_keep_the_routing(pdk_name)

    def edits_keep_the_routing(self, pdk_name: str) -> None:
        pdk = pdks.load(pdk_name)
        layout = Layout(double_tail(params(pdk.name), pdk), pdk)
        native = place_double_tail(layout)

        def expanded(picture: Picture, symmetry: Sequence[Symmetry]) -> Expansion:
            return expand(picture, native, name="double_tail", symmetry=symmetry)

        assert_edits_keep_routing(
            self,
            double_tail_layout,
            [(Composition(("LATCH", "INPUT"), "FEEDBACK"), routing())],
            expanded,
            symmetry=SYMMETRY,
            expected=EDITS,
        )

    def test_reversed_names_draw_the_same(self) -> None:
        # The lowering draws the pictures' graph the same whatever its
        # objects are called (ic/ledare/layout/routing/renaming.py).
        for pdk_name in double_tail_parameters.PROCESSES:
            pdk = pdks.load(pdk_name)
            p = params(pdk_name)

            def placed() -> tuple[Layout, NativeRows]:
                layout = Layout(double_tail(p, pdk), pdk)
                return layout, place_double_tail(layout)

            with self.subTest(pdk=pdk_name):
                layout, native = placed()
                expansion = expand(
                    routing(), native, name="double_tail", symmetry=SYMMETRY
                )
                first, renamed = fingerprints(placed, drawn(layout, expansion, native))
                self.assertEqual(renamed, first)

    def test_relabelled_columns_and_lines_draw_the_same(self) -> None:
        # The pictures' columns and lines relabelled so that their names
        # sort the other way round, in the stacked stages and the crossing
        # over them alike, draw the same layout
        # (ic/ledare/layout/routing/renaming.py).
        for pdk_name in double_tail_parameters.PROCESSES:
            pdk = pdks.load(pdk_name)
            p = params(pdk_name)

            def draws(
                texts: Sequence[str],
                symmetry: Sequence[Symmetry],
                names: Mapping[str, str],
            ) -> str:
                layout = Layout(double_tail(p, pdk), pdk)
                native = place_double_tail(layout)
                latch, stage, crossing = texts
                picture = overlay(
                    parse(stack(latch, stage)),
                    parse(crossing, horizontal="m4", vertical="m3"),
                )
                expansion = expand(
                    picture, native, name="double_tail", symmetry=symmetry
                )
                draw(layout, expansion, native)
                return layout.cell.fingerprint()

            with self.subTest(pdk=pdk_name):
                texts = [LATCH, INPUT, FEEDBACK]
                first, relabelled = relabelled_fingerprints(
                    draws, texts, SYMMETRY, relabelling(*texts)
                )
                self.assertEqual(relabelled, first)


if __name__ == "__main__":
    unittest.main()
