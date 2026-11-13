"""Ledare's pictures, routing and lowering on the Miller OTA's pictures, its
layout (ic/blocks/miller_ota/miller_ota_layout.py), a picture per PDK:
frames of rows side by side, a row of a capacitor and one of resistors
among them; its symmetry check's report, each declaration within the
core's frame (`frame="core"`); the gaps between the rows and between the
frames that draw() derives and the orders that it completes; the input
pair and the mirror kept clear, which expand and finish check; that names
move nothing; and that it keeps its routing through every edit that the
edit tools accept.

The block's own layout tests are in
ic/blocks/miller_ota/miller_ota_layout_test.py.
"""

import re
import unittest
from collections.abc import Mapping, Sequence
from unittest import mock

from ic.blocks.miller_ota import miller_ota_layout as miller_layout
from ic.blocks.miller_ota import miller_ota_parameters
from ic.blocks.miller_ota.miller_ota import miller_ota
from ic.blocks.miller_ota.miller_ota_layout import (
    ROUTING_GF180MCUD,
    ROUTING_SKY130A,
    SYMMETRY,
    draw_miller_ota,
    miller_ota_layout,
    place_miller_ota,
    routing,
    techniques,
)
from ic.blocks.miller_ota.miller_ota_pb2 import MillerOtaParameters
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

PDKS = miller_ota_parameters.PROCESSES

# Each PDK's picture, by the name of its constant.
NAMES = {"gf180mcuD": "ROUTING_GF180MCUD", "sky130A": "ROUTING_SKY130A"}
TEXTS = {"gf180mcuD": ROUTING_GF180MCUD, "sky130A": ROUTING_SKY130A}


def params(name: str) -> MillerOtaParameters:
    return miller_ota_parameters.parameters(name)


def placed(name: str) -> tuple[Layout, NativeRows]:
    pdk = pdks.load(name)
    p = params(name)
    layout = Layout(miller_ota(p, pdk), pdk)
    return layout, place_miller_ota(p, layout)


def expanded(name: str) -> Expansion:
    _, native = placed(name)
    return expand(
        routing(name),
        native,
        name="miller_ota",
        symmetry=SYMMETRY[name],
        techniques=techniques(params(name)),
    )


# What the symmetry check finds in each picture that no declaration
# matches: x's and y's points, which have no mirror image (on sky130A y's
# column stands on the axis, its points their own images, but its via to
# the compensation's wire, which leaves it one way); the points on the
# axis drawn unlike themselves, which hold one side's wire only; on
# gf180mcuD the lanes in the gap between the core and the second stage
# (B, L), in the core's columns too, and the landings of vdd's step
# between the frames' top rails (G); on sky130A the via on out's column
# that leaves for the capacitor and the lane to the resistor (L); and on
# both the ground rail's right landing, which leaves for the second
# stage's or the resistor's rail too.
ASYMMETRIC = {
    "gf180mcuD": (
        "well2.landing.2 has no image (mirror_x 0)",
        "top.landing.3 has no image (mirror_x 0)",
        "via.B.tail has no image (mirror_x 0)",
        "tail.ibias.gate.access.via is drawn unlike its image "
        "tail.ibias.gate.access.via (mirror_x 0)",
        "via.B.well_mid+1 has no image (mirror_x 0)",
        "input.y.sd.collect.spine has no image (mirror_x 0)",
        "input.x.sd.collect.spine has no image (mirror_x 0)",
        "load.y.sd.collect.spine has no image (mirror_x 0)",
        "load.y.sd.collect.via1 has no image (mirror_x 0)",
        "via.L.rz has no image (mirror_x 0)",
        "load.x.sd.collect.spine has no image (mirror_x 0)",
        "via.L.load has no image (mirror_x 0)",
        "ground.landing is drawn unlike its image ground.landing.2 (mirror_x 0)",
    ),
    "sky130A": (
        "input.x.sd.collect.spine has no image (mirror_x 0)",
        "via.Q.well+1 has no image (mirror_x 0)",
        "via.A.well+3 is drawn unlike its image via.A.well+3 (mirror_x 0)",
        "bend.L.well+3 has no image (mirror_x 0)",
        "load.x.sd.collect.spine has no image (mirror_x 0)",
        "bend.L.driver+1 has no image (mirror_x 0)",
        "ground.landing is drawn unlike its image ground.landing.2 (mirror_x 0)",
    ),
}

