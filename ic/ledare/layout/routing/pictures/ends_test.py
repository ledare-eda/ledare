"""Runs that end at nothing (◦): read and kept, held where their
images are under a symmetry declaration or refused, noted by explain,
lowered as near their images as the orders allow, and kept by the edit
tools."""

from __future__ import annotations

import re
import unittest
from collections.abc import Sequence

from ic.ledare import units
from ic.ledare.layout.layout import Layout, NativeRows, row, tap
from ic.ledare.layout.routing.pictures import (
    Expansion,
    Picture,
    PictureError,
    Symmetry,
    draw,
    expand,
    half_turn,
    mirror_x,
    overlay,
    parse,
)
from ic.ledare.layout.routing.pictures.crossing_cases import CASES
from ic.ledare.layout.routing.pictures.editing import (
    delete_columns,
    delete_lines,
    insert_columns,
    insert_lines,
    move_column,
)
from ic.ledare.layout.routing.pictures.expansion import ends_unheld
from ic.ledare.layout.routing.pictures.sources import Source
from ic.ledare.layout.routing.pictures.testing import Composition, edit_outcomes
from ic.ledare.pdk import pdk as pdks
from ic.ledare.schematic.intents import Symmetric
from ic.ledare.schematic.schematic import Block, Netlist, ground, inp, out

_PDKS = ("gf180mcuD", "sky130A")

WRITTEN = """
x   *---.   .---*
    |           |
    .           *
                |
                .
"""

KEPT = """
x   •━━━◦   ◦━━━•
    ║           ║
    ◦           •
                ║
                ◦
"""

# The inputs leave their gates' vias on m2 towards the axis, each ending at
# nothing where the other's end is mirrored: the two reach towards each
# other until the order between them stops them.
REACH = """
                  A                 B
           ina.g↑ •━━━━━━◦   ◦━━━━━━• inb.g↑
pair    [  vss.sd↓ @vss                     ]  # M1 | M2
ground  [─────────────── vss ───────────────]
"""

MIRROR = mirror_x(ina="inb", A="B")


