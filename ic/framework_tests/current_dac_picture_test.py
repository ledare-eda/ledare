"""Ledare's pictures, routing and lowering on the current DAC's picture,
its layout (ic/blocks/current_dac/current_dac_layout.py): its native
rows and their dummies, its symmetry check's report, what explain shows
of the overlay, the gaps that draw() derives and the orders that it
completes, the sources' rows kept clear, which expand and finish check,
that names move nothing, and that it keeps its routing through every edit
that the edit tools accept.

The block's own layout tests are in ic/blocks/current_dac/current_dac_test.py.
"""

import re
import unittest
from collections.abc import Mapping, Sequence
from unittest import mock

from ic.blocks.current_dac import current_dac_layout as dac_layout
from ic.blocks.current_dac import current_dac_parameters
from ic.blocks.current_dac.current_dac import current_dac
from ic.blocks.current_dac.current_dac_layout import (
    COLUMNS,
    ROUTING,
    SYMMETRY,
    current_dac_layout,
    draw_current_dac,
    picture,
    place_current_dac,
    techniques,
)
from ic.blocks.current_dac.current_dac_pb2 import CurrentDacParameters
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import (
    Layout,
    LayoutError,
    NativeRows,
    parameters_single_cuts,
)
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
    Kind,
    assert_edits_keep_routing,
    completed_digest,
)
from ic.ledare.layout.routing.renaming import (
    drawn,
    fingerprints,
    relabelled_fingerprints,
    relabelled_statements,
    relabelling,
)
from ic.ledare.pdk import pdk as pdks
from tools.python import sharded_unittest

PDKS = current_dac_parameters.PROCESSES


def params(name: str) -> CurrentDacParameters:
    return current_dac_parameters.parameters(name)


def placed(name: str) -> NativeRows:
    pdk = pdks.load(name)
    p = params(name)
    return place_current_dac(p, Layout(current_dac(p, pdk), pdk))


def expanded(name: str) -> Expansion:
    return expand(
        picture(),
        placed(name),
        name="current_dac",
        symmetry=SYMMETRY,
        techniques=techniques(params(name)),
    )


# Where the array's columns leave it, which their images under the
# array's mirror_y don't: vss's column V goes on up to the switches' taps,
# ibias's (I) down to its pin and the gates' top access ends it, xc's and
# xa's columns (C, A) go on up to the switches; and the middle channel,
# which only the upper row's collector of xb and access of xd take, its
# lower row joining them by stubs.
ASYMMETRIC = (
    "via.V.tap3 is drawn unlike its image via.V.tap0",
    "r5.ibias.gate.access.via is drawn unlike its image r0.ibias.gate.access.via",
    "via.C.r5+2 is drawn unlike its image via.C.r1+4",
    "via.A.r5+4 is drawn unlike its image via.A.r1+2",
    "r3.xb.sd.collect.via0 has no image",
    "r3.xb.sd.collect.via1 has no image",
    "via.B.r3+2 has no image",
    "r3.xd.sd.access.via is drawn unlike its image r3.xd.sd.access.via",
    "via.D.r3+3 is drawn unlike its image via.D.r3+3",
)

# What explain lists of where COLUMNS covers ROUTING, on gf180mcuD: ibias's
# column on the axis over each row's vss track, xc's and xb's collectors,
# the tap rows' rails, and the accesses of xa and xd on the axis, xd's
# stub and its label.
COVERED = (
    "  L28C77  an m3 run passes over an m2 run, without connecting\n"
    "  L30C77  an m3 run passes over an m2 run, without connecting\n"
    "  L32–33C77  an m3 run passes over a via and an m2 run, without connecting\n"
    "  L36C77  an m3 run passes over the vss rail, without connecting\n"
    "  L38C77  an m3 run passes over an m2 run, without connecting\n"
    "  L40–44C77  an m3 run passes over an m2 run, a via, an m1 run, xd.sd and an "
    "m2 run, without connecting\n"
    "  L46C77  an m3 run passes over the vss rail, without connecting\n"
    "  L49–50C77  an m3 run passes over an m2 run and a via, without connecting\n"
    "  L52C77  an m3 run passes over an m2 run, without connecting\n"
    "  L54C77  an m3 run passes over an m2 run, without connecting\n"
)

