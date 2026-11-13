"""Ledare's pictures, routing and lowering on the resistor-load
preamplifier's picture, its layout
(ic/blocks/resistor_preamp/resistor_preamp_layout.py): its rows, a row of
resistors among them, its symmetry check's report, what explain shows of
the overlays, the gaps that draw() derives and the orders that it
completes, the quad kept clear, which expand and finish check, that names
move nothing, and that it keeps its routing through every edit that the
edit tools accept.

The block's own layout tests are in
ic/blocks/resistor_preamp/resistor_preamp_layout_test.py.
"""

import re
import unittest
from collections.abc import Mapping, Sequence
from unittest import mock

from ic.blocks.resistor_preamp import (
    resistor_preamp_layout,
    resistor_preamp_parameters,
)
from ic.blocks.resistor_preamp.resistor_preamp import resistor_preamp
from ic.blocks.resistor_preamp.resistor_preamp_layout import (
    COLUMNS,
    HEADS,
    ROUTING,
    SYMMETRY,
    draw_resistor_preamp,
    place_resistor_preamp,
    routing,
    techniques,
)
from ic.blocks.resistor_preamp.resistor_preamp_pb2 import ResistorPreampParameters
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
        techniques=techniques(params()),
    )


# What explain lists of where COLUMNS covers ROUTING: ibias's column on the
# axis over the via of the track that collects the replica's sources, the
# track of the reference's sources, the stub that joins the reference's
# drain to that via, and the drain's label; and of where HEADS covers both:
# vdd's m2 joints over the labels of the loads' upper terminals, which
# stand between their landings.
COVERED = (
    "  L46–49C111  an m3 run passes over a via, an m2 run, an m1 run and ref.sd, "
    "without connecting\n"
    "  L3C102–105  an m2 run passes over R1.a, without connecting\n"
    "  L3C117–120  an m2 run passes over R2.a, without connecting\n"
)

# How many orders draw()'s one lowering takes of those that the picture
# leaves out, and their digest, which the failure lists to re-pin: each
# pair of drawn objects that the differences prove apart on no side, a
# row's own objects among them, with any relation that keeps them apart, by
# the IR's rule (decisions/authored_routing.md, "A picture's layout
# completes its orders in the lowering's solve, ..."), on the rows where the
# solve puts their gaps (GAPS): 40. Eight, which the picture's rule, the
# relations that the picture draws, took too, at the inputs' and the
# outputs' crossings, each a via on a track and a run beside it, diagonal
# neighbours on m2, which the solve orders left to right; and 32 of pairs
# that that rule related not, by line, 30 of them against the rows' own
# objects.
DRAWS = (40, "24fe3c7ef78aa897")

# The gaps between the rows' envelopes, top to bottom, where draw() derives
# them: between the loads and the top tap, the outputs' and the inputs'
# crossings, eight tracks; above each quad row its outputs' two tracks and
# its sources' between them; below each its two inputs' tracks; between
# the lower tap and the replica, its gates' track; between the replica and
# the reference, the replica's drains', its sources' and the reference's
# sources' tracks; and below the reference, each gap with one track or one
# access. Since the one solve decides the gaps with the vias' cuts, each
# the least at which the second cuts fit, most of them narrower than the
# steps of the room that the passes before it widened by.
GAPS = (3410, 1760, 620, 1760, 620, 95, 1000, 95, 500, 205, 205, 500)

STATED = [
    'clear("quad1", "mid", "quad2"): holds: the brackets of quad1, mid and '
    "quad2 and the lines between them, L28–38C46–176, hold the metal of inn, inp, "
    "outn, outp, tail and vss only, the rows' devices' terminals and bulks and "
    "their taps' nets",
    'width("vdd", 300): holds: vdd\'s wires on each layer from m2 up (m2, m3) '
    "0.3 um wide, with arrays of cuts where they meet at a via",
]