class ParseTest(unittest.TestCase):
    def assert_error(self, text: str, message: str) -> None:
        with self.assertRaisesRegex(PictureError, message):
            parse(text)

    def test_an_end_is_kept_as_a_hollow_dot_turned_by_its_run(self) -> None:
        written, kept = parse(WRITTEN), parse(KEPT)
        self.assertEqual(written.formatted(), KEPT.lstrip("\n"))
        self.assertEqual(kept.formatted(), KEPT.lstrip("\n"))
        # The way each run goes out at its end.
        expected = {(0, 8): "r", (0, 12): "l", (2, 4): "d", (4, 16): "d"}
        for picture in (written, kept):
            self.assertEqual(picture.ends, expected)
            for cell, way in expected.items():
                (run,) = list(picture.runs_at(cell))
                self.assertEqual(cell, run.last if way in "rd" else run.first)
                self.assertIsNone(run.end if way in "rd" else run.start)
        # Upwards, too.
        self.assertEqual(parse("x .\n  |\n  *").ends, {(0, 2): "u"})
        self.assertEqual(parse("x ◦\n  ║\n  •").formatted(), "x ◦\n  ║\n  •\n")

    def test_an_end_is_the_last_cell_of_the_one_run_it_touches(self) -> None:
        self.assert_error("x  .", r"an end, \., ends no run")
        self.assert_error("x  ◦", "◦ ends no run")
        self.assert_error("x *--.--*", r"an end, \., is in the middle of a run")
        self.assert_error("x •━━◦━━•", "◦ is in the middle of a run")
        # Ends side by side make one run, whichever is read first.
        self.assert_error("x •━━━◦◦━━━•", "column 7: ◦ is in the middle of a run")
        # A run hidden under a column goes on past it.
        self.assert_error("x •━◦║━•", "◦ is in the middle of a run")
        self.assert_error(
            "x •━━◦\n     ║\n     •", "◦ touches the ends of two runs: it ends one"
        )

    def test_an_end_stands_apart(self) -> None:
        for text in ("x •━━◦•━━•", "x •━━◦\n     •"):
            with self.subTest(text):
                self.assert_error(text, "◦ touches a via or a bend")
        for text in ("x •━━◦ y.sd↑", "x •━━◦y.sd↑"):
            with self.subTest(text):
                self.assert_error(text, "◦ touches a label")
        self.assert_error("x y.sd↑\n  ◦\n  ║\n  •", "◦ touches a label")
        # It ends a stub that leaves a via or a bend, not a label's track.
        self.assert_error("x y.sd↑ ━━━◦", "◦ ends a run that leaves no via or bend")
        self.assert_error("x ◦━━━━◦", "leaves no via or bend")

    def test_an_end_shows_and_its_run_shows_its_layer(self) -> None:
        self.assert_error(
            "x   ║\n  •━━━━•\n  •━◦\n  •━━━━•\n    ║", "a run crosses an end; move one"
        )
        self.assert_error(
            "x •◦", "line 1, column 4: ◦ says no layer, and no other cell"
        )

    def test_an_overlay_keeps_its_ends_and_those_below(self) -> None:
        base = parse("x    •━━━━◦\n     ║\n")
        picture = overlay(base, parse("x            *-4-.", horizontal="m4"))
        self.assertEqual(picture.ends, {(0, 10): "r", (0, 17): "r"})
        with self.assertRaisesRegex(PictureError, "the overlay's via stands on an end"):
            overlay(base, parse("x         *-4-*", horizontal="m4"))
        with self.assertRaisesRegex(PictureError, "the overlay's run crosses an end"):
            overlay(
                parse("x    •\n     ║\n     ◦\n"),
                parse("x\n\n   *-4---*", horizontal="m4"),
            )
        with self.assertRaisesRegex(PictureError, "the overlay's end stands on metal"):
            overlay(
                parse("x    •━━━━━━━━━━•\n     ║          ║\n"),
                parse("x *-4.", horizontal="m4"),
            )

    def test_an_overlay_notes_an_end_that_it_covers(self) -> None:
        column = "x    •\n     ║\n     ◦\n"
        for (text, top), covered in {
            (column, "x\n\n  *-4@p"): [
                "L3C6  @p passes over an m3 run's end at nothing"
            ],
            ("x    •━━━━◦\n     ║\n", "x      *-4@pp"): [
                "L1C9–11  an m4 run and @pp pass over an m2 run and an m2 run's "
                "end at nothing"
            ],
            # A column that retraces one below, to its end, connects.
            (column, "x    *\n     |\n     |"): [],
        }.items():
            with self.subTest(top=top):
                base = parse(text)
                picture = overlay(base, parse(top, horizontal="m4"))
                self.assertEqual(
                    [str(place) for place in picture.overlays[0].covered],
                    [place + ", without connecting" for place in covered],
                )
                self.assertEqual(picture.ends, base.ends)


def _block(pdk: pdks.Pdk) -> Block:
    netlist = Netlist()
    device = pdk.device_class("core").nmos(w=units.um(4), l=units.um(1), fingers=2)
    netlist.add("M1", device, d="outa", g="ina", s="vss", b="vss")
    netlist.add("M2", device, d="outb", g="inb", s="vss", b="vss")
    netlist.add_intents(Symmetric(("M1", "M2")))
    return netlist.build(
        "image_ends",
        [inp("ina"), inp("inb"), out("outa"), out("outb"), ground("vss")],
    )


def _placed(pdk_name: str) -> tuple[Layout, NativeRows]:
    pdk = pdks.load(pdk_name)
    layout = Layout(_block(pdk), pdk)
    rows = (row("M1 | M2", name="pair", sd="down"), tap("vss", name="ground"))
    return layout, layout.place_rows(*rows, gaps=[2000])


def _expanded(
    pdk_name: str, text: str, symmetry: Sequence[Symmetry] = (MIRROR,)
) -> tuple[Layout, NativeRows, Expansion]:
    layout, native = _placed(pdk_name)
    return layout, native, expand(parse(text), native, name="ends", symmetry=symmetry)