# By PDK: how many orders draw()'s one lowering takes of those that the
# picture leaves out, and their digest, which the failure lists to re-pin:
# each pair of drawn objects that the differences prove apart on no side, a
# row's own objects among them, with any relation that keeps them apart, by
# the IR's rule (decisions/authored_routing.md, "A picture's layout
# completes its orders in the lowering's solve, ..."), on the rows where the
# solve puts their gaps (GAPS): on gf180mcuD 183 and on sky130A 98, the 112
# and 48 that the picture's rule, the relations that the picture draws,
# took, below, and 71 and 50 of pairs that it related not, all by line, 65
# and 44 of them against the rows' own objects. On both: each switch row's outn
# collector below vss's landing on the tap row above it, the landing below
# the gate access and the feed on the line above its rail and above Q's via
# on the line below it, on m1 and m2; and r3's xb collector and r4's ibias
# access below ground's runs from U into their rows, on m2, which run on
# past them. On sky130A, all of them by line, vss's runs from Q to V on
# the tap rows by line against the same collectors, vias and accesses. On
# gf180mcuD, 100 by line and 12 left to right, where vss's wires are
# 0.5 um wide and the first via1s on the matched rows' metal, and on the tap
# rails that the routing joins to it, enclose their cuts by 0.12 um (!317):
# left to right, the top switch row's outn collector's vias left of vss's
# landing and run to V on the tap row above it, which sky130A orders below
# them, and r0's and r5's ibias accesses between ground's runs from U and
# vss's to V on their tap rows; by line, also the switches' collectors
# against each other and against P's runs beside their rows, and in the
# array r3's xb collector below its vss collector's vias and the bits'
# drains' accesses below and above ground's runs from U.
DRAWS = {
    "gf180mcuD": (183, "e289b20bf4e7e245"),
    "sky130A": (98, "b000c266c0b5cc2b"),
}

# The gaps between the rows' envelopes, top to bottom, where draw() derives
# them; the array's are their own images top to bottom (SYMMETRY), as the
# lowering's one solve holds each gap and its images equal. On sky130A
# five of them, among the switches' rows, are 320 to 400 nm wider than when
# every via was one cut, for the second cuts' pads (DRAWS), the one above
# the array 90 nm narrower, and the array's as they were, and since outn's
# other vias hold two cuts, at all but the one that the parameters name,
# the first, third and fifth are 160 nm wider again; on gf180mcuD, the
# array's middle channel 2830 nm, from 1290 nm, and the switches' gaps
# wider too. There, with ground's landings two cuts, the rows beside the
# tap rows are 625 nm from them but the middle pair's, 1115 nm from the
# inner tap rows, and the outer pairs' channels 955 nm, where with those
# landings one cut they were 585 and 620 nm; widened by the room alone,
# the inner gaps came to 745 and 995 nm above the middle and 625 and
# 1115 nm below it, and to the widest of each and its image, 745 and
# 1115 nm. At G13's relaxed spaces, where those figures held before, the
# rows beside the tap rows are 630 nm from them but the middle pair's,
# 750 nm from the inner tap rows, the outer pairs' channels 1075 nm and
# the middle channel 2890 nm, and the switches' gaps 35 to 1160 nm wider
# but the sixth, 1045 nm narrower. On sky130A since G22 (proposals/done/
# pdk_rules.md), whose matched straps stand their mcons and m1 inside their
# ends, the second, fourth and sixth gaps are 470 to 475 nm narrower, and
# the array's 105 to 315 nm, but for its middle. Since the one solve
# decides the gaps with the vias' cuts, at the least at which its second
# cuts fit rather than in the room's steps: on gf180mcuD every gap is
# narrower, the middle channel 1350 nm, the rows beside the tap rows 390 nm
# from them; on sky130A the switches' gaps 90 to 560 nm narrower and the
# array's as they were. With the pads' line ends, which come before the
# rows' span, on gf180mcuD every gap is 520 to 1560 nm wider again, for the
# rooms that stand along their lines, the middle channel 1870 nm, the rows
# beside the tap rows 910 nm from them, the cell 11.9 um taller. Since the
# orders that the lowering completes keep their objects' own shapes apart,
# a wire's but not its ends' pads, the switches' first, third and fifth
# gaps on gf180mcuD are 740 nm narrower.
GAPS = {
    "gf180mcuD": (
        2715,
        1885,
        2715,
        1885,
        3675,
        2375,
        910,
        1485,
        925,
        925,
        1870,
        925,
        925,
        1485,
        910,
    ),
    "sky130A": (
        1760,
        830,
        1760,
        830,
        2390,
        1025,
        205,
        710,
        205,
        205,
        1340,
        205,
        205,
        710,
        205,
    ),
}