# By PDK: how many orders draw()'s one lowering takes of those that the
# picture leaves out, and their digest, which the failure lists to re-pin:
# each pair of drawn objects that the differences prove apart on no side, a
# row's own objects among them, with any relation that keeps them apart, by
# the IR's rule (decisions/authored_routing.md, "A picture's layout
# completes its orders in the lowering's solve, ..."). The lowering places
# the frames in the same solve ("Frames side by side are placed in the one
# solve, ..."). On gf180mcuD, its supplies' and out's wires 0.9 um wide
# (wire_width) and its rails as tall (rail_width), out's lane to CC (K) on
# m4, and the second stage's middle well tap (well_mid): 81, 75 of them by
# line and 6 left to right, 47 of pairs that the picture's rule, the
# relations that the picture draws, related not, 44 of those against the
# rows' own objects. Of the 34 that the picture's rule took, 30 again: by
# line on m1 and m2, the input pair's tail's escapes below its gates'
# accesses, the well tap's landings below the tail's collector, x's
# collectors' vias and buses against y's in the input pair and in the load,
# each bias source's gate access against its out collector's escape, the top
# tap's landing below the second stage's well tap's, and the compensation
# resistor's via at L below out's collector's bus and first via and the
# substrate tap's landing in the second stage; and left to right, two of
# them at the inputs' crossing on the tracks t0 to t3, on m2, y's gate
# access against K's via at the load, and that via and y's m1 wire from it
# into RZ against the driver's gate metal, of y, which the picture joins to
# them through m2 alone, so that the proof holds them apart on m1
# (decisions/authored_routing.md, "The lowering fills the gap between two
# shapes of one net ..."). L's via stands below out's collector's second
# via, where the picture's rule stood it left of it; and the differences
# prove the wire on line rz to L, which continues y's bus straight, apart
# from out's collector, which the picture's rule ordered it against. One of
# those keeps two pieces of one conductor apart: via.Q+13.well left of
# wire.K.tail-well (on m4), the via up to the lane from M6's drains' track
# and K's column, which the lane's m4 feed and its bend at K join
# (ic/ledare/docs/proposals/framework_feedback.md, "A completion spaces a
# column from the via at the end of its own hop"). On sky130A 39: the 5 that
# the picture's rule took, four left to right at the inputs' crossing, on
# m2, and the compensation resistor's terminal a's landing above the other
# landing on its row, on m3; and 34 of pairs that it related not, 32 against
# the rows' own objects.
DRAWS = {
    "gf180mcuD": (81, "2fa6b6186267a4df"),
    "sky130A": (39, "63058da96128d7dd"),
}

# By PDK: the gaps between the frames' envelopes, left to right, and
# between each frame's rows, frame by frame, top to bottom, where draw()
# derives them: on gf180mcuD the stages at stage_gap, 5.86 um, which the
# routing needs less than, and the compensation 1.63 um from the second
# stage, the room that out's lane between them (K), on m4 at its least,
# its via up to CC's terminal on m5 standing on it, and that via's space
# from CC's bottom plate need beside the second stage's rows, where the
# rules need none (composition.md, section 1): the order that keeps the
# lane's via up from M6's drains' track from K costs none of it, as the
# via stands 4.15 um left of K; each frame's rows as near as the routing
# lets them, the frames aligned at their bottom rails; on sky130A the
# compensation at compensation_gap, 5 um. On gf180mcuD, its rows with a
# dummy at each end but the driver's, the core's top rows stand 1255 and
# 240 nm apart and its input row 2505 nm from its well tap at G13's
# relaxed spaces, and the second stage's rows 385 to 1255 nm apart; without
# the dummies the second cuts' pads stood them 1255, 865 and 2505 nm, and
# 805 to 1255 nm, apart (1205, 835 and 2395 nm, and 1025 to 1130 nm, at
# the PDK's least; 685, 730 and 2135 nm, and 510 to 965 nm, while every
# via was one cut);
# on sky130A, with y's and the inputs' stated, six of its gaps 200 to
# 680 nm wider than while every via was one cut, and since G22
# (proposals/done/pdk_rules.md) four of them 70 nm narrower, as its matched
# straps stand their mcons and m1 inside their ends. Since the lowering
# chooses the vias' cuts in its one solve (step 3 of proposals/lowering.md),
# on sky130A the input pair 2160 nm above the well tap and the load 1535 nm
# below the substrate tap, as x's second cuts need, and its other gaps 140
# to 480 nm narrower; and since it places the frames' rows in that solve
# (step 5), where the line ends come before the rows' span, on gf180mcuD
# the core's top rows stand 995 nm apart and its input row 2765 nm from
# its well tap, and the second stage's rows 345 to 1255 nm apart, its
# line ends none (README.md, "Single cuts"); and since the orders that the
# lowering completes keep their objects' own shapes apart, a wire's but
# not its ends' pads, the input row 2655 nm from its well tap and the
# fifth gap 110 nm narrower; and since the completion takes any relation
# that keeps two objects apart, on sky130A the load 1530 nm below the
# substrate tap.
GAPS = {
    "gf180mcuD": (
        (5860, 1630),
        (995, 285, 2655, 390, 1235, 255, 1255, 905, 905, 1255, 510, 945, 345, 1200),
    ),
    "sky130A": ((5000,), (340, 635, 140, 140, 2160, 870, 1530, 300, 500, 1200)),
}

