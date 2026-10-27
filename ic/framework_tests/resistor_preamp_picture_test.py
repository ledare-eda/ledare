"""Ledare's pictures, routing and lowering on the resistor-load
preamplifier's picture, its layout
(ic/blocks/resistor_preamp/resistor_preamp_layout.py): its rows, a row of
resistors among them, drawn without the rows engine, its symmetry check's
report, what explain shows of the overlay, the gaps that draw() derives
and the orders that it completes, the quad kept clear, which expand and
finish check, that names move nothing, and that it keeps its routing
through every edit that the edit tools accept.

The block's own layout tests are in
ic/blocks/resistor_preamp/resistor_preamp_layout_test.py.
"""

import re
import unittest
from collections.abc import Sequence
from unittest import mock

from ic.blocks.resistor_preamp import (
    resistor_preamp_layout,
    resistor_preamp_parameters,
)
from ic.blocks.resistor_preamp.resistor_preamp import resistor_preamp
from ic.blocks.resistor_preamp.resistor_preamp_layout import (
    COLUMNS,
    ROUTING,
    SYMMETRY,
    TECHNIQUES,
    draw_resistor_preamp,
    place_resistor_preamp,
    routing,
)
from ic.blocks.resistor_preamp.resistor_preamp_pb2 import ResistorPreampParameters
from ic.ledare.layout.geometry import Rect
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
from ic.ledare.pdk import pdk as pdks

PDK = "sky130A"


def params() -> ResistorPreampParameters:
    return resistor_preamp_parameters.parameters(PDK)


def placed() -> tuple[Layout, NativeRows]:
    pdk = pdks.load(PDK)
    layout = Layout(resistor_preamp(params(), pdk), pdk)
    return layout, place_resistor_preamp(layout)


def expanded() -> Expansion:
    _, native = placed()
    return expand(
        routing(),
        native,
        name="resistor_preamp",
        symmetry=SYMMETRY,
        techniques=TECHNIQUES,
    )


# What explain lists of where COLUMNS covers ROUTING: ibias's column on the
# axis over the via of the track that collects the replica's sources, the
# track of the reference's sources, the stub that joins the reference's
# drain to that via, and the drain's label.
COVERED = (
    "  L44–47C111  an m3 run passes over a via, an m2 run, an m1 run and ref.sd, "
    "without connecting\n"
)

# The lowerings that draw() makes, how many orders it completes, and their
# digest, which the failure lists to re-pin: three lowerings, on the rows
# as near as the rules let them, which the routing doesn't fit, at the
# least gaps that its constraints need, where the proof wants one order,
# and from scratch at the gaps that it needs, where it wants that order
# again: on m1, the run from vdd's strap to R1's upper terminal left of the
# run from it to R2's, both of which leave the terminal on its line.
DRAWS = (3, 1, "a599cddb7681acdf")

# The gaps between the rows' envelopes, top to bottom, where draw() derives
# them: between the loads and the top tap, the outputs' and the inputs'
# crossings, eight tracks; above each quad row its outputs' two tracks and
# its sources' between them; below each its two inputs' tracks; between
# the lower tap and the replica, its gates' track; between the replica and
# the reference, the replica's drains', its sources' and the reference's
# sources' tracks; and below the reference, each gap with one track or one
# access.
GAPS = (3410, 1760, 690, 1760, 690, 270, 1000, 500, 500, 500, 500, 500)

TECHNIQUE = (
    'clear("quad1", "mid", "quad2"): holds: the brackets of quad1, mid and '
    "quad2 and the lines between them, L26–36C46–176, hold the metal of inn, inp, "
    "outn, outp, tail and vss only, the rows' devices' terminals and bulks and "
    "their taps' nets"
)

# How many edits the tools accept on each picture, and what they do.
EDITS = """
ROUTING under COLUMNS
  ROUTING: 45 same, 8 symmetry, 171 misaligned, 1 changed
    moves and swaps: 8 symmetry, 91 misaligned
    symmetry: insert_lines 8 9 12 13 15 16 19 20, swap_columns 67>93 67>101 93>101 99>101 121>123 121>129 121>155 129>155
    changed: delete_lines 4 (orders lost 1, gained 0)
    tolerated: insert_lines 6: wire.U.top-loads+4 left of wire.M.loads+2-o2
    tolerated: insert_lines 30: wire.U.upper-mid left of wire.J.quad1+3-quad2+2
    tolerated: insert_lines 38: wire.E.quad1+2-quad2+4 left of wire.F.quad2+2-bottom
    tolerated: insert_lines 50: wire.B.mid+2-bias+2 left of wire.U.bias-tails
  COLUMNS: 1 same, 392 misaligned
    moves and swaps: 2625 misaligned
  all alike: 18 same, 153 symmetry
    moves and swaps: 98 symmetry, 1 changed
    symmetry: insert_columns 18-61 75-87 124 139-151 162-205, delete_columns 24-28 30-34 47 75-78 80-83 139-142 144-147 175 188-192 194-198, move_column 17>(12-16 19-22) 23>(12-16 25-28) 29>(25-28 31-34) 35>(31-34 37-40) 41>(43 44) 48>(47 50) 79>(75-78 81-84) 143>(139-142 145-148) 174>(173 176) 181>(180) 187>(183-186 189-192) 193>(189-192 195-198) 199>(195-198) 205>(201-204), swap_columns 17>23 23>29 29>35 67>93 67>101 93>101 99>101 108>111 111>114 121>123 121>129 121>155 129>155 181>187 187>193 193>199 199>205
    changed: swap_columns 35>41 (orders lost 3, gained 3)
"""