TECHNIQUES = [
    'clear("tap3", "r5", "r4", "tap2", "r3", "r2", "tap1", "r1", "r0", "tap0"): '
    "holds: the brackets of tap3, r5, r4, tap2, r3, r2, tap1, r1, r0 and tap0 and "
    "the lines between them, L26–56C45–109, hold the metal of ibias, vss, xa, xb, "
    "xc and xd only, the rows' devices' terminals and bulks and their taps' nets",
    'width("vss", 500): holds: vss\'s wires on each layer from m2 up (m2, m3) '
    "0.5 um wide, with arrays of cuts where they meet at a via",
]

# How many edits of lines and columns the tools accept on each picture,
# and what they do. Inserted or deleted in ROUTING alone, most move it
# against COLUMNS, which overlay() then refuses, as does every edit of
# COLUMNS alone but one. A line inserted beside tap3's or tap0's rail (27,
# 56) moves the array's mirror_y's axis off the rails' landings; made alike
# in both, so does one within the array (28 to 55). A line inserted between
# two columns that then face each other adds an order that only the wires
# at their ends imply. COLUMNS names only I, so edits of other base
# columns no longer fail on unused header letters.
EDITS = """
ROUTING under COLUMNS (lines and columns only)
  ROUTING: 49 same, 2 symmetry, 76 misaligned
    symmetry: insert_lines 27 56
    tolerated: insert_lines 5: wire.P.L1-top+4 left of wire.Q.top+2-tapc+1
    tolerated: insert_lines 11: wire.Q.top+2-tapc+2 left of wire.V.tapc-tapb
    tolerated: insert_lines 12: wire.P.top+3-tapc+3 left of wire.Q.tapc+1-tapb+1
    tolerated: insert_lines 27: wire.U.tap3-r5 left of wire.V.tap3-r5
    tolerated: insert_lines 56: wire.I.r0+2-tap0+2 left of wire.V.r0+1-tap0, wire.U.r0+1-tap0 left of wire.I.r0+2-tap0+2
  COLUMNS: 1 same, 192 misaligned
  all alike: 48 same, 28 symmetry
    symmetry: insert_lines 28-55
    tolerated: insert_lines 28: wire.U.tap3-r5 left of wire.I.g5-r5+1
    tolerated: insert_lines 29: wire.I.g5-r5+2 left of wire.V.r5-r4
    tolerated: insert_lines 35: wire.U.r4-tap2 left of wire.I.r5+1-r4+3
    tolerated: insert_lines 36: wire.U.r4-tap2 left of wire.I.r4+2-tap2+1
    tolerated: insert_lines 37: wire.I.r4+2-tap2+2 left of wire.V.tap2-r3, wire.U.tap2-r3 left of wire.I.r4+2-tap2+2
    tolerated: insert_lines 38: wire.U.tap2-r3 left of wire.I.tap2+1-r2+2
    tolerated: insert_lines 45: wire.I.tap2+1-r2+3 left of wire.V.r2+1-tap1, wire.U.r2+1-tap1 left of wire.I.tap2+1-r2+3
    tolerated: insert_lines 46: wire.U.r2+1-tap1 left of wire.I.r2+2-tap1+1
    tolerated: insert_lines 47: wire.I.r2+2-tap1+2 left of wire.V.tap1-r1+1, wire.U.tap1-r1+1 left of wire.I.r2+2-tap1+2
    tolerated: insert_lines 48: wire.U.tap1-r1+1 left of wire.I.tap1+1-r0
    tolerated: insert_lines 55: wire.U.r0+1-tap0 left of wire.I.r0-r0+3
"""