TECHNIQUES_STATED = {
    "gf180mcuD": [
        'clear("input"): holds: input\'s brackets, L21C29–103, hold the metal of '
        "inn, inp, tail, vdd, x and y only, the rows' devices' terminals and bulks "
        "and their taps' nets",
        'clear("load"): holds: load\'s brackets, L29C37–95, hold the metal of vss, '
        "x and y only, the rows' devices' terminals and bulks and their taps' nets",
        'width(("vdd", "vss"), 900): holds: vdd and vss\'s wires on each layer from '
        "m2 up (m2, m3) 0.9 um wide, with arrays of cuts where they meet at a via",
        'width("out", 900, layers=("m2", "m3")): holds: out\'s wires on m2, m3 '
        "0.9 um wide, on their other layers at the least, with arrays of cuts "
        "where two such wires meet at a via",
    ],
    "sky130A": [
        'clear("input"): holds: input\'s brackets, L21C29–115, hold the metal of '
        "inn, inp, tail, vdd, x and y only, the rows' devices' terminals and bulks "
        "and their taps' nets",
        'clear("load"): holds: load\'s brackets, L33C39–105, hold the metal of vss, '
        "x and y only, the rows' devices' terminals and bulks and their taps' nets",
    ],
}

# How many edits the tools accept on each picture, and what they do. Most
# columns inserted or deleted in the core's columns move a declaration's
# axis off what it pairs, and a line inserted in the inputs' crossing moves
# the half turn's; moves of a column of the core's past its neighbours
# change its image. The tools take a column inserted between the core's
# top row's bracket and W, vss's strap beside it (104-108), where the top
# rail goes on beyond the bracket to the landing of vdd's step to the
# second stage's top rail (G), which moves W against its image, S, and
# which the mirror declaration refuses. On gf180mcuD vss's straps W and F
# face each other across the gap with nothing between them on one line
# only, the blank line between the load's row and the bottom rails (30),
# where y's lane (L) has ended: deleting it loses W's order left of F,
# which the run between the bottom rails' landings, from W's to the second
# stage's, implies. A swap of out's strap O and vdd's Q (162>170) moves
# which of them stands nearest the resistor's row, on the row's lines,
# below the lane beside the compensation (K): Q's order left of the row
# goes to O's, which Q's left of O implies.
EDITS = """
ROUTING_GF180MCUD
  ROUTING_GF180MCUD: 228 same, 70 symmetry, 1 changed
    moves and swaps: 76 same, 6 symmetry, 1 changed
    symmetry: insert_columns 25-40 45-66 73-78 92-108, delete_columns 31 53 55 65 101, insert_lines 4 5 8 9, move_column 32>(31) 54>(53 56) 66>(65 68) 100>(102)
    changed: delete_lines 30 (orders lost 1, gained 0), swap_columns 162>170 (orders lost 1, gained 1)
    tolerated: insert_lines 26: wire.S.L1-substrate left of wire.D.well-ground+2
    tolerated: move_column 114>120: load.y.sd.collect.spine below via.B.well_mid+1
    tolerated: move_column 114>121: load.y.sd.collect.spine below via.B.well_mid+1
    tolerated: move_column 114>122: load.y.sd.collect.spine below via.B.well_mid+1
    tolerated: move_column 114>123: load.y.sd.collect.spine below via.B.well_mid+1
    tolerated: move_column 114>124: load.y.sd.collect.spine below via.B.well_mid+1
    tolerated: move_column 114>125: load.y.sd.collect.spine below via.B.well_mid+1
    tolerated: move_column 114>126: load.y.sd.collect.spine below via.B.well_mid+1
    tolerated: move_column 114>127: load.y.sd.collect.spine below via.B.well_mid+1
    tolerated: move_column 114>128: load.y.sd.collect.spine below via.B.well_mid+1
    tolerated: move_column 118>110: lost load.y.sd.collect.spine below via.B.tail, load.y.sd.collect.spine below via.B.well_mid+1
    tolerated: move_column 118>111: lost load.y.sd.collect.spine below via.B.tail, load.y.sd.collect.spine below via.B.well_mid+1
    tolerated: move_column 118>112: lost load.y.sd.collect.spine below via.B.tail, load.y.sd.collect.spine below via.B.well_mid+1
    tolerated: move_column 118>113: lost load.y.sd.collect.spine below via.B.tail, load.y.sd.collect.spine below via.B.well_mid+1
    tolerated: swap_columns 114>118: load.y.sd.collect.spine below via.B.well_mid+1
ROUTING_SKY130A
  ROUTING_SKY130A: 128 same, 110 symmetry
    moves and swaps: 9 same, 21 symmetry
    symmetry: insert_columns 15-42 55-69 85-92 103-130, delete_columns 20-23 37 39 55-59 61 85-91 103-105 107 121-124, insert_lines 4 5 8 9, move_column 24>(21-23) 36>(38) 60>(55-59 62 63) 84>(86-91) 108>(107) 120>(122-124)
    tolerated: insert_lines 10: wire.D.L1-top left of wire.N.t0-well_tail+1
    tolerated: insert_lines 11: wire.O.L1-top+2 left of wire.D.top-cc+1
    tolerated: insert_lines 40: wire.S.substrate-ground left of wire.O.driver+1-ground+2
"""