# How many edits the tools accept on each picture, and what they do.
# Sparse overlay headers let base-only edits outside their drawing reach
# the symmetry check. The two changed swaps are the same as in all alike.
EDITS = """
ROUTING under COLUMNS under HEADS
  ROUTING: 47 same, 84 symmetry, 93 misaligned
    moves and swaps: 85 symmetry, 2 misaligned, 2 changed
    symmetry: insert_columns 124 139-151 162-205, delete_columns 139-142 144 145 147 175 188-192 194-198, insert_lines 10 11 14 15 17 18 21 22, move_column 17>(12-16 19-22) 23>(12-16 25-28) 29>(25-28 31-34) 35>(31-34 37-40) 41>(43 44) 48>(47 50) 79>(77 78 81-84) 143>(139-142 145 146) 174>(173 176) 181>(180) 187>(183-186 189-192) 193>(189-192 195-198) 199>(195-198) 205>(201-204), swap_columns 17>23 23>29 29>35 67>93 129>155 187>193 193>199 199>205
    changed: swap_columns 35>41 181>187 (orders lost 3, gained 3)
    tolerated: insert_lines 8: wire.U.top-loads+6 left of wire.M.loads+4-o2
    tolerated: insert_lines 32: wire.U.upper-mid left of wire.J.quad1+3-quad2+2
    tolerated: insert_lines 40: wire.E.quad1+2-quad2+4 left of wire.F.quad2+2-bottom
    tolerated: insert_lines 52: wire.B.mid+2-bias+2 left of wire.U.bias-tails
  COLUMNS: 1 same, 218 misaligned
    moves and swaps: 102 misaligned
  HEADS: 1 same, 225 misaligned
    moves and swaps: 121 misaligned
  all alike: 18 same, 75 symmetry
    moves and swaps: 87 symmetry, 2 changed
    symmetry: insert_columns 18-61 75-87, delete_columns 24-28 30-34 47 75 77 78 80-83, move_column 17>(12-16 19-22) 23>(12-16 25-28) 29>(25-28 31-34) 35>(31-34 37-40) 41>(43 44) 48>(47 50) 79>(77 78 81-84) 143>(139-142 145 146) 174>(173 176) 181>(180) 187>(183-186 189-192) 193>(189-192 195-198) 199>(195-198) 205>(201-204), swap_columns 17>23 23>29 29>35 67>93 108>111 111>114 129>155 187>193 193>199 199>205
    changed: swap_columns 35>41 181>187 (orders lost 3, gained 3)
"""


class ResistorPreampPictureTest(unittest.TestCase):
    maxDiff = None

    def test_drawn_on_native_rows(self) -> None:
        # Native rows, the loads a row of resistors among them, with a dummy
        # at each end of each row of transistors, and authored routing: the
        # native placement draws none of the routing's layers.
        drawn_ = resistor_preamp_layout.resistor_preamp_layout.draw(
            params(), pdks.load(PDK)
        )
        native = drawn_.native_rows
        assert native is not None
        self.assertEqual(native.strips, {"R1": 3, "R2": 3})
        self.assertFalse(
            any(s.layer in ("m2", "m3", "via1", "via2") for s in native.shapes)
        )

    def test_symmetric(self) -> None:
        # The crossings are their own images turned half a turn, which the
        # half turns pair, and everything else mirrors.
        self.assertEqual(expanded().asymmetric, ())

    def test_explain_shows_the_overlays_over_the_picture(self) -> None:
        text = expanded().explain()
        covered = text.split("Where an overlay covers the picture below:\n")[1]
        covered = covered.split("Elements, by line and column:")[0]
        self.assertEqual(covered, COVERED)

    def test_draws(self) -> None:
        count, digest = DRAWS
        pdk = pdks.load(PDK)
        p = params()
        layout = Layout(resistor_preamp(p, pdk), pdk)
        # As the block's layout draws it, with the nets that keep single
        # cuts stated.
        layout.state(*parameters_single_cuts(p))
        counted = mock.patch(
            "ic.ledare.layout.routing.pictures.expansion.lower",
            wraps=lowering.lower,
        )
        with counted as lower:
            result = draw_resistor_preamp(p, layout)
        # The solve, whose first term counts the connections by one cut,
        # keeps no via at one cut's room but those that the parameters
        # state, the wider loads' supply vias two cuts too.
        self.assertEqual(layout._cuts_kept, {})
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
            GAPS,
        )

    def test_states_its_techniques(self) -> None:
        # expand checks them against the picture: the outputs' and the
        # inputs' columns stand beside the quad, and only vss's and the
        # tail's over it; and vdd is drawn from m2 up, its run over the
        # loads and its straps, as wide as the parameters state.
        self.assertEqual([str(v) for v in expanded().techniques], STATED)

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
            techniques=techniques(params()),
        )
        first, renamed = fingerprints(placed, drawn(layout, expansion, native))
        self.assertEqual(renamed, first)

    def test_relabelled_columns_and_lines_draw_the_same(self) -> None:
        # The pictures' columns and lines relabelled so that their names
        # sort the other way round, in ROUTING, COLUMNS and HEADS alike, the
        # declarations' with them, draw the same layout
        # (ic/ledare/layout/routing/renaming.py).
        def draws(
            texts: Sequence[str],
            symmetry: Sequence[Symmetry],
            names: Mapping[str, str],
        ) -> str:
            layout, native = placed()
            below, columns, heads = texts
            expansion = expand(
                overlay(overlay(parse(below), parse(columns)), parse(heads)),
                native,
                name="resistor_preamp",
                symmetry=symmetry,
                techniques=techniques(params()),
            )
            draw(layout, expansion, native)
            return layout.cell.fingerprint()

        texts = [ROUTING, COLUMNS, HEADS]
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
            [(Composition(("ROUTING",), ("COLUMNS", "HEADS")), routing())],
            expanded,
            symmetry=SYMMETRY,
            expected=EDITS,
        )


if __name__ == "__main__":
    unittest.main()