# And the moves and swaps of columns: COLUMNS draws only I. The accepted
# edits of ROUTING neither move I nor pass it, so keep the pictures aligned
# and have the same outcomes as edits made in both alike. COLUMNS' own
# moves all move I against ROUTING. Swaps of two columns change the routing,
# as the picture says they would: c's and cn's (G and H, 7>12), b's and bn's (J
# and K, 17>22), and vss's right one and xd's (V and D, 113>116) trade
# their orders against what they pass, and vdd's and vss's left one (N and
# U, 37>41) adds orders that the orders before don't imply, losing none.
MOVES = """
ROUTING under COLUMNS (moves and swaps only)
  ROUTING: 31 same, 4 changed
    changed: swap_columns 7>12 (orders lost 1, gained 1), swap_columns 17>22 (orders lost 2, gained 2), swap_columns 37>41 (orders lost 0, gained 10), swap_columns 113>116 (orders lost 1, gained 6)
  COLUMNS: 72 misaligned
  all alike: 31 same, 4 changed
    changed: swap_columns 7>12 (orders lost 1, gained 1), swap_columns 17>22 (orders lost 2, gained 2), swap_columns 37>41 (orders lost 0, gained 10), swap_columns 113>116 (orders lost 1, gained 6)
"""


def edits_keep_routing(test: unittest.TestCase, only: Kind, expected: str) -> None:
    """The edits of the kind ``only`` that the tools accept keep the
    routing on both PDKs, but for those that ``expected`` pins."""
    for name in PDKS:
        with test.subTest(pdk=name):
            native = placed(name)

            def expanded(
                picture: Picture,
                symmetry: Sequence[Symmetry],
                native: NativeRows = native,
            ) -> Expansion:
                return expand(picture, native, name="current_dac", symmetry=symmetry)

            assert_edits_keep_routing(
                test,
                dac_layout,
                [(Composition(("ROUTING",), "COLUMNS"), picture())],
                expanded,
                symmetry=SYMMETRY,
                expected=expected,
                only=only,
            )


class AEditsTest(unittest.TestCase):
    """The edits of lines and columns, in a shard of their own."""

    maxDiff = None

    def test_accepted_edits_of_lines_and_columns_keep_the_routing(self) -> None:
        edits_keep_routing(self, "lines and columns", EDITS)


class AMovesTest(unittest.TestCase):
    """The moves and swaps of columns, in a shard of their own."""

    maxDiff = None

    def test_accepted_moves_and_swaps_keep_the_routing(self) -> None:
        edits_keep_routing(self, "moves and swaps", MOVES)


class BDrawTest(unittest.TestCase):
    """The block's picture expanded and drawn, on both PDKs."""

    maxDiff = None

    def test_drawn_on_native_rows(self) -> None:
        # Native rows with a dummy at each end of each source row, tied
        # where the rows end on vss, and authored routing: the native
        # placement draws none of the routing's layers.
        for name in PDKS:
            with self.subTest(pdk=name):
                drawn = current_dac_layout.draw(params(name), pdks.load(name))
                native = drawn.native_rows
                assert native is not None
                self.assertEqual(sum(d.mosfet.fingers for d in drawn.cell.dummies), 12)
                self.assertFalse(
                    any(s.layer in ("m2", "m3", "via1", "via2") for s in native.shapes)
                )

    def test_asymmetric_report(self) -> None:
        for name in PDKS:
            with self.subTest(pdk=name):
                self.assertEqual(expanded(name).asymmetric, ASYMMETRIC)

    def test_explain_shows_the_overlay_over_the_picture(self) -> None:
        text = expanded("gf180mcuD").explain()
        covered = text.split("Where an overlay covers the picture below:\n")[1]
        covered = covered.split("Elements, by line and column:")[0]
        self.assertEqual(covered, COVERED)

    def test_draws(self) -> None:
        for name, (count, digest) in DRAWS.items():
            with self.subTest(pdk=name):
                pdk = pdks.load(name)
                p = params(name)
                layout = Layout(current_dac(p, pdk), pdk)
                # As the block's layout draws it, with the nets that keep
                # single cuts stated.
                layout.state(*parameters_single_cuts(p))
                counted = mock.patch(
                    "ic.ledare.layout.routing.pictures.expansion.lower",
                    wraps=lowering.lower,
                )
                with counted as lower:
                    result = draw_current_dac(p, layout)
                self.assertEqual(lower.call_count, 1)
                self.assertEqual(len(result.completed), count)
                got, listed = completed_digest(result.completed)
                self.assertEqual(got, digest, listed)
                native = layout.native_rows
                assert native is not None
                rows = native.rows
                self.assertEqual(
                    tuple(
                        upper.envelope.y0 - lower_.envelope.y1
                        for upper, lower_ in zip(rows, rows[1:])
                    ),
                    GAPS[name],
                )

    def test_states_its_techniques(self) -> None:
        # expand checks them against the picture: the controls' columns
        # stand left of the sources' rows, xa to xd's right of them, and
        # ibias's on the axis is theirs; vss's wires are drawn from m2 up.
        for name in PDKS:
            with self.subTest(pdk=name):
                self.assertEqual(
                    [str(v) for v in expanded(name).techniques], TECHNIQUES
                )

    def test_finish_checks_the_rows_kept_clear(self) -> None:
        # Metal of a control drawn over the sources after the picture.
        pdk = pdks.load("gf180mcuD")
        p = params(pdk.name)
        layout = Layout(current_dac(p, pdk), pdk)
        draw_current_dac(p, layout)
        native = layout.native_rows
        assert native is not None
        rows = {row.declaration.name: row for row in native.rows}
        r3 = rows["r3"].active
        layout.cell.add("m3", Rect(r3.x0 + 1000, r3.y0, r3.x0 + 1280, r3.y1), "a")
        with self.assertRaisesRegex(LayoutError, re.escape("clear(")):
            layout.finish()