def pdk_of(picture: Picture) -> str:
    """The PDK whose picture ``picture`` is, or an edit of it, by its rows,
    which no edit renames: gf180mcuD's draws a second stage (`well2`),
    sky130A's none."""
    return "gf180mcuD" if any(b.name == "well2" for b in picture.bands) else "sky130A"


def _gaps(native: NativeRows) -> tuple[tuple[int, ...], tuple[int, ...]]:
    envelopes = [f.envelope for f in native.frames]
    return (
        tuple(b.x0 - a.x1 for a, b in zip(envelopes, envelopes[1:])),
        tuple(
            native.rows[u].envelope.y0 - native.rows[v].envelope.y1
            for u, v in native.adjacent
        ),
    )


class MillerOtaPictureTest(unittest.TestCase):
    maxDiff = None

    def test_drawn_on_native_frames(self) -> None:
        # Native frames, the compensation's capacitor and resistor rows
        # among them, and authored routing: the native placement draws none
        # of the routing's layers but the capacitor's.
        for name in PDKS:
            with self.subTest(pdk=name):
                layout = miller_ota_layout.draw(params(name), pdks.load(name))
                native = layout.native_rows
                assert native is not None
                self.assertEqual(
                    [f.name for f in native.frames],
                    ["core", "second", "compensation"]
                    if name == "gf180mcuD"
                    else ["core", "compensation"],
                )
                self.assertEqual(native.plates, {"CC": 1})
                self.assertEqual(native.strips, {"RZ": params(name).rz_multiplier})
                # The capacitor's bottom plate is m3 on sky130A.
                self.assertFalse(
                    any(s.layer in ("m2", "via1", "via2") for s in native.shapes)
                )

    def test_asymmetric_report(self) -> None:
        for name in PDKS:
            with self.subTest(pdk=name):
                self.assertEqual(expanded(name).asymmetric, ASYMMETRIC[name])

    def test_draws(self) -> None:
        for name, (count, digest) in DRAWS.items():
            with self.subTest(pdk=name):
                pdk = pdks.load(name)
                p = params(name)
                layout = Layout(miller_ota(p, pdk), pdk)
                # As the block's layout draws it, with the nets that keep
                # single cuts stated.
                layout.state(*parameters_single_cuts(p))
                counted = mock.patch(
                    "ic.ledare.layout.routing.pictures.expansion.lower",
                    wraps=lowering.lower,
                )
                with counted as lower:
                    result = draw_miller_ota(p, layout)
                self.assertEqual(lower.call_count, 1)
                self.assertEqual(len(result.completed), count)
                got, listed = completed_digest(result.completed)
                self.assertEqual(got, digest, listed)
                self.assertEqual(_gaps(result.native), GAPS[name])

    def test_states_its_techniques(self) -> None:
        # expand checks them against the picture: only the pair's own nets'
        # metal crosses its row, the tail's columns, and only x's and y's
        # the mirror's, on sky130A y's on the axis.
        for name in PDKS:
            with self.subTest(pdk=name):
                self.assertEqual(
                    [str(v) for v in expanded(name).techniques],
                    TECHNIQUES_STATED[name],
                )

    def test_finish_checks_the_rows_kept_clear(self) -> None:
        # Metal of ibias drawn over the mirror after the picture.
        pdk = pdks.load("gf180mcuD")
        p = params(pdk.name)
        layout = Layout(miller_ota(p, pdk), pdk)
        draw_miller_ota(p, layout)
        native = layout.native_rows
        assert native is not None
        rows = {row.declaration.name: row for row in native.rows}
        load = rows["load"].active
        layout.cell.add(
            "m3", Rect(load.x0 + 1000, load.y0, load.x0 + 1280, load.y1), "ibias"
        )
        with self.assertRaisesRegex(LayoutError, re.escape("clear(")):
            layout.finish()

    def test_reversed_names_draw_the_same(self) -> None:
        # The lowering draws the picture's graph the same whatever its
        # objects are called (ic/ledare/layout/routing/renaming.py), across
        # frames as within them.
        for name in PDKS:

            def rows(name: str = name) -> tuple[Layout, NativeRows]:
                return placed(name)

            layout, native = rows()
            expansion = expand(
                routing(name),
                native,
                name="miller_ota",
                symmetry=SYMMETRY[name],
                techniques=techniques(params(name)),
            )
            graph = drawn(layout, expansion, native)
            with self.subTest(pdk=name):
                first, renamed = fingerprints(rows, graph)
                self.assertEqual(renamed, first)

    def test_relabelled_columns_and_lines_draw_the_same(self) -> None:
        # Each picture's columns and lines relabelled so that their names
        # sort the other way round, the declarations' with them, draw the
        # same layout (ic/ledare/layout/routing/renaming.py).
        for name in PDKS:

            def draws(
                texts: Sequence[str],
                symmetry: Sequence[Symmetry],
                names: Mapping[str, str],
                name: str = name,
            ) -> str:
                layout, native = placed(name)
                (text,) = texts
                expansion = expand(
                    parse(text),
                    native,
                    name="miller_ota",
                    symmetry=symmetry,
                    techniques=techniques(params(name)),
                )
                draw(layout, expansion, native)
                return layout.cell.fingerprint()

            texts = [TEXTS[name]]
            with self.subTest(pdk=name):
                first, relabelled = relabelled_fingerprints(
                    draws, texts, SYMMETRY[name], relabelling(*texts)
                )
                self.assertEqual(relabelled, first)

    def test_accepted_edits_keep_the_routing(self) -> None:
        rows = {name: placed(name)[1] for name in PDKS}

        def expanded(picture: Picture, symmetry: Sequence[Symmetry]) -> Expansion:
            return expand(
                picture, rows[pdk_of(picture)], name="miller_ota", symmetry=symmetry
            )

        compositions = {name: Composition((NAMES[name],)) for name in PDKS}
        assert_edits_keep_routing(
            self,
            miller_layout,
            [(compositions[name], routing(name)) for name in PDKS],
            expanded,
            symmetry={compositions[name]: SYMMETRY[name] for name in PDKS},
            expected=EDITS,
        )


if __name__ == "__main__":
    unittest.main()
