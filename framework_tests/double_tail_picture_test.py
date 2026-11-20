"""Ledare's pictures, routing and lowering on the double tail's pictures,
its layout (blocks/double_tail/double_tail_layout.py): their symmetry
check's report, symmetric but for their crossing, which is its own image
turned half a turn, what explain shows of the crossing under the latch, the
orders that draw() completes on both PDKs, that they keep their routing
through every edit that the edit tools accept, and that names move nothing.

The block's own layout tests are in
blocks/double_tail/double_tail_layout_test.py.
"""

import itertools
import unittest
from collections.abc import Callable, Mapping, Sequence

from blocks.double_tail import double_tail_layout, double_tail_parameters
from blocks.double_tail.double_tail import double_tail
from blocks.double_tail.double_tail_layout import (
    FEEDBACK,
    FEEDBACK_DUMMY_SWITCHES,
    INPUT,
    INPUT_DUMMY_SWITCHES,
    LATCH,
    LATCH_DUMMY_SWITCHES,
    SYMMETRY,
    SYMMETRY_DUMMY_SWITCHES,
    draw_double_tail,
    place_double_tail,
    routing,
)
from blocks.double_tail.double_tail_pb2 import DoubleTailParameters
from ledare.layout.layout import (
    Layout,
    NativeRows,
    parameters_no_matched_enclosures,
    parameters_single_cuts,
)
from ledare.layout.routing.pictures import (
    Expansion,
    Picture,
    Symmetry,
    draw,
    expand,
    overlay,
    parse,
    stack,
)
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
from ledare.pdk import pdk as pdks


def params(name: str, dummy_switches: bool = False) -> DoubleTailParameters:
    """The block's parameters on PDK `name`, with its dummy switches, which
    the pictures LATCH_DUMMY_SWITCHES, INPUT_DUMMY_SWITCHES and
    FEEDBACK_DUMMY_SWITCHES route, or without them, as LATCH, INPUT and
    FEEDBACK route the rows."""
    p = double_tail_parameters.parameters(name)
    if not dummy_switches:
        p.ClearField("dummy_switches")
    return p


PLAIN = Composition(("LATCH", "INPUT"), "FEEDBACK")
DUMMIES = Composition(
    ("LATCH_DUMMY_SWITCHES", "INPUT_DUMMY_SWITCHES"), "FEEDBACK_DUMMY_SWITCHES"
)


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
# The pictures with the dummy switches take the same kinds of edits, and
# three swaps that change the picture's orders. The input stage's swap of
# 64 with 86, alone or in all three alike, swaps clk's column on the axis,
# with its m4 via and the precharge's clk label, with the inn gate's
# access at 86: clk's column then stands right of MD4's clkb access, and
# the order of fp's precharge collector below that access goes. The swaps
# of 50 with 51 and of 77 with 78, alike, move E and H one column toward
# the outputs' gate accesses on low, and each adds the order of its jog on
# low+1 below M11's clkb access, which the orders before don't imply.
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
LATCH_DUMMY_SWITCHES + INPUT_DUMMY_SWITCHES under FEEDBACK_DUMMY_SWITCHES
  LATCH_DUMMY_SWITCHES: 14 same, 101 misaligned
    moves and swaps: 7 symmetry, 34 misaligned
    symmetry: move_column 40>(42) 41>(40) 50>(49) 87>(89) 88>(87), swap_columns 40>41 87>88
    tolerated: insert_lines 3: wire.V.vdd_top-vdd_bottom left of wire.K.vdd_top+1-gates
    tolerated: insert_lines 7: wire.O.latch_p+1-high left of wire.K.vdd_top+1-gates
    tolerated: insert_lines 8: wire.O.latch_p+1-high left of wire.C.gates-input+5
  INPUT_DUMMY_SWITCHES: 13 same, 108 misaligned
    moves and swaps: 4 symmetry, 38 misaligned, 1 changed
    symmetry: move_column 42>(40 41) 86>(88 89)
    changed: swap_columns 64>86 (orders lost 1, gained 0)
  FEEDBACK_DUMMY_SWITCHES: 1 same, 206 misaligned
    moves and swaps: 52 symmetry, 126 misaligned
    symmetry: move_column 47>(18 20-37 39 41-46) 81>(83-88 90 92-109 111)
  all alike: 4 same, 75 symmetry, 7 misaligned
    moves and swaps: 29 symmetry, 1 misaligned, 3 changed
    symmetry: insert_columns 14-40 42-48 50 51 77-79 89-101 105-115, delete_columns 14 15 18 20 21 37 91 107 108 110 113 114, move_column 13>(15) 16>(15 18) 19>(18 21) 38>(36 37) 41>(23 24 40) 87>(89 105 106) 90>(92 93) 109>(108 111) 112>(111 114) 115>(114 117), swap_columns 13>16 40>41 41>42 41>47 81>87 86>87 87>88 112>115
    changed: swap_columns 50>51 77>78 (orders lost 0, gained 1), swap_columns 64>86 (orders lost 1, gained 0)
    tolerated: swap_columns 13>16: lost wire.O.latch_p+1-high left of row.latch_p
    tolerated: swap_columns 112>115: lost row.latch_p left of wire.Q.latch_p+1-high