class ExpandTest(unittest.TestCase):
    def test_an_end_needs_an_image(self) -> None:
        with self.assertRaisesRegex(
            PictureError,
            re.escape(
                "line 1, column 26: ◦: a run ending at nothing needs a mirror "
                "image under a symmetry declaration, which holds it where its "
                "image is, or must end at something: a via, a bend, a label, a "
                "port or an arrow (none is declared)"
            ),
        ):
            _expanded("gf180mcuD", REACH, ())
        # Its image a column over, it has none.
        shifted = REACH.replace("◦   ◦━", "◦    ◦")
        with self.assertRaisesRegex(
            PictureError, r"◦: .* \(mirror_x 0: end\.A\+7\.L1 has no image\)"
        ):
            _expanded("gf180mcuD", shifted)

    def test_an_image_holds_an_end_only_ahead_of_it_along_its_run(self) -> None:
        # Columns that end at nothing under mirror_x, which keeps their y:
        # each is the other's image, but nothing would set their length.
        columns = """
                  A                 B
                  ◦                 ◦
                  ║                 ║
           ina.g↑ •                 • inb.g↑
pair    [  vss.sd↓ @vss                     ]  # M1 | M2
ground  [─────────────── vss ───────────────]
"""
        with self.assertRaisesRegex(
            PictureError,
            re.escape(
                "line 1, column 19: ◦: a run ending at nothing needs a mirror image "
                "under a symmetry declaration, which holds it where its image is, "
                "or must end at something: a via, a bend, a label, a port or an "
                "arrow (mirror_x 0: its image end.B.L1 (L1C37) doesn't hold it: "
                "mirror_x keeps y, along its column, and leaves its length to the "
                "lowering's tie-break)"
            ),
        ):
            _expanded("gf180mcuD", columns)
        # Stubs that point away from the axis: each image lies behind its
        # end, and drawing them together would shorten them.
        away = """
                  A                 B
         ◦━━━━━━━━• ina.g↑   inb.g↑ •━━━━━━━━◦
pair    [  vss.sd↓ @vss                     ]  # M1 | M2
ground  [─────────────── vss ───────────────]
"""
        with self.assertRaisesRegex(
            PictureError,
            re.escape(
                "line 1, column 10: ◦: its image end.B+9.L1 (L1C46) under mirror_x 0 "
                "lies behind it, where the lowering would draw it back towards its "
                "run's other end"
            ),
        ):
            _expanded("gf180mcuD", away)

    def test_an_end_pairs_with_its_image_and_explain_notes_it(self) -> None:
        _, _, expansion = _expanded("gf180mcuD", REACH)
        (correspondence,) = expansion.graph.correspondences
        self.assertIn(("end.A+7.L1", "end.A+11.L1"), correspondence.pairs)
        self.assertEqual(expansion.asymmetric, ())
        notes = dict(expansion.notes)
        self.assertEqual(
            notes[(0, 25)],
            "◦ end.A+7.L1: wire.L1.A-A+7 ends at nothing, held at the image of "
            "end.A+11.L1 (L1C30) under mirror_x 0",
        )
        reaching = [
            n.name for n in expansion.graph.nodes if getattr(n, "reaching", False)
        ]
        self.assertEqual(reaching, ["end.A+7.L1", "end.A+11.L1"])

    def test_an_end_is_drawn_unlike_a_bend(self) -> None:
        # The latch's four-track crossing under its mirror alone: the outer
        # tracks' stubs pair with the steps' bends, drawn unlike them, and
        # the middle tracks' stubs have no image, which the half turn gives.
        case = CASES["latch"]
        pdk = pdks.load("gf180mcuD")
        layout = Layout(case.block(pdk), pdk)
        with ends_unheld():
            expansion = expand(
                parse(case.picture(pdk.name)),
                case.place(layout),
                name="latch",
                symmetry=case.symmetry[:1],
            )
        unlike = [
            a
            for a in expansion.asymmetric
            if re.search(r"\bend\.\S+ is drawn unlike its image bend\.", a)
            or re.search(r"\bbend\.\S+ is drawn unlike its image end\.", a)
        ]
        self.assertEqual(len(unlike), 2, expansion.asymmetric)
        missing = [
            a for a in expansion.asymmetric if re.search(r"\bend\.\S+ has no", a)
        ]
        self.assertEqual(len(missing), 2, expansion.asymmetric)

    def test_a_declaration_without_rows_keeps_its_centre_across_them_free(
        self,
    ) -> None:
        # A half turn of lines between rows that no contacts are centred on:
        # the lowering keeps its centre in y where the pairs put it.
        _, _, expansion = _expanded(
            "gf180mcuD",
            REACH.replace("           ina", "upper      ina"),
            (MIRROR, half_turn(ina="inb", A="B", within=("upper", "upper"))),
        )
        turn = expansion.graph.correspondences[1]
        self.assertEqual((turn.transform, turn.free), ("half_turn", ("y",)))
        self.assertEqual(expansion.graph.correspondences[0].free, ())
        # `about` then places only its centre across the columns. (A
        # declaration over a row's lines keeps its contacts' centre, as the
        # mirror bank's do, which its golden pins.)
        about = ("pair.ina.g", "pair.inb.g")
        _, _, expansion = _expanded(
            "gf180mcuD",
            REACH.replace("           ina", "upper      ina"),
            (
                MIRROR,
                half_turn(ina="inb", A="B", within=("upper", "upper"), about=about),
            ),
        )
        turn = expansion.graph.correspondences[1]
        self.assertEqual(turn.free, ("y",))


