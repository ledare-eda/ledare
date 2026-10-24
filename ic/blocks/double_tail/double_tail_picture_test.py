"""The drawn double tail is kept formatted, symmetric but for its crossing,
drawable, and keeps its routing through every edit that the edit tools
accept, on both PDKs.

It doesn't draw exactly what the authored construction draws: the picture's
generated orders differ from the authored ones in a few places, and separate
their items only on the layers where they face, so on GF180MCU its cell is
0.4 um narrower, and on SKY130 some tracks land tens of nanometres apart (see
proposals/routing_pictures.md).
The DRC/LVS check covers both PDKs and both feedback alternatives.
"""

import textwrap
import unittest
from collections.abc import Sequence
from pathlib import Path

from python.runfiles import runfiles

from ic.blocks.double_tail import double_tail_picture
from ic.blocks.double_tail.double_tail import double_tail
from ic.blocks.double_tail.double_tail_authored_layout import (
    draw_double_tail,
    place_double_tail,
)
from ic.blocks.double_tail.double_tail_pb2 import DoubleTailParams
from ic.blocks.double_tail.double_tail_picture import (
    FEEDBACK,
    FEEDBACK_DIRECT,
    INPUT,
    LATCH,
    SYMMETRY,
    draw_double_tail_picture,
    routing,
)
from ic.ledare import parameters
from ic.ledare.layout.layout import Layout, NativeRows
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


def params(name: str) -> DoubleTailParams:
    files = runfiles.Create()
    assert files is not None
    path = files.Rlocation(f"_main/ic/blocks/double_tail/params/{name}.textproto")
    assert path is not None
    return parameters.parse(Path(path).read_text(), DoubleTailParams)


# How many edits the tools accept on each picture, and what they do. A line
# inserted at 3, 7 or 8 of the latch adds an order between two columns that
# then face each other, which the orders before imply only where a column
# stands at its ends.
# A move in one stage moves or passes a column that another picture names
# or draws in on its lines, but for 15 of the input stage's, which move a
# column off its image. The balanced crossing's turns T (41) and U (73),
# moved alone, keep the routing but leave their images; its other moves,
# and the direct crossing's, pass the latch's columns on its lines. Made in
# all three pictures alike, every move or swap that each accepts moves a
# column off its image under mirror_x, and four swaps put the balanced
# crossing's bends on the latch's metal, which overlay() refuses.
# Inserted or deleted in one picture, most lines and columns move it against
# another. Made alike in each picture where they fall, the symmetry check
# finds otherwise after 64 of them: columns inserted or deleted between two
# named columns on one side of the axis, which move the named pairs outside
# them and not those inside, so that their centres disagree.
# The swap of 13 with 16 in all three pictures alike changes the routing,
# with either feedback, as the picture says it would: one of the two columns
# then stands behind the other, and reaches latch_p's row only through their
# order on m3, which keeps its pads on other layers unordered against the
# row, so its order with the row on every layer is lost.
EDITS = """
LATCH + INPUT under FEEDBACK
  LATCH: 13 same, 77 misaligned
    moves and swaps: 20 misaligned
    tolerated: insert_lines 3: wire.V.vdd_top-vdd_bottom left of wire.K.vdd_top+1-latch_p+4
    tolerated: insert_lines 7: wire.O.latch_p+1-high left of wire.K.vdd_top+1-latch_p+5
    tolerated: insert_lines 8: wire.O.latch_p+1-high left of wire.Q.latch_p+1-high
  INPUT: 10 same, 102 misaligned
    moves and swaps: 15 symmetry, 23 misaligned
    symmetry: move_column 48>(23 24 45-47 50 51) 66>(64 65 68-70 91 92), swap_columns 37>48
  FEEDBACK: 1 same, 182 misaligned
    moves and swaps: 46 symmetry, 114 misaligned
    symmetry: move_column 41>(18 20-40 43) 73>(72 75-95 97)
  all alike: 4 same, 64 symmetry
    moves and swaps: 25 symmetry, 4 misaligned, 1 changed
    symmetry: insert_columns 14-46 80-87 91-101, delete_columns 14 15 18 20 21 34 80 93 94 96 99 100, move_column 13>(15) 16>(15 18) 19>(18 21) 95>(94 97) 98>(97 100) 101>(100 103), swap_columns 27>32 32>37 37>41 37>48 45>46 45>48 48>49 65>66 66>69 68>69 73>77 77>82 82>87 98>101
    changed: swap_columns 13>16 (orders lost 1, gained 0)
LATCH + INPUT under FEEDBACK_DIRECT
  LATCH: 13 same, 77 misaligned
    moves and swaps: 20 misaligned
    tolerated: insert_lines 3: wire.V.vdd_top-vdd_bottom left of wire.K.vdd_top+1-latch_p+4
    tolerated: insert_lines 7: wire.O.latch_p+1-low left of wire.K.vdd_top+1-latch_p+5
    tolerated: insert_lines 8: wire.O.latch_p+1-low left of wire.Q.latch_p+1-high
  INPUT: 10 same, 102 misaligned
    moves and swaps: 15 symmetry, 23 misaligned
    symmetry: move_column 48>(23 24 45-47 50 51) 66>(64 65 68-70 91 92), swap_columns 37>48
  FEEDBACK_DIRECT: 1 same, 184 misaligned
    moves and swaps: 218 misaligned
  all alike: 4 same, 64 symmetry
    moves and swaps: 25 symmetry, 1 changed
    symmetry: insert_columns 14-46 80-87 91-101, delete_columns 14 15 18 20 21 34 80 93 94 96 99 100, move_column 13>(15) 16>(15 18) 19>(18 21) 95>(94 97) 98>(97 100) 101>(100 103), swap_columns 27>32 32>37 37>43 37>48 45>46 45>48 48>49 65>66 66>69 68>69 71>77 77>82 82>87 98>101
    changed: swap_columns 13>16 (orders lost 1, gained 0)
"""