"""


class DoubleTailPictureTest(unittest.TestCase):
    maxDiff = None

    def expanded(self, pdk_name: str, dummy_switches: bool = False) -> Expansion:
        pdk = pdks.load(pdk_name)
        layout = Layout(double_tail(params(pdk_name, dummy_switches), pdk), pdk)
        return expand(
            routing(dummy_switches),
            place_double_tail(layout, dummy_switches),
            name="double_tail",
            symmetry=SYMMETRY_DUMMY_SWITCHES if dummy_switches else SYMMETRY,
        )

    def test_only_the_crossing_is_asymmetric(self) -> None:
        # The stages mirror, and so do the crossing's turns T and U, both
        # tees, and its ends at nothing, which its half turn holds. Its vias
        # on N and P are the rest, each pair reported at its left element:
        # under the mirror image, they stack m4 on N's via on high but on
        # P's on low; under the half turn, the gates' accesses that they
        # join on m2 are on the same side of both, which the turn would put
        # on opposite sides.
        for dummy_switches in (False, True):
            with self.subTest(dummy_switches=dummy_switches):
                expansion = self.expanded("gf180mcuD", dummy_switches)
                self.assertEqual(
                    [problem.split()[0] for problem in expansion.asymmetric],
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
        # The orders that draw()'s one lowering takes of those that the
        # picture leaves out, by PDK, each pair of drawn objects that the
        # differences prove apart on no side, a row's own objects among
        # them, with any relation that keeps them apart, by the IR's rule
        # (decisions/authored_routing.md, "A picture's layout completes its
        # orders in the lowering's solve, ..."), and with their mirror
        # images: 110 on gf180mcuD and 64 on sky130A, by a digest of the
        # sorted list, which the failure lists to re-pin, and among them
        # these. On both, the
        # clkb gate accesses, and the risers K and L that land on them,
        # beside the lifts to high on N and P, the tracks they leave and the
        # columns N and P, which stand nearer the latch_n gates that they
        # rise from than a wire of their own minimum area since the pads of
        # the vias that a run joins may overlap: the picture draws them on
        # different lines and in different columns, and the solve takes left
        # to right, as N's top below the clkb access and K would need the
        # rows further apart, whose span its objective counts before the
        # wires' length ("The lowering's objective is lexicographic: ...");
        # the m4 vias
        # on O and Q, at high and low, beside the turns T (F+21) and U
        # (L+3); and the latch's output collectors below its fn and fp
        # gates' accesses, which their orders against the latch_n row don't
        # prove apart, as they keep the row's own layers apart, on m1, and
        # on gf180mcuD on m2 too. On gf180mcuD, where the first via1s on the
        # latch_n gates' heads, and at their escapes' ends, enclose their
        # cuts by 0.12 um (!317), their pads stand where the clkb access's
        # orders against N's and P's lows stand on sky130A, and the solve
        # orders the low tracks below the outputs' gate accesses and the fn
        # and fp gate accesses below N's and P's lows instead, on m2, by
        # line; and, at G13's relaxed spaces, the latch_p tail2 collector's
        # vias below the outputs' collectors' first vias, on m2. On sky130A,
        # N's and P's lows stand below K and L, by line, as the orders keep
        # the risers' own metal apart from them, not the clkb accesses' vias
        # that the risers land on. The
        # parameters state that fn's and fp's connections keep one cut, for
        # the dummy switches' outer contacts (parameters/gf180mcuD.txtpb),
        # and these pictures draw them so too. The others are mostly vdd's
        # bottom rail's landings and runs below the precharge row's accesses
        # and the vias and runs on the line between them, and on gf180mcuD
        # the latch_p row's gates' accesses and N's and P's highs below its
        # tail2 collector.
        beside, above = "left_to_right", "bottom_to_top"
        access = "latch_p.clkb.gate.access.via"
        access2 = "latch_p.clkb.gate.access.2.via"
        k, l = "wire.K.vdd_top+1-latch_p+4", "wire.L.vdd_top+1-latch_p+4"
        n, p = "wire.N.high-low", "wire.P.high-low"
        t, u = "wire.F+21.high-low", "wire.L+3.high-low"
        completed: dict[str, list[tuple[str, tuple[str, ...]]]] = {
            # Since the rooms read the metal at G13's far stations, the
            # rows stand far enough apart that the latch_p tail2
            # collector's vias need no order below the outputs' collectors',
            # nor fn's and fp's accesses beside N's and P's lows.
            "gf180mcuD": [
                (beside, (access, "via.N.high")),
                (beside, (access, "wire.high.N-N+3")),
                (beside, (access, n)),
                (beside, ("via.P.high", access2)),
                (beside, ("wire.high.N+19-P", access2)),
                (beside, (p, access2)),
                (beside, ("via.O.high", t)),
                (beside, (k, "via.N.high")),
                (beside, ("via.P.high", l)),
                (beside, (u, "via.Q.high")),
                (beside, ("via.O.low", t)),
                (beside, (u, "via.Q.low")),
                (beside, (k, n)),
                (beside, (p, l)),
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
                (above, ("via.N.low", k)),
                (above, ("via.P.low", l)),
                (beside, (u, "via.Q.low")),
                (beside, (k, n)),
                (beside, (p, l)),
            ],
        }
        taken = {
            # With the rooms of the end pads' own candidates
            # (decisions/authored_routing.md, "The lowering keeps the room
            # of the end pad ..."), 140; 121 since the rooms read the metal
            # at G13's far stations.
            "gf180mcuD": (121, "23284c7113230fa6"),
            "sky130A": (64, "6b55ddea527fe962"),
        }
        for pdk_name, among in completed.items():
            count, digest = taken[pdk_name]
            with self.subTest(pdk=pdk_name):
                pdk = pdks.load(pdk_name)
                layout = Layout(double_tail(params(pdk_name), pdk), pdk)
                # As the block's layout draws it, with the nets that keep
                # single cuts and the matched devices that keep their cuts'
                # least enclosures stated.
                layout.state(
                    *parameters_single_cuts(params(pdk_name)),
                    *parameters_no_matched_enclosures(params(pdk_name)),
                )
                result = draw_double_tail(params(pdk_name), layout)
                orders = [(o.direction, o.items) for o in result.completed]
                self.assertEqual(len(orders), count)
                for order in among:
                    self.assertIn(order, orders)
                got, listed = completed_digest(result.completed)
                self.assertEqual(got, digest, listed)

    def test_draws_with_the_dummy_switches_on_both_pdks(self) -> None:
        # The orders that draw()'s one lowering takes of those that the
        # pictures with the dummy switches leave out, by PDK, by the IR's
        # rule, with their mirror images: 196 on gf180mcuD and 124 on
        # sky130A, by a digest of the sorted list, which the failure lists to
        # re-pin, and among them these. M11's clkb accesses above what passes
        # below them on the latch's lines, the outputs' gate accesses and the
        # jogs on low+1 to E and H; MD11's clk accesses above the clk feeds on
        # low+2, the run on the latch_n line from O and the outputs' lower
        # collector, as the picture draws them, where nothing that the solve
        # counts decides, its tie taking by line first the earlier in the
        # graph's order, the access, above; the inputs' gate accesses above
        # the precharge's fp collector and fn feed on precharge+1, and the
        # inputs' runs from their ports on input+3 above both and above the
        # vias on F and G; and the m4 vias on O and Q beside
        # the crossing's turns T (K+7) and U (H+4). On gf180mcuD, the clkb
        # accesses also beside N's and P's highs and above their lows, and,
        # at G13's
        # relaxed spaces, the latch_p tail2 collector's vias below the
        # outputs' collectors' first vias, on m2. The others are mostly vdd's
        # bottom rail's landings and runs below the precharge row's
        # collectors and the inputs' gate accesses and runs above them, and
        # the input row's tail1 collector below the clk accesses, on m1 and
        # m2.
        beside, above = "left_to_right", "bottom_to_top"
        access = "latch_p.clkb.gate.access.via"
        access2 = "latch_p.clkb.gate.access.2.via"
        clk, clk2 = "latch_p.clk.gate.access.via", "latch_p.clk.gate.access.2.via"
        t, u = "wire.K+7.high-low", "wire.H+4.high-low"
        latch: list[tuple[str, tuple[str, ...]]] = [
            (above, ("wire.low+2.F-N+3", clk)),
            (above, ("wire.latch_n.O-K+1", clk)),
            (above, ("latch_n.outn.gate.access.via", access)),
            (above, ("via.K.low+1", access)),
            (beside, (access, "via.N.high")),
            (above, ("via.N.low", access)),
            (beside, (access, "wire.high.N-N+3")),
            (above, ("wire.low.K+10-N", access)),
            (above, ("wire.low+1.K-E", access)),
            (above, ("latch_n.outp.gate.access.via", access2)),
            (above, ("via.L.low+1", access2)),
            (beside, ("via.P.high", access2)),
            (above, ("via.P.low", access2)),
            (beside, ("wire.high.N+19-P", access2)),
            (above, ("wire.low.P-H+1", access2)),
            (above, ("wire.low+1.H-L", access2)),
            (above, ("latch_n.outn.sd.collect.bus0", clk2)),
            (above, ("wire.low+2.N+19-G", clk2)),
        ]
        rest: list[tuple[str, tuple[str, ...]]] = [
            (above, ("wire.precharge+1.F-F+8", "input.inp.gate.access.via")),
            (above, ("precharge.fp.sd.collect.bus0", "input.inn.gate.access.via")),
            (beside, ("via.O.high", t)),
            (beside, (u, "via.Q.high")),
            (beside, ("via.O.low", t)),
            (beside, (u, "via.Q.low")),
            (above, ("via.F.precharge+1", "wire.input+3.F+10-K+2")),
            (above, ("via.G.precharge+1", "wire.input+3.H+9-D+9")),
            (above, ("precharge.fp.sd.collect.bus0", "wire.input+3.H+9-D+9")),
            (above, ("wire.precharge+1.F-F+8", "wire.input+3.F+10-K+2")),
        ]
        gf_only: set[tuple[str, tuple[str, ...]]] = {
            (beside, (access, "via.N.high")),
            (above, ("via.N.low", access)),
            (beside, (access, "wire.high.N-N+3")),
            (beside, ("via.P.high", access2)),
            (above, ("via.P.low", access2)),
            (beside, ("wire.high.N+19-P", access2)),
        }
        # On gf180mcuD the rooms of the end pads' own orders keep these apart
        # otherwise (decisions/authored_routing.md, "The lowering keeps the
        # room of the end pad ...").
        sky_only: set[tuple[str, tuple[str, ...]]] = {
            (above, ("wire.low+2.F-N+3", clk)),
            (above, ("wire.latch_n.O-K+1", clk)),
            (above, ("latch_n.outn.sd.collect.bus0", clk2)),
            (above, ("wire.low+2.N+19-G", clk2)),
        }
        # Since the rooms read the metal at G13's far stations, the rows
        # stand far enough apart that neither the latch_p tail2 collector's
        # vias' orders below the outputs' collectors' first vias nor the clkb
        # accesses' against N's and P's lows and highs' runs are taken.
        apart: set[tuple[str, tuple[str, ...]]] = {
            (above, ("via.N.low", access)),
            (beside, (access, "wire.high.N-N+3")),
            (above, ("via.P.low", access2)),
            (beside, ("wire.high.N+19-P", access2)),
        }
        completed: dict[str, list[tuple[str, tuple[str, ...]]]] = {
            "gf180mcuD": [o for o in latch if o not in sky_only | apart] + rest,
            "sky130A": [o for o in latch if o not in gf_only] + rest,
        }
        taken = {
            # With the rooms of the end pads' own candidates, 272; 245
            # since the rooms read the metal at G13's far stations.
            "gf180mcuD": (245, "389e7d609534baa5"),
            "sky130A": (124, "3309ac2bcb243396"),
        }
        for pdk_name, among in completed.items():
            count, digest = taken[pdk_name]
            with self.subTest(pdk=pdk_name):
                pdk = pdks.load(pdk_name)
                p = params(pdk_name, dummy_switches=True)
                layout = Layout(double_tail(p, pdk), pdk)
                layout.state(*parameters_single_cuts(p))
                result = draw_double_tail(p, layout)
                orders = [(o.direction, o.items) for o in result.completed]
                self.assertEqual(len(orders), count)
                for order in among:
                    self.assertIn(order, orders)
                got, listed = completed_digest(result.completed)
                self.assertEqual(got, digest, listed)

    def test_accepted_edits_keep_the_routing(self) -> None:
        # An edit to one of the stacked stages or to the crossing alone may
        # move it against the others, which stack(), overlay() or expand()
        # then refuses.
        for pdk_name in double_tail_parameters.PROCESSES:
            with self.subTest(pdk=pdk_name):
                self.edits_keep_the_routing(pdk_name)

    def edits_keep_the_routing(self, pdk_name: str) -> None:
        pdk = pdks.load(pdk_name)
        natives = {}
        for dummy_switches in (False, True):
            p = params(pdk.name, dummy_switches)
            layout = Layout(double_tail(p, pdk), pdk)
            natives[dummy_switches] = place_double_tail(layout, dummy_switches)

        def on(
            native: NativeRows,
        ) -> Callable[[Picture, Sequence[Symmetry]], Expansion]:
            def expanded(picture: Picture, symmetry: Sequence[Symmetry]) -> Expansion:
                return expand(picture, native, name="double_tail", symmetry=symmetry)

            return expanded

        assert_edits_keep_routing(
            self,
            double_tail_layout,
            [(PLAIN, routing()), (DUMMIES, routing(True))],
            {PLAIN: on(natives[False]), DUMMIES: on(natives[True])},
            symmetry={PLAIN: SYMMETRY, DUMMIES: SYMMETRY_DUMMY_SWITCHES},
            expected=EDITS,
        )

    def test_reversed_names_draw_the_same(self) -> None:
        # The lowering draws the pictures' graph the same whatever its
        # objects are called (ledare/layout/routing/renaming.py), with
        # the dummy switches and without.
        for pdk_name, dummy_switches in itertools.product(
            double_tail_parameters.PROCESSES, (False, True)
        ):
            pdk = pdks.load(pdk_name)
            p = params(pdk_name, dummy_switches)

            def placed() -> tuple[Layout, NativeRows]:
                layout = Layout(double_tail(p, pdk), pdk)
                return layout, place_double_tail(layout, dummy_switches)

            with self.subTest(pdk=pdk_name, dummy_switches=dummy_switches):
                layout, native = placed()
                expansion = expand(
                    routing(dummy_switches),
                    native,
                    name="double_tail",
                    symmetry=SYMMETRY_DUMMY_SWITCHES if dummy_switches else SYMMETRY,
                )
                first, renamed = fingerprints(placed, drawn(layout, expansion, native))
                self.assertEqual(renamed, first)

    def test_relabelled_columns_and_lines_draw_the_same(self) -> None:
        # The pictures' columns and lines relabelled so that their names
        # sort the other way round, in the stacked stages and the crossing
        # over them alike, draw the same layout
        # (ledare/layout/routing/renaming.py), with the dummy switches
        # and without.
        for pdk_name, dummy_switches in itertools.product(
            double_tail_parameters.PROCESSES, (False, True)
        ):
            pdk = pdks.load(pdk_name)
            p = params(pdk_name, dummy_switches)

            def draws(
                texts: Sequence[str],
                symmetry: Sequence[Symmetry],
                names: Mapping[str, str],
            ) -> str:
                layout = Layout(double_tail(p, pdk), pdk)
                native = place_double_tail(layout, dummy_switches)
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

            with self.subTest(pdk=pdk_name, dummy_switches=dummy_switches):
                texts = (
                    [
                        LATCH_DUMMY_SWITCHES,
                        INPUT_DUMMY_SWITCHES,
                        FEEDBACK_DUMMY_SWITCHES,
                    ]
                    if dummy_switches
                    else [LATCH, INPUT, FEEDBACK]
                )
                symmetry = SYMMETRY_DUMMY_SWITCHES if dummy_switches else SYMMETRY
                first, relabelled = relabelled_fingerprints(
                    draws, texts, symmetry, relabelling(*texts)
                )
                self.assertEqual(relabelled, first)


if __name__ == "__main__":
    unittest.main()