class ResistorPreampPictureTest(unittest.TestCase):
    maxDiff = None

    def test_drawn_without_automatic_routing(self) -> None:
        # Native rows, the loads a row of resistors among them, with a dummy
        # at each end of each row of transistors, and authored routing:
        # neither the rows engine's completion, drawing nor routing draws
        # any of it, and the native placement draws none of the routing's
        # layers.
        with (
            mock.patch(
                "ic.ledare.layout.rows.generating.complete",
                side_effect=AssertionError("automatic completion called"),
            ),
            mock.patch(
                "ic.ledare.layout.rows.drawing.draw",
                side_effect=AssertionError("automatic drawing called"),
            ),
            mock.patch(
                "ic.ledare.layout.rows.routing.routed",
                side_effect=AssertionError("automatic routing called"),
            ),
        ):
            drawn_ = resistor_preamp_layout.resistor_preamp_layout.draw(
                params(), pdks.load(PDK)
            )
        native = drawn_.native_rows
        assert native is not None
        self.assertEqual(native.strips, {"R1": 2, "R2": 2})
        self.assertFalse(
            any(s.layer in ("m2", "m3", "via1", "via2") for s in native.shapes)
        )

    def test_symmetric(self) -> None:
        # The crossings are their own images turned half a turn, which the
        # half turns pair, and everything else mirrors.
        self.assertEqual(expanded().asymmetric, ())

    def test_explain_shows_the_overlay_over_the_picture(self) -> None:
        text = expanded().explain()
        covered = text.split("Where an overlay covers the picture below:\n")[1]
        covered = covered.split("Elements, by line and column:")[0]
        self.assertEqual(covered, COVERED)

    def test_draws(self) -> None:
        lowerings, count, digest = DRAWS
        pdk = pdks.load(PDK)
        p = params()
        layout = Layout(resistor_preamp(p, pdk), pdk)
        counted = mock.patch(
            "ic.ledare.layout.routing.pictures.expansion.lower",
            wraps=lowering.lower,
        )
        with counted as lower:
            result = draw_resistor_preamp(p, layout)
        self.assertEqual(lower.call_count, lowerings)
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
            GAPS,
        )

    def test_states_its_technique(self) -> None:
        # expand checks it against the picture: the outputs' and the inputs'
        # columns stand beside the quad, and only vss's and the tail's over it.
        self.assertEqual([str(v) for v in expanded().techniques], [TECHNIQUE])

    def test_finish_checks_the_quad_kept_clear(self) -> None:
        # Metal of ibias drawn over the quad after the picture.
        pdk = pdks.load(PDK)
        p = params()
        layout = Layout(resistor_preamp(p, pdk), pdk)
        draw_resistor_preamp(p, layout)
        native = layout.native_rows
        assert native is not None
        rows = {row.declaration.name: row for row in native.rows}
        quad = rows["quad1"].active
        layout.cell.add(
            "m3", Rect(quad.x0 + 1000, quad.y0, quad.x0 + 1300, quad.y1), "ibias"
        )
        with self.assertRaisesRegex(LayoutError, re.escape("clear(")):
            layout.finish()

    def test_reversed_names_draw_the_same(self) -> None:
        # The lowering draws the picture's graph the same whatever its
        # objects are called (ic/ledare/layout/routing/renaming.py), with
        # the technique that the layout states.
        layout, native = placed()
        expansion = expand(
            routing(),
            native,
            name="resistor_preamp",
            symmetry=SYMMETRY,
            techniques=TECHNIQUES,
        )
        first, renamed = fingerprints(placed, drawn(layout, expansion, native))
        self.assertEqual(renamed, first)

    def test_relabelled_columns_and_lines_draw_the_same(self) -> None:
        # The pictures' columns and lines relabelled so that their names
        # sort the other way round, in ROUTING and COLUMNS alike, the
        # declarations' with them, draw the same layout
        # (ic/ledare/layout/routing/renaming.py).
        def draws(texts: Sequence[str], symmetry: Sequence[Symmetry]) -> str:
            layout, native = placed()
            below, top = texts
            expansion = expand(
                overlay(parse(below), parse(top)),
                native,
                name="resistor_preamp",
                symmetry=symmetry,
                techniques=TECHNIQUES,
            )
            draw(layout, expansion, native)
            return layout.cell.fingerprint()

        texts = [ROUTING, COLUMNS]
        first, relabelled = relabelled_fingerprints(
            draws, texts, SYMMETRY, relabelling(*texts)
        )
        self.assertEqual(relabelled, first)

    def test_accepted_edits_keep_the_routing(self) -> None:
        _, native = placed()

        def expanded(picture: Picture, symmetry: Sequence[Symmetry]) -> Expansion:
            return expand(picture, native, name="resistor_preamp", symmetry=symmetry)

        assert_edits_keep_routing(
            self,
            resistor_preamp_layout,
            [(Composition(("ROUTING",), "COLUMNS"), routing())],
            expanded,
            symmetry=SYMMETRY,
            expected=EDITS,
        )


if __name__ == "__main__":
    unittest.main()