class LowerTest(unittest.TestCase):
    def test_ends_reach_towards_their_images(self) -> None:
        # Each stub is the other's mirror image, as near it as the layout
        # draws two nets' m2 apart (`Tech.drawn_space`), across the axis. Named after a column C on the
        # axis, the right stub's end sorts after the left one's, which
        # turns the order in which a tie-break would take them: the pull
        # draws them together either way.
        named = REACH.replace("A                 B", "A        C        B")
        for pdk_name in _PDKS:
            for text, wires in (
                (REACH, ("wire.L1.A-A+7", "wire.L1.A+11-B")),
                (named, ("wire.L1.A-A+7", "wire.L1.C+2-B")),
            ):
                with self.subTest(pdk=pdk_name, right=wires[1]):
                    self.assert_reach(pdk_name, text, wires)

    def assert_reach(self, pdk_name: str, text: str, wires: tuple[str, str]) -> None:
        layout, native, expansion = _expanded(pdk_name, text)
        drawn = draw(layout, expansion, native)
        shapes = dict(drawn.lowered.shapes)
        left, right = shapes[wires[0]].rect, shapes[wires[1]].rect
        tech = layout.tech
        gap = right.x0 - left.x1
        self.assertGreaterEqual(gap, tech.drawn_space("m2"))
        self.assertLess(gap, tech.drawn_space("m2") + 2 * tech.grid)
        # About the axis, where the gates' vias are mirror images.
        at = {n: x for n, x, _ in drawn.lowered.points}
        self.assertEqual(
            left.x0 + right.x1,
            at["pair.ina.gate.access.via"] + at["pair.inb.gate.access.via"],
        )


def _sources(text: str) -> list[Source]:
    return [Source("REACH", text, "m2", "m3")]


class EditTest(unittest.TestCase):
    """The edit tools keep an end as its run's last cell."""

    def test_an_end_stays_its_runs_last_cell(self) -> None:
        kept = KEPT.lstrip("\n")
        # A line inserted before a column's end grows the column, not past
        # its end; one inserted above an end pointing up is blank there.
        self.assertEqual(
            insert_lines("x   •\n    ║\n    ◦\n", 3),
            "x   •\n    ║\n    ║\n    ◦\n",
        )
        beside = "y •━━━━━•\n        ║\nx   ◦   ║\n    ║   ║\n    •   •\n"
        self.assertEqual(
            insert_lines(beside, 3),
            "y •━━━━━•\n        ║\n        ║\nx   ◦   ║\n    ║   ║\n    •   •\n",
        )
        grown = insert_columns(kept, 7)
        self.assertEqual(
            parse(grown).ends, {(0, 9): "r", (0, 13): "l", (2, 4): "d", (4, 17): "d"}
        )
        with self.assertRaisesRegex(PictureError, "ends at nothing"):
            delete_columns(kept, 9)
        with self.assertRaisesRegex(PictureError, "ends at nothing|picture says"):
            delete_lines(kept, 3)

    def test_a_moved_column_takes_its_ends_and_keeps_its_runs(self) -> None:
        kept = KEPT.lstrip("\n")
        moved = move_column(kept, 17, 15)
        self.assertEqual(
            moved,
            "x   •━━━◦   ◦━•\n"
            "    ║         ║\n"
            "    ◦         •\n"
            "              ║\n"
            "              ◦\n",
        )
        self.assertEqual(
            parse(moved).ends, {(0, 8): "r", (0, 12): "l", (2, 4): "d", (4, 14): "d"}
        )

    def test_every_accepted_edit_keeps_the_routing(self) -> None:
        for pdk_name in _PDKS:
            _, native = _placed(pdk_name)

            def expanded(picture: Picture, symmetry: Sequence[Symmetry]) -> Expansion:
                return expand(picture, native, name="ends", symmetry=symmetry)

            outcomes = edit_outcomes(
                _sources(REACH), Composition(("REACH",)), expanded, [MIRROR]
            )
            with self.subTest(pdk=pdk_name):
                self.assertTrue(outcomes)
                wrong = [str(o) for o in outcomes if o.verdict in ("changed", "error")]
                self.assertEqual(wrong, [])


if __name__ == "__main__":
    unittest.main()
