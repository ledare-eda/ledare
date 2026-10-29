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
from collections.abc import Sequence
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
# (B, L, E), in the core's columns too, and the top rails' landings that
# join the two frames; on sky130A the via on out's column that leaves for
# the capacitor and the lane to the resistor (L); and on both the ground
# rail's right landing, which leaves for the second stage's or the
# resistor's rail too.
ASYMMETRIC = {
    "gf180mcuD": (
        "top.landing.3 has no image (mirror_x 0)",
        "well2.landing.2 has no image (mirror_x 0)",
        "via.B.tail has no image (mirror_x 0)",
        "tail.ibias.gate.access.via is drawn unlike its image "
        "tail.ibias.gate.access.via (mirror_x 0)",
        "via.B.tail+2 has no image (mirror_x 0)",
        "input.y.sd.collect.spine has no image (mirror_x 0)",
        "input.x.sd.collect.spine has no image (mirror_x 0)",
        "load.y.sd.collect.spine has no image (mirror_x 0)",
        "load.y.sd.collect.via1 has no image (mirror_x 0)",
        "via.L.substrate+1 has no image (mirror_x 0)",
        "load.x.sd.collect.spine has no image (mirror_x 0)",
        "via.L.load has no image (mirror_x 0)",
        "via.E.ground2 has no image (mirror_x 0)",
        "ground.landing is drawn unlike its image ground.landing.2 (mirror_x 0)",
        "via.E.ground has no image (mirror_x 0)",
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

# By PDK: the lowerings that draw() makes, how many orders it completes,
# and their digest, which the failure lists to re-pin: on the frames as
# near as the rules let them, which the routing doesn't fit, then at the
# least gaps that its constraints need, from scratch, where the proof
# lacks what it completes. On gf180mcuD the supplies' and out's wires are
# 0.9 um wide (wire_width) and the rails as tall (rail_width), whose room
# the gaps grow to in more steps.
DRAWS = {
    "gf180mcuD": (17, 9, "5e889c26e3fc0d4b"),
    "sky130A": (3, 1, "d0274ddbdc5612b7"),
}

# By PDK: the gaps between the frames' envelopes, left to right, and
# between each frame's rows, frame by frame, top to bottom, where draw()
# derives them: on gf180mcuD the stages at stage_gap, 5.86 um, which the
# routing needs less than, and the compensation 3.045 um from the second
# stage, the room that the three lanes between them need beside the second
# stage's rows, out's and vss's 0.9 um wide, where the rules need none
# (composition.md, section 1); on sky130A the compensation at
# compensation_gap, 5 um.
GAPS = {
    "gf180mcuD": (
        (5860, 3045),
        (625, 1410, 1945, 460, 1285, 2500, 915, 670, 915, 460, 915, 230, 2375),
    ),
    "sky130A": ((5000,), (340, 975, 370, 1760, 870, 1135, 370, 500, 1200)),
}

TECHNIQUES_STATED = {
    "gf180mcuD": [
        'clear("input"): holds: input\'s brackets, L17C29–103, hold the metal of '
        "inn, inp, tail, vdd, x and y only, the rows' devices' terminals and bulks "
        "and their taps' nets",
        'clear("load"): holds: load\'s brackets, L25C37–95, hold the metal of vss, '
        "x and y only, the rows' devices' terminals and bulks and their taps' nets",
        'width(("vdd", "vss"), 900): holds: vdd and vss\'s wires on each layer from '
        "m2 up (m2, m3) 0.9 um wide, with arrays of cuts where they meet at a via",
        'width("out", 900, layers=("m2", "m3")): holds: out\'s wires on m2, m3 '
        "0.9 um wide, on their other layers at the least, with arrays of cuts "
        "where two such wires meet at a via",
    ],
    "sky130A": [
        'clear("input"): holds: input\'s brackets, L20C29–115, hold the metal of '
        "inn, inp, tail, vdd, x and y only, the rows' devices' terminals and bulks "
        "and their taps' nets",
        'clear("load"): holds: load\'s brackets, L32C39–105, hold the metal of vss, '
        "x and y only, the rows' devices' terminals and bulks and their taps' nets",
    ],
}

# How many edits the tools accept on each picture, and what they do. Most
# columns inserted or deleted in the core's columns move a declaration's
# axis off what it pairs, and a line inserted in the inputs' crossing moves
# the half turn's; moves of a column of the core's past its neighbours
# change its image. On gf180mcuD a line inserted within the resistor's row
# (22) leaves vdd's strap of the second stage, Q, facing the row's bracket
# across the gap on that line, which adds its order left of the row, as
# the lanes between them on the row's other lines imply. The tools take a
# column inserted between the core's top row's bracket and W, vss's strap
# beside it (104-108), where the top rail goes on beyond the bracket to
# the landing of vdd's run to the second stage, which moves W against its
# image, S, and which the mirror declaration refuses. A swap of two
# lanes beside the compensation, y's J and vss's M (198>206), leaves J's
# wire nearest the resistor's row and M's nearest the driver's, which the
# picture says, losing M's order against the one and J's against the other,
# which the orders after imply only where a column stands at its ends.
EDITS = """
ROUTING_GF180MCUD
  ROUTING_GF180MCUD: 219 same, 71 symmetry, 1 changed
    moves and swaps: 101 same, 6 symmetry
    symmetry: insert_columns 25-40 45-66 73-78 92-108, delete_columns 31 53 55 65 93 101, insert_lines 4 5 8 9, move_column 32>(31) 54>(53 56) 66>(65 68) 100>(102)
    changed: insert_lines 22 (orders lost 0, gained 1)
    tolerated: insert_lines 10: wire.D.L1-top left of wire.N.t0-source_1
    tolerated: move_column 114>120: load.y.sd.collect.spine below via.B.tail+2
    tolerated: move_column 114>121: load.y.sd.collect.spine below via.B.tail+2
    tolerated: move_column 114>124: load.y.sd.collect.spine below via.B.tail+2
    tolerated: move_column 114>125: load.y.sd.collect.spine below via.B.tail+2
    tolerated: move_column 114>126: load.y.sd.collect.spine below via.B.tail+2
    tolerated: move_column 114>127: load.y.sd.collect.spine below via.B.tail+2
    tolerated: move_column 114>128: load.y.sd.collect.spine below via.B.tail+2
    tolerated: move_column 118>110: lost load.y.sd.collect.spine below via.B.tail, load.y.sd.collect.spine below via.B.tail+2
    tolerated: move_column 118>111: lost load.y.sd.collect.spine below via.B.tail, load.y.sd.collect.spine below via.B.tail+2
    tolerated: move_column 118>112: lost load.y.sd.collect.spine below via.B.tail, load.y.sd.collect.spine below via.B.tail+2
    tolerated: move_column 118>113: lost load.y.sd.collect.spine below via.B.tail, load.y.sd.collect.spine below via.B.tail+2
    tolerated: swap_columns 114>118: load.y.sd.collect.spine below via.B.tail+2
    tolerated: swap_columns 114>122: load.y.sd.collect.spine below via.B.tail+2
    tolerated: swap_columns 162>170: lost wire.Q.top-well_bottom left of row.cc, wire.O.L1-top+1 left of row.cc, wire.O.top+1-input left of row.cc
    tolerated: swap_columns 198>206: lost row.driver_0 left of wire.J.substrate-load, lost wire.M.substrate+1-ground2 left of row.rz
ROUTING_SKY130A
  ROUTING_SKY130A: 127 same, 114 symmetry
    moves and swaps: 9 same, 23 symmetry
    symmetry: insert_columns 15-42 55-72 85-92 103-130, delete_columns 20-23 37 39 55-59 61 71 85-91 103-105 107 121-124, insert_lines 4 5 8 9, move_column 24>(21-23) 36>(38) 60>(55-59 62 63) 72>(71 74) 84>(86-91) 108>(107) 120>(122-124)
    tolerated: insert_lines 10: wire.D.L1-top left of wire.N.t0-tail+2
    tolerated: insert_lines 11: wire.O.L1-top+2 left of wire.D.top-cc+1
    tolerated: insert_lines 39: wire.S.substrate-ground left of wire.O.driver+1-ground+2
"""


def pdk_of(picture: Picture) -> str:
    """The PDK whose picture ``picture`` is, or an edit of it: gf180mcuD's
    has lanes in a second gap (J, K, M), sky130A's none."""
    return "gf180mcuD" if "J" in picture.header.values() else "sky130A"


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
        for name, (lowerings, count, digest) in DRAWS.items():
            with self.subTest(pdk=name):
                pdk = pdks.load(name)
                p = params(name)
                layout = Layout(miller_ota(p, pdk), pdk)
                counted = mock.patch(
                    "ic.ledare.layout.routing.pictures.expansion.lower",
                    wraps=lowering.lower,
                )
                with counted as lower:
                    result = draw_miller_ota(p, layout)
                self.assertEqual(lower.call_count, lowerings)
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
                texts: Sequence[str], symmetry: Sequence[Symmetry], name: str = name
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