class CRelabelTest(unittest.TestCase):
    def test_relabelled_columns_and_lines_draw_the_same(self) -> None:
        # The pictures' columns and lines relabelled so that their names
        # sort the other way round, in ROUTING and COLUMNS alike, the
        # declarations' with them, draw the same layout, with the
        # techniques that the layout states
        # (ic/ledare/layout/routing/renaming.py) and the via that the
        # parameters name keeps one cut, relabelled; and the lowering finds
        # it, so that a name that the relabelling left behind fails by
        # name. Here the fingerprints would differ too, as the via can take
        # a second cut unnamed, but a via that can't, as the folded
        # cascode's, draws the same named or not.
        texts = [ROUTING, COLUMNS]
        names = relabelling(*texts)
        for name in PDKS:
            pdk = pdks.load(name)
            p = params(name)

            def draws(
                texts: Sequence[str],
                symmetry: Sequence[Symmetry],
                names: Mapping[str, str],
                p: CurrentDacParameters = p,
            ) -> str:
                layout = Layout(current_dac(p, pdk), pdk)
                layout.state(*relabelled_statements(parameters_single_cuts(p), names))
                native = place_current_dac(p, layout)
                below, top = texts
                expansion = expand(
                    overlay(parse(below), parse(top)),
                    native,
                    name="current_dac",
                    symmetry=symmetry,
                    techniques=techniques(p),
                )
                draw(layout, expansion, native)
                self.assertEqual(
                    sorted(set(layout._single_vias()) - layout._vias_found), []
                )
                return layout.cell.fingerprint()

            with self.subTest(pdk=name):
                first, relabelled = relabelled_fingerprints(
                    draws, texts, SYMMETRY, names
                )
                self.assertEqual(relabelled, first)


class DRenamedTest(unittest.TestCase):
    def test_reversed_names_draw_the_same(self) -> None:
        # The lowering draws the picture's graph the same whatever its
        # objects are called (ic/ledare/layout/routing/renaming.py), with
        # the techniques that the layout states and the via that the
        # parameters name keeps one cut, renamed with it.
        for name in PDKS:
            pdk = pdks.load(name)
            p = params(name)

            def rows(p: CurrentDacParameters = p) -> tuple[Layout, NativeRows]:
                layout = Layout(current_dac(p, pdk), pdk)
                layout.state(*parameters_single_cuts(p))
                return layout, place_current_dac(p, layout)

            layout, native = rows()
            expansion = expand(
                picture(),
                native,
                name="current_dac",
                symmetry=SYMMETRY,
                techniques=techniques(p),
            )
            graph = drawn(layout, expansion, native)
            with self.subTest(pdk=name):
                first, renamed = fingerprints(rows, graph)
                self.assertEqual(renamed, first)


if __name__ == "__main__":
    sharded_unittest.main()