class DoubleTailPictureTest(unittest.TestCase):
    def test_pictures_are_kept_formatted(self) -> None:
        for text, horizontal in (
            (LATCH, "m2"),
            (INPUT, "m2"),
            (FEEDBACK, "m4"),
            (FEEDBACK_DIRECT, "m4"),
        ):
            source = textwrap.dedent(text).strip("\n") + "\n"
            self.assertEqual(parse(text, horizontal=horizontal).formatted(), source)

    def asymmetric(self, crossing: str | None) -> set[str]:
        pdk = pdks.load("gf180mcuD")
        layout = Layout(double_tail(params(pdk.name), pdk), pdk)
        picture = parse(stack(LATCH, INPUT))
        if crossing is not None:
            picture = overlay(picture, parse(crossing, horizontal="m4"))
        expansion = expand(
            picture, place_double_tail(layout), name="dt", symmetry=[SYMMETRY]
        )
        return {problem.split()[0] for problem in expansion.asymmetric}

    def test_only_the_crossing_is_asymmetric(self) -> None:
        # The stages mirror. The crossing turns at T with a corner and at U
        # with a tee, and stacks m4 on N's via on high but on P's on low; each
        # pair is reported at its left element. The overlay's T is F+22 by
        # name, as only the stack's header names columns.
        self.assertEqual(self.asymmetric(None), set())
        self.assertEqual(
            self.asymmetric(FEEDBACK),
            {"bend.F+22.high", "via.N.high", "bend.F+22.low", "via.N.low"},
        )
        # The direct crossing also lands on O's trunk on low and Q's on high.
        self.assertEqual(
            self.asymmetric(FEEDBACK_DIRECT),
            {"via.N.high", "via.Q.high", "via.O.low", "via.N.low"},
        )

    def test_explain_draws_the_crossing_under_the_latch(self) -> None:
        # The crossing's lines under high, the line between and low, and its
        # turns' names under the header; then where its m4 passes over the
        # latch's gate accesses and their labels, which still access.
        pdk = pdks.load("gf180mcuD")
        layout = Layout(double_tail(params(pdk.name), pdk), pdk)
        expansion = expand(
            routing("balanced"),
            place_double_tail(layout),
            name="double_tail",
            symmetry=[SYMMETRY],
        )
        text = expansion.explain()
        rows = [
            " 8  high        ║  ║                             •━━•               •━━•"
            "                             ║  ║",
            "m4  high           •┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┓    •┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅"
            "┳┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅•",
            " 9              ║  ║                             ║                     ║"
            "                             ║  ║",
            "m4                 ║                        ┇                               ┇"
            "                        ║",
            "10  low         ║  ║                  outn.g↑ •━━•                     •━━•"
            " outp.g↑                  ║  ║",
            "m4  low            •┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┻┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅•"
            "    ┗┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅•",
            "11              ║  ║@ •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━• fn.g↑   fp.g↑ "
            "•━━━━━━━━━━━━━━━━━━━━━━━━━━━━━• @║  ║",
        ]
        self.assertIn("\n".join(rows), text)
        self.assertIn(
            "\nm4                                          T"
            "                               U\n 1  vdd_top",
            text,
        )
        self.assertIn(
            "\nWhere an overlay covers the picture below:\n"
            "  L8C47–49  an m4 run passes over an m2 run and a via, without "
            "connecting\n"
            "  L8C65–68  an m4 run passes over a via, an m2 run and a via, without "
            "connecting\n"
            "  L10C35–41  an m4 run and an m4 bend pass over outn.g↑, without "
            "connecting\n"
            "  L10C43–46  an m4 run passes over a via, an m2 run and a via, without "
            "connecting\n"
            "  L10C73–79  an m4 bend and an m4 run pass over outp.g↑, without "
            "connecting\n"
            "Elements, by line and column:\n",
            text,
        )
        for access in ("L10C35  outn.g↑: access", "L10C73  outp.g↑: access"):
            self.assertIn(access, text)

    def test_both_alternatives_draw_on_both_pdks(self) -> None:
        # The orders draw() completes from the lowering's proof, by PDK and
        # alternative, all in one pass, with their mirror images: the clkb
        # gate accesses, and the risers K and L that land on them, against
        # the lifts to high on N and P, the tracks they leave and the columns
        # N and P, which stand nearer the latch_n gates that they rise from
        # than a wire of their own minimum area since the pads of the vias
        # that a run joins may overlap; the m4 vias on O and Q, at high and
        # low, beside the turns at T; and on sky130A the latch's output
        # collectors below its fn and fp gates' accesses, on m1, which their
        # orders against the latch_n row no longer prove apart: on the row's
        # own layers, it keeps their m1 m1's spacing from it, not m3's. On
        # sky130A, where the rows leave no room for N's top below the clkb
        # access and K, draw turns those orders by line, which contradicted
        # the rows' gaps, to the order left to right that the picture draws
        # them in too.
        up, beside = "bottom_to_top", "left_to_right"
        access = "latch_p.clkb.gate.access.via"
        access2 = "latch_p.clkb.gate.access.2.via"
        k, l = "wire.K.vdd_top+1-latch_p+4", "wire.L.vdd_top+1-latch_p+4"
        n, p = "wire.N.high-low", "wire.P.high-low"
        turn = [
            (beside, ("via.O.high", "wire.F+22.high-low")),
            (beside, ("wire.L+2.high-low", "via.Q.high")),
            (beside, ("via.O.low", "wire.F+22.high-low")),
            (beside, ("wire.L+2.high-low", "via.Q.low")),
        ]
        gates = [
            (up, ("latch_n.outp.sd.collect.via1", "latch_n.fn.gate.access.via")),
            (up, ("latch_n.outn.sd.collect.via0", "latch_n.fp.gate.access.via")),
        ]
        above = [
            (up, ("via.N.high", access)),
            (up, ("wire.high.N-N+3", access)),
            (up, (n, access)),
            (up, ("via.P.high", access2)),
            (up, ("wire.high.N+19-P", access2)),
            (up, (p, access2)),
            turn[0],
            (up, ("via.N.high", k)),
            (up, ("via.P.high", l)),
            *turn[1:],
            (up, (n, k)),
            (up, (p, l)),
        ]
        aside = [
            *gates,
            (beside, (access, "via.N.high")),
            (up, ("via.N.low", access)),
            (beside, (access, n)),
            (beside, ("via.P.high", access2)),
            (up, ("via.P.low", access2)),
            (beside, (p, access2)),
            turn[0],
            (beside, (k, "via.N.high")),
            (beside, ("via.P.high", l)),
            *turn[1:3],
            (up, ("via.N.low", k)),
            (up, ("via.P.low", l)),
            turn[3],
            (beside, (k, n)),
            (beside, (p, l)),
        ]
        completed = {
            ("gf180mcuD", "balanced"): above,
            ("gf180mcuD", "direct"): [o for o in above if o not in turn],
            ("sky130A", "balanced"): aside,
            ("sky130A", "direct"): [o for o in aside if o not in turn],
        }
        for (pdk_name, feedback), orders in completed.items():
            with self.subTest(pdk=pdk_name, feedback=feedback):
                pdk = pdks.load(pdk_name)
                layout = Layout(double_tail(params(pdk_name), pdk), pdk)
                drawn = draw_double_tail_picture(
                    params(pdk_name),
                    layout,
                    feedback="balanced" if feedback == "balanced" else "direct",
                )
                self.assertEqual(
                    [(o.direction, o.items) for o in drawn.completed], orders
                )
                self.assertEqual(
                    {p.net for p in layout.cell.pins},
                    {"inp", "inn", "outp", "outn", "clk", "clkb", "vdd", "vss"},
                )

    def test_accepted_edits_keep_the_routing(self) -> None:
        # An edit to one of the stacked stages or to a crossing alone may
        # move it against the others, which stack(), overlay() or expand()
        # then refuses.
        for pdk_name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk_name):
                self.edits_keep_the_routing(pdk_name)

    def edits_keep_the_routing(self, pdk_name: str) -> None:
        pdk = pdks.load(pdk_name)
        layout = Layout(double_tail(params(pdk.name), pdk), pdk)
        native = place_double_tail(layout)

        def expanded(picture: Picture, symmetry: Sequence[Symmetry]) -> Expansion:
            return expand(picture, native, name="double_tail", symmetry=symmetry)

        stages = ("LATCH", "INPUT")
        assert_edits_keep_routing(
            self,
            double_tail_picture,
            [
                (Composition(stages, "FEEDBACK"), routing("balanced")),
                (Composition(stages, "FEEDBACK_DIRECT"), routing("direct")),
            ],
            expanded,
            symmetry=[SYMMETRY],
            expected=EDITS,
        )

    def test_reversed_names_draw_the_same(self) -> None:
        # The lowering draws the graphs of both pictures and of the authored
        # layout the same whatever their objects are called
        # (ic/ledare/layout/routing/renaming.py).
        for pdk_name in ("gf180mcuD", "sky130A"):
            pdk = pdks.load(pdk_name)
            p = params(pdk_name)

            def placed() -> tuple[Layout, NativeRows]:
                layout = Layout(double_tail(p, pdk), pdk)
                return layout, place_double_tail(layout)

            graphs = {}
            for feedback in ("balanced", "direct"):
                layout, native = placed()
                expansion = expand(
                    routing(feedback), native, name="double_tail", symmetry=[SYMMETRY]
                )
                graphs[feedback] = drawn(layout, expansion, native)
            authored = draw_double_tail(p, Layout(double_tail(p, pdk), pdk))
            graphs["authored"] = authored.routing.graph()
            for name, graph in graphs.items():
                with self.subTest(pdk=pdk_name, layout=name):
                    first, renamed = fingerprints(placed, graph)
                    self.assertEqual(renamed, first)

    def test_relabelled_columns_and_lines_draw_the_same(self) -> None:
        # Both pictures' columns and lines relabelled so that their names
        # sort the other way round, in the stacked stages and the crossing
        # over them alike, draw the same layouts
        # (ic/ledare/layout/routing/renaming.py).
        for pdk_name in ("gf180mcuD", "sky130A"):
            pdk = pdks.load(pdk_name)
            p = params(pdk_name)

            def draws(texts: Sequence[str], symmetry: Sequence[Symmetry]) -> str:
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

            for feedback, crossing in (
                ("balanced", FEEDBACK),
                ("direct", FEEDBACK_DIRECT),
            ):
                with self.subTest(pdk=pdk_name, feedback=feedback):
                    texts = [LATCH, INPUT, crossing]
                    first, relabelled = relabelled_fingerprints(
                        draws, texts, [SYMMETRY], relabelling(*texts)
                    )
                    self.assertEqual(relabelled, first)


if __name__ == "__main__":
    unittest.main()
