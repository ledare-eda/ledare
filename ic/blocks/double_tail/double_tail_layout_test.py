"""The double tail's pictures are kept formatted, symmetric but for their
crossing, which is its own image turned half a turn, drawable on both PDKs,
and keep their routing through every edit that the edit tools accept; the
authored construction kept beside them places the same rows and draws
mirror images but for its crossing; and names move nothing in either."""

import textwrap
import unittest
from collections.abc import Sequence
from pathlib import Path

from python.runfiles import runfiles

from ic.blocks.double_tail import double_tail_layout
from ic.blocks.double_tail.double_tail import double_tail
from ic.blocks.double_tail.double_tail_layout import (
    FEEDBACK,
    INPUT,
    LATCH,
    SYMMETRY,
    draw_authored,
    draw_double_tail,
    place_double_tail,
    routing,
)
from ic.blocks.double_tail.double_tail_pb2 import DoubleTailParams
from ic.ledare import parameters
from ic.ledare.layout.layout import Layout, NativeRows
from ic.ledare.layout.routing.inspection import Frame, difference, inspect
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
# The swap of 13 with 16 in all three pictures alike changes the routing, as
# the picture says it would: one of the two columns then stands behind the
# other, and reaches latch_p's row only through their order on m3, which
# keeps its pads on other layers unordered against the row, so its order
# with the row on every layer is lost.
EDITS = """
LATCH + INPUT under FEEDBACK
  LATCH: 13 same, 77 misaligned
    moves and swaps: 18 misaligned
    tolerated: insert_lines 3: wire.V.vdd_top-vdd_bottom left of wire.K.vdd_top+1-latch_p+4
    tolerated: insert_lines 7: wire.O.latch_p+1-high left of wire.K.vdd_top+1-latch_p+5
    tolerated: insert_lines 8: wire.O.latch_p+1-high left of wire.Q.latch_p+1-high
  INPUT: 10 same, 102 misaligned
    moves and swaps: 15 symmetry, 23 misaligned
    symmetry: move_column 48>(23 24 45-47 50 51) 66>(64 65 68-70 91 92), swap_columns 37>48
  FEEDBACK: 1 same, 178 misaligned
    moves and swaps: 42 symmetry, 108 misaligned
    symmetry: move_column 40>(18 20-39) 74>(76-95 97)
  all alike: 4 same, 64 symmetry
    moves and swaps: 22 symmetry, 2 misaligned, 1 changed
    symmetry: insert_columns 14-46 80-87 91-101, delete_columns 14 15 18 20 21 34 80 93 94 96 99 100, move_column 13>(15) 16>(15 18) 19>(18 21) 95>(94 97) 98>(97 100) 101>(100 103), swap_columns 27>32 32>37 37>40 37>45 37>48 48>49 65>66 74>77 77>82 82>87 98>101
    changed: swap_columns 13>16 (orders lost 1, gained 0)
"""


class DoubleTailLayoutTest(unittest.TestCase):
    maxDiff = None

    def test_pictures_are_kept_formatted(self) -> None:
        for text, horizontal in ((LATCH, "m2"), (INPUT, "m2"), (FEEDBACK, "m4")):
            source = textwrap.dedent(text).strip("\n") + "\n"
            self.assertEqual(parse(text, horizontal=horizontal).formatted(), source)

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
        # row's own layers apart; and where the rows leave no room for N's top
        # below the clkb access and K, draw turns those orders by line, which
        # contradicted the rows' gaps, to the order left to right that the
        # picture draws them in too.
        up, beside = "bottom_to_top", "left_to_right"
        access = "latch_p.clkb.gate.access.via"
        access2 = "latch_p.clkb.gate.access.2.via"
        k, l = "wire.K.vdd_top+1-latch_p+4", "wire.L.vdd_top+1-latch_p+4"
        n, p = "wire.N.high-low", "wire.P.high-low"
        t, u = "wire.F+21.high-low", "wire.L+3.high-low"
        completed: dict[str, list[tuple[str, tuple[str, ...]]]] = {
            "gf180mcuD": [
                (up, ("via.N.high", access)),
                (up, ("wire.high.N-N+3", access)),
                (up, (n, access)),
                (up, ("via.P.high", access2)),
                (up, ("wire.high.N+19-P", access2)),
                (up, (p, access2)),
                (beside, ("via.O.high", t)),
                (up, ("via.N.high", k)),
                (up, ("via.P.high", l)),
                (beside, (u, "via.Q.high")),
                (beside, ("via.O.low", t)),
                (beside, (u, "via.Q.low")),
                (up, (n, k)),
                (up, (p, l)),
            ],
            "sky130A": [
                (up, ("latch_n.outp.sd.collect.via1", "latch_n.fn.gate.access.via")),
                (up, ("latch_n.outn.sd.collect.via0", "latch_n.fp.gate.access.via")),
                (beside, (access, "via.N.high")),
                (up, ("via.N.low", access)),
                (beside, (access, n)),
                (beside, ("via.P.high", access2)),
                (up, ("via.P.low", access2)),
                (beside, (p, access2)),
                (beside, ("via.O.high", t)),
                (beside, (k, "via.N.high")),
                (beside, ("via.P.high", l)),
                (beside, (u, "via.Q.high")),
                (beside, ("via.O.low", t)),
                (up, ("via.N.low", k)),
                (up, ("via.P.low", l)),
                (beside, (u, "via.Q.low")),
                (beside, (k, n)),
                (beside, (p, l)),
            ],
        }
        for pdk_name, orders in completed.items():
            with self.subTest(pdk=pdk_name):
                pdk = pdks.load(pdk_name)
                layout = Layout(double_tail(params(pdk_name), pdk), pdk)
                result = draw_double_tail(params(pdk_name), layout)
                self.assertEqual(
                    [(o.direction, o.items) for o in result.completed], orders
                )
                self.assertEqual(
                    {p.net for p in layout.cell.pins},
                    {"inp", "inn", "outp", "outn", "clk", "clkb", "vdd", "vss"},
                )

    def test_accepted_edits_keep_the_routing(self) -> None:
        # An edit to one of the stacked stages or to the crossing alone may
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

        assert_edits_keep_routing(
            self,
            double_tail_layout,
            [(Composition(("LATCH", "INPUT"), "FEEDBACK"), routing())],
            expanded,
            symmetry=SYMMETRY,
            expected=EDITS,
        )

    def test_the_authored_construction_places_the_same_rows(self) -> None:
        # Both layouts place their rows with place_double_tail, and draw
        # nothing on m2 and above but their routing.
        for pdk_name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk_name):
                pdk = pdks.load(pdk_name)
                p = params(pdk_name)
                picture = Layout(double_tail(p, pdk), pdk)
                draw_double_tail(p, picture)
                authored = Layout(double_tail(p, pdk), pdk)
                native = draw_authored(p, authored).native
                assert picture.native_rows is not None
                self.assertEqual(native.shapes, picture.native_rows.shapes)
                self.assertFalse(
                    any(s.layer in ("m2", "m3", "m4") for s in native.shapes)
                )
                cell = authored.finish()
                self.assertFalse(authored.plans)
                self.assertEqual(
                    tuple(cell.shapes[: len(native.shapes)]), native.shapes
                )
                self.assertEqual(
                    {pin.net for pin in cell.pins}, set(authored.schematic.pins)
                )
                self.assertEqual(cell.dummies, list(native.dummies))

    def test_the_authored_construction_mirrors_its_routes(self) -> None:
        # Each route pair is its mirror image but for the outputs' crossing,
        # whose m4 tracks are cross_p and cross_n; each output has as much
        # metal on each layer as the other.
        for pdk_name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk_name):
                pdk = pdks.load(pdk_name)
                p = params(pdk_name)
                target = Layout(double_tail(p, pdk), pdk)
                result = draw_authored(p, target)
                snapshot = tuple(target.cell.shapes)
                reports = {
                    net: inspect(
                        target.schematic,
                        result.drawn,
                        result.native,
                        net=net,
                        frame=Frame("mirror_x", 0, 0),
                        layers=("m1", "m2", "m3", "m4", "via1", "via2", "via3"),
                        radius_nm=1000,
                    )
                    for net in ("inp", "fn", "outp")
                }
                self.assertEqual(tuple(target.cell.shapes), snapshot)
                for net, report in reports.items():
                    self.assertFalse(report.unmapped_nets, net)
                    self.assertFalse(
                        any(
                            c.differences
                            for c in report.comparisons
                            if c.role == c.ROUTE and c.net not in ("outp", "outn")
                        ),
                        net,
                    )
                owners = {
                    owner
                    for comparison in reports["outp"].comparisons
                    if comparison.net in ("outp", "outn")
                    for residual in comparison.differences
                    for owner in residual.owners
                }
                self.assertTrue(owners & {"cross_p", "cross_n"})
                cell = target.finish()
                for layer in {
                    s.layer for s in cell.shapes if s.net in ("outp", "outn")
                }:
                    a = [
                        s.rect
                        for s in cell.shapes
                        if s.net == "outp" and s.layer == layer
                    ]
                    b = [
                        s.rect
                        for s in cell.shapes
                        if s.net == "outn" and s.layer == layer
                    ]
                    self.assertEqual(
                        sum(r.area for r in difference(a)),
                        sum(r.area for r in difference(b)),
                        layer,
                    )

    def test_reversed_names_draw_the_same(self) -> None:
        # The lowering draws the graphs of the pictures and of the authored
        # construction the same whatever their objects are called
        # (ic/ledare/layout/routing/renaming.py).
        for pdk_name in ("gf180mcuD", "sky130A"):
            pdk = pdks.load(pdk_name)
            p = params(pdk_name)

            def placed() -> tuple[Layout, NativeRows]:
                layout = Layout(double_tail(p, pdk), pdk)
                return layout, place_double_tail(layout)

            layout, native = placed()
            expansion = expand(routing(), native, name="double_tail", symmetry=SYMMETRY)
            graphs = {
                "pictures": drawn(layout, expansion, native),
                "authored": draw_authored(
                    p, Layout(double_tail(p, pdk), pdk)
                ).routing.graph(),
            }
            for name, graph in graphs.items():
                with self.subTest(pdk=pdk_name, layout=name):
                    first, renamed = fingerprints(placed, graph)
                    self.assertEqual(renamed, first)

    def test_relabelled_columns_and_lines_draw_the_same(self) -> None:
        # The pictures' columns and lines relabelled so that their names
        # sort the other way round, in the stacked stages and the crossing
        # over them alike, draw the same layout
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

            with self.subTest(pdk=pdk_name):
                texts = [LATCH, INPUT, FEEDBACK]
                first, relabelled = relabelled_fingerprints(
                    draws, texts, SYMMETRY, relabelling(*texts)
                )
                self.assertEqual(relabelled, first)


if __name__ == "__main__":
    unittest.main()
