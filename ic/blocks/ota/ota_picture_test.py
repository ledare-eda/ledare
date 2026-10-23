"""The OTA's pictures are kept formatted, its symmetry and explanation are as
drawn, and every edit that the edit tools accept keeps its routing, on both
PDKs, but for the edits that change what its symmetry check finds, which it
pins.

What the pictures draw is pinned by //ic/blocks/ota:ota_routing_golden_test
(all three outputs) and the block's layout golden.
"""

import textwrap
import unittest
from collections.abc import Sequence
from dataclasses import replace
from pathlib import Path
from unittest.mock import patch

from python.runfiles import runfiles

from ic.blocks.ota import ota_layout, ota_picture
from ic.blocks.ota.ota import ota
from ic.blocks.ota.ota_pb2 import OtaParams
from ic.blocks.ota.ota_picture import (
    OUTPUT_BRANCH,
    OUTPUT_M4,
    OUTPUT_TRUNK,
    ROUTING,
    SYMMETRY,
    TECHNIQUES,
    routing,
)
from ic.blocks.ota.ota_routing_layout import (
    DEFAULT_GAPS_NM,
    draw_ota,
    ota_m4_layout,
    ota_trunk_layout,
    place_ota,
)
from ic.ledare import parameters
from ic.ledare.layout.layout import Layout, LayoutError, NativeRows
from ic.ledare.layout.routing.constraints import Constraints
from ic.ledare.layout.routing.pictures import (
    Expansion,
    Explained,
    Picture,
    PictureError,
    Symmetry,
    draw,
    expand,
    explaining,
    mirror_x,
    overlay,
    parse,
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


def params(name: str) -> OtaParams:
    files = runfiles.Create()
    assert files is not None
    path = files.Rlocation(f"_main/ic/blocks/ota/params/{name}.textproto")
    assert path is not None
    return parameters.parse(Path(path).read_text(), OtaParams)


def without_stub(net: str) -> str:
    """ROUTING without the input stub of ``net``: its gate label, riser,
    via, run and port."""
    lines = ROUTING.split("\n")
    i = next(i for i, line in enumerate(lines) if f"{net}.g" in line)
    start = lines[i].index(f"{net}.g")
    col = next(c for c in range(start, start + 5) if lines[i + 1][c] == "│")
    at = lines[i + 2].index(f"@{net}")
    first, last = (at, col) if at < col else (col, at + len(net))
    for line, (a, b) in (
        (i, (start, start + 4)),
        (i + 1, (col, col)),
        (i + 2, (first, last)),
    ):
        lines[line] = lines[line][:a] + " " * (b - a + 1) + lines[line][b + 1 :]
    return "\n".join(lines)


# How many edits the tools accept on each picture, and what they do. A
# column inserted or deleted right of O lengthens or shortens the inn stub
# and not the inp stub: the symmetry check loses the pair of their free ends,
# and reports both.
# Inserted or deleted in one picture, a column that the output's overlay
# reaches, or a line that it draws on, moves it against the other. Made in
# both alike, a column left of X or right of O lengthens or shortens one
# input's stub and not the other's, as right of O in ROUTING alone, and one
# between X and O moves the axis half a column off T, whose elements then
# lose their images.
# A move of X, or, in all three pictures alike, of X or O, moves a column
# off its image under mirror_x. Other moves in one picture move or pass O,
# which both pictures name, or a column that the other draws in on its
# lines. Of OUTPUT_M4's lift (62) moved alone, three keep the routing, and
# seven, over the pair's out collector, compose with ROUTING but join that
# collector, which the tools, checking one picture, don't see (unchecked).
EDITS = """
ROUTING under OUTPUT_TRUNK
  ROUTING: 23 same, 21 symmetry, 54 misaligned
    moves and swaps: 9 symmetry, 15 misaligned
    symmetry: insert_columns 51-64, delete_columns 53-59, move_column 28>(27 30-37)
  OUTPUT_TRUNK: 6 same, 92 misaligned
    moves and swaps: 47 misaligned
  all alike: 18 same, 42 symmetry
    moves and swaps: 24 symmetry
    symmetry: insert_columns 23-26 29-54, delete_columns 31-35 37 41 43-47, move_column 28>(27 30-37) 50>(42-49 52-58)
ROUTING under OUTPUT_BRANCH
  ROUTING: 24 same, 21 symmetry, 53 misaligned
    moves and swaps: 9 symmetry, 15 misaligned
    symmetry: insert_columns 51-64, delete_columns 53-59, move_column 28>(27 30-37)
  OUTPUT_BRANCH: 11 same, 89 misaligned
    moves and swaps: 45 misaligned
  all alike: 15 same, 46 symmetry
    moves and swaps: 19 symmetry
    symmetry: insert_columns 23-26 29-57, delete_columns 31-35 37 41 43-47 53, move_column 28>(27 30-37) 50>(42-49 52 53)
ROUTING under OUTPUT_M4
  ROUTING: 24 same, 21 symmetry, 53 misaligned
    moves and swaps: 9 symmetry, 15 misaligned
    symmetry: insert_columns 51-64, delete_columns 53-59, move_column 28>(27 30-37)
  OUTPUT_M4: 32 same, 89 misaligned
    moves and swaps: 3 same, 54 misaligned, 7 unchecked
    unchecked: move_column 62>(52-58) (nodes lost 2, gained 2)
  all alike: 16 same, 59 symmetry
    moves and swaps: 24 symmetry
    symmetry: insert_columns 23-26 29-64, delete_columns 31-35 37 41 43-47 53-59, move_column 28>(27 30-37) 50>(42-49 52-58)
"""


class OtaPictureTest(unittest.TestCase):
    def test_pictures_are_kept_formatted(self) -> None:
        for picture, layers in (
            (ROUTING, {}),
            (OUTPUT_TRUNK, {"horizontal": "m4"}),
            (OUTPUT_BRANCH, {"horizontal": "m4"}),
            (OUTPUT_M4, {"horizontal": "m4"}),
        ):
            source = textwrap.dedent(picture).strip("\n") + "\n"
            self.assertEqual(parse(picture, **layers).formatted(), source)

    def asymmetric(self, picture: str) -> tuple[str, ...]:
        pdk = pdks.load("gf180mcuD")
        layout = Layout(ota(params(pdk.name), pdk), pdk)
        drawn = overlay(parse(picture), parse(OUTPUT_TRUNK, horizontal="m4"))
        expansion = expand(drawn, place_ota(layout), name="ota", symmetry=[SYMMETRY])
        return expansion.asymmetric

    def test_only_the_diode_and_the_output_port_are_asymmetric(self) -> None:
        self.assertEqual(
            self.asymmetric(ROUTING),
            (
                "pair.x.sd.collect.via2 is drawn unlike its image "
                "pair.out.sd.collect.via0",
                "load.x.gate.access.via (x) is its own image, but x pairs with out",
                "port @out on wire.O.load+1-pair (out) has no image",
            ),
        )

    def test_a_stub_on_either_side_alone_is_asymmetric(self) -> None:
        for net, kept in (("inp", "inn"), ("inn", "inp")):
            with self.subTest(removed=net):
                problems = self.asymmetric(without_stub(net))
                self.assertIn(f"{kept}.gate.access.via has no image", str(problems))

    def test_about_names_contacts_by_row_and_label(self) -> None:
        pdk = pdks.load("gf180mcuD")
        native = place_ota(Layout(ota(params(pdk.name), pdk), pdk))
        stated = mirror_x(x="out", inp="inn", X="O", about=("pair.x.sd", "pair.out.sd"))
        expand(parse(ROUTING), native, name="ota", symmetry=[stated])
        with self.assertRaisesRegex(PictureError, "no drawn bundle pair.y.sd"):
            stated = mirror_x(
                x="out", inp="inn", X="O", about=("pair.y.sd", "pair.out.sd")
            )
            expand(parse(ROUTING), native, name="ota", symmetry=[stated])
        for about in (("pair.x", "pair.out"), ("x.sd", "out.sd")):
            with (
                self.subTest(about),
                self.assertRaisesRegex(PictureError, "isn't row.net.sd or row.net.g"),
            ):
                stated = mirror_x(x="out", inp="inn", X="O", about=about)
                expand(parse(ROUTING), native, name="ota", symmetry=[stated])

    def test_orders_name_the_layers_where_items_face(self) -> None:
        pdk = pdks.load("gf180mcuD")
        native = place_ota(Layout(ota(params(pdk.name), pdk), pdk))
        picture = overlay(parse(ROUTING), parse(OUTPUT_TRUNK, horizontal="m4"))
        orders = expand(picture, native, name="ota", symmetry=[SYMMETRY]).graph.orders
        for order in orders:
            # An order against a row or a rail faces it on every layer.
            against = any(
                item.startswith("row.") or item.endswith(".rail")
                for item in order.items
            )
            if against:
                self.assertFalse(order.layers, order)
        self.assertTrue(any(o.layers for o in orders))
        # Lowered, a layered order separates fewer shape pairs than the same
        # order on every layer, so the lowering states fewer rows; every one
        # of its layers is one its items have, or the lowering refuses it.
        # The rows are counted as stated: the lowering keeps only the largest
        # distance between two variables, and on the OTA that leaves as many
        # either way.
        stated = []
        for layered in (False, True):
            layout = Layout(ota(params(pdk.name), pdk), pdk)
            native = place_ota(layout)
            expansion = expand(picture, native, name="ota", symmetry=[SYMMETRY])
            if not layered:
                graph = expansion.graph
                every = tuple(replace(o, layers=()) for o in graph.orders)
                expansion = replace(expansion, graph=replace(graph, orders=every))
            with patch.object(
                Constraints, "add", autospec=True, side_effect=Constraints.add
            ) as add:
                draw(layout, expansion, native)
            stated.append(add.call_count)
        self.assertLess(stated[1], stated[0])

    def test_explain_says_what_each_element_became(self) -> None:
        pdk = pdks.load("gf180mcuD")
        with explaining(), self.assertRaises(Explained) as caught:
            ota_trunk_layout.draw(params(pdk.name), pdk)
        text = caught.exception.expansion.explain()
        for line in (
            "L3C13  x.sd↑: collector load.x.sd.collect: load's 2 x sd contacts on "
            "m2, above them",
            "L3C28  • spine of load.x.sd.collect, rising on m3 at contact 2 of 2",
            "L5C51  @out: port out, exporting wire.O.load+1-pair",
            "L13C10  ibias.sd+g: diode connection: bias's one ibias sd contact, "
            "each strapped on m1 to the gate bar beside it or to a joint",
            "L14C39  • spine of bias.tail.sd.collect, rising on m3 at the gap "
            "between contacts 1 and 2 of 2 (x -3.04 and 3.04)",
        ):
            self.assertIn(line, text)
        self.assertIn(" 6  pair   [    x.sd↑ ━━━━━━━━━•━━━━━━━━━━•", text)
        # The trunk under the lines it retraces, its via stacked on the
        # load's: it covers nothing without connecting.
        self.assertIn(
            " 3         [    x.sd↑ ━━━━━━━━━•                     •━━━━━━━━━ out.sd↑"
            "   ]\n"
            "m3                                                   •\n"
            " 4         [                   ║         x.g         ║",
            text,
        )
        self.assertIn("\nWhere an overlay covers the picture below: nowhere\n", text)

    def test_explain_draws_the_m4_lift_under_the_pair_over_its_label(self) -> None:
        pdk = pdks.load("gf180mcuD")
        with explaining(), self.assertRaises(Explained) as caught:
            ota_m4_layout.draw(params(pdk.name), pdk)
        text = caught.exception.expansion.explain()
        self.assertIn(
            "\n 6  pair   [    x.sd↑ ━━━━━━━━━•━━━━━━━━━━•          •━━━━━━━━━ out.sd↑"
            "   ]  # M1 | M2\n"
            "m4  pair                                             •═══════════•┅┅@out\n"
            " 7         [",
            text,
        )
        # The branch runs on m3 over the collector's m2, and its lift over
        # the collector's label, which still collects.
        self.assertIn(
            "\nWhere an overlay covers the picture below:\n"
            "  L6C51–59  an m3 run passes over an m2 run, without connecting\n"
            "  L6C61–67  an m3 run, a via, an m4 run and @out pass over out.sd↑, "
            "without connecting\n"
            "Elements, by line and column:\n",
            text,
        )
        self.assertIn(
            "L6C61  out.sd↑: collector pair.out.sd.collect: pair's 3 out sd contacts "
            "on m2, above them",
            text,
        )

    def test_an_overlays_vias_on_the_vdd_rail_land_on_it(self) -> None:
        # Explain notes the vias as landings, on the rail or on its bracket
        # beside it, and lists only the m4 between them as passing over the
        # rail. A bend there would land too and join its nets, so overlay()
        # refuses it. Each via has the rail on one side, beyond the load's
        # straps to it: in the middle of the rail, expand would refuse it,
        # as the picture wouldn't say which straps it stands between.
        pdk = pdks.load("gf180mcuD")
        native = place_ota(Layout(ota(params(pdk.name), pdk), pdk))
        for top, place, landings in (
            ("vdd     *-4" + "-" * 24 + "*", "L1C10–35", ("L1C9", "L1C36")),
            ("vdd" + " " * 38 + "*-4" + "-" * 26 + "*", "L1C43–70", ("L1C42", "L1C71")),
        ):
            with self.subTest(top=top):
                picture = overlay(parse(ROUTING), parse(top, horizontal="m4"))
                text = expand(picture, native, name="ota").explain()
                self.assertIn(
                    "\nWhere an overlay covers the picture below:\n"
                    f"  {place}  an m4 run passes over the vdd rail, without "
                    "connecting\nElements, by line and column:\n",
                    text,
                )
                for at in landings:
                    landing = f"\n  {at}  • landing on vdd's rail (vdd), m1 to m4\n"
                    self.assertIn(landing, text)
        for top in (
            "vdd                 ┏┅┅┅┅•\n                    ┇\n                    •",
            "vdd    ┏┅┅┅┅•\n       ┇\n       •",
        ):
            with (
                self.subTest(top=top),
                self.assertRaisesRegex(PictureError, "line 1, .*: the overlay bends"),
            ):
                overlay(parse(ROUTING), parse(top))

    def test_explain_gives_each_contacts_x_and_what_takes_it(self) -> None:
        pdk = pdks.load("gf180mcuD")
        with explaining(), self.assertRaises(Explained) as caught:
            ota_trunk_layout.draw(params(pdk.name), pdk)
        text = caught.exception.expansion.explain(pdk.name)
        for line in (
            "L3C28  • spine of load.x.sd.collect, rising on m3 at contact 2 of 2 "
            "(x -2.52)",
            "L9C26  inp.g: access pair.inp.gate.access: pair's inp gate contact 1 "
            "of 1 (x -7.56), leaving down to L11C28 on m2",
        ):
            self.assertIn(line, text)
        # Each row's contacts left to right, the bias's spine at the gap
        # between its two tail contacts, which spans the diode's contact.
        contacts = text.split("\nContacts on gf180mcuD, left to right: ")[1]
        bias = contacts.split("\n  bias sd\n")[1].split("\n  bias gate\n")[0]
        self.assertEqual(
            [line.split()[:2] for line in bias.splitlines()],
            [
                ["-4.56", "vss"],
                ["-3.04", "tail"],
                ["-1.52", "vss"],
                ["0.00", "ibias"],
                ["0.00", "L14C39"],
                ["1.52", "vss"],
                ["3.04", "tail"],
                ["4.56", "vss"],
            ],
        )
        self.assertIn(
            "0.00                L14C39 •, at the gap between tail 1 and 2", bias
        )
        self.assertIn("\n      -7.56  inp 1 of 1  L9C26 inp.g\n", contacts)
        self.assertIn("\nClaims that the contacts contradict: none\n", text)

    def test_explain_reports_the_symmetry_check_and_the_orders(self) -> None:
        pdk = pdks.load("gf180mcuD")
        with explaining(), self.assertRaises(Explained) as caught:
            ota_trunk_layout.draw(params(pdk.name), pdk)
        expansion = caught.exception.expansion
        text = expansion.explain()
        orders = len(expansion.graph.orders)
        self.assertIn(
            "\nSymmetry:\n"
            '  mirror_x 0, 4 pairs: mirror_x(x="out", inp="inn", X="O")\n'
            "Asymmetric:\n"
            "  L6C28  pair.x.sd.collect.via2 is drawn unlike its image "
            "pair.out.sd.collect.via0\n"
            "  L6C39  load.x.gate.access.via (x) is its own image, but x pairs "
            "with out\n"
            "  L5C51  port @out on wire.O.load+1-pair (out) has no image\n"
            "Techniques:\n"
            '  clear("load"): holds: load\'s brackets, L2–4C9–70, hold the metal '
            "of out, vdd and x only, the rows' devices' terminals and bulks and "
            "their taps' nets\n"
            '  clear("pair"): holds: pair\'s brackets, L6–9C9–70, hold the metal '
            "of inn, inp, out, tail, vss and x only, the rows' devices' terminals "
            "and bulks and their taps' nets\n"
            f"Orders generated: {orders}\n",
            text,
        )
        # One line per order, to the end.
        listed = text.split("\nOrders generated: ")[1].splitlines()[1:]
        self.assertEqual(len(listed), orders)
        # An order against a row separates every layer; one between two
        # runs, the layers where they face.
        self.assertIn("  load.x.gate.access.via below row.load", listed)
        self.assertIn("  wire.X.load+1-pair left of wire.O.load+1-pair (on m3)", listed)

    def test_the_default_layouts_pins_cross_the_rows(self) -> None:
        # Why ota_layout states no rows kept clear: stated, finish names
        # the nets of its pins over the cell's height that cross them.
        for pdk_name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk_name):
                pdk = pdks.load(pdk_name)
                layout = Layout(ota(params(pdk.name), pdk), pdk)
                construction = draw_ota(
                    params(pdk.name), layout, export_ports=False, techniques=TECHNIQUES
                )
                ota_layout._port_columns(layout, construction)
                with self.assertRaises(LayoutError) as caught:
                    layout.finish()
                for row, nets in (
                    ("load", "ibias and inn and inp"),
                    ("pair", "ibias and vdd"),
                ):
                    self.assertIn(
                        f'clear("{row}"): m3 of {nets} crosses its span',
                        str(caught.exception),
                    )

    def test_each_output_keeps_the_matched_rows_clear(self) -> None:
        # The outputs' overlays draw out's metal over the pair's line, which
        # is the pair's own drain.
        pdk = pdks.load("gf180mcuD")
        native = place_ota(Layout(ota(params(pdk.name), pdk), pdk))
        for output in ("trunk", "branch", "m4"):
            with self.subTest(output):
                expansion = expand(
                    routing(output),
                    native,
                    name="ota",
                    symmetry=[SYMMETRY],
                    techniques=TECHNIQUES,
                )
                self.assertEqual(
                    [(str(v.statement), v.problems) for v in expansion.techniques],
                    [('clear("load")', ()), ('clear("pair")', ())],
                )

    def test_accepted_edits_keep_the_routing(self) -> None:
        # An edit to ROUTING or an output alone may move it against the
        # other, which overlay() or expand() then refuses.
        for pdk_name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk_name):
                self.edits_keep_the_routing(pdk_name)

    def edits_keep_the_routing(self, pdk_name: str) -> None:
        pdk = pdks.load(pdk_name)
        native = place_ota(Layout(ota(params(pdk.name), pdk), pdk))

        def expanded(picture: Picture, symmetry: Sequence[Symmetry]) -> Expansion:
            return expand(picture, native, name="ota", symmetry=symmetry)

        assert_edits_keep_routing(
            self,
            ota_picture,
            [
                (Composition(("ROUTING",), "OUTPUT_TRUNK"), routing("trunk")),
                (Composition(("ROUTING",), "OUTPUT_BRANCH"), routing("branch")),
                (Composition(("ROUTING",), "OUTPUT_M4"), routing("m4")),
            ],
            expanded,
            symmetry=[SYMMETRY],
            expected=EDITS,
        )

    def test_reversed_names_draw_the_same(self) -> None:
        # The lowering draws the graph the same whatever its objects are
        # called (ic/ledare/layout/routing/renaming.py).
        for pdk_name in ("gf180mcuD", "sky130A"):
            pdk = pdks.load(pdk_name)
            p = params(pdk_name)

            def placed() -> tuple[Layout, NativeRows]:
                layout = Layout(ota(p, pdk), pdk)
                return layout, place_ota(
                    layout, gaps=p.routing_gaps_nm or DEFAULT_GAPS_NM
                )

            for output in ("trunk", "branch", "m4"):
                with self.subTest(pdk=pdk_name, output=output):
                    layout, native = placed()
                    expansion = expand(
                        ota_picture.routing(output),
                        native,
                        name="ota",
                        symmetry=[SYMMETRY],
                    )
                    first, renamed = fingerprints(
                        placed, drawn(layout, expansion, native)
                    )
                    self.assertEqual(renamed, first)

    def test_relabelled_columns_and_lines_draw_the_same(self) -> None:
        # The picture's columns relabelled so that their names sort the
        # other way round, in the picture and in its overlay alike, draw the
        # same layout (ic/ledare/layout/routing/renaming.py).
        for pdk_name in ("gf180mcuD", "sky130A"):
            pdk = pdks.load(pdk_name)
            p = params(pdk_name)

            def draws(texts: Sequence[str], symmetry: Sequence[Symmetry]) -> str:
                layout = Layout(ota(p, pdk), pdk)
                native = place_ota(layout, gaps=p.routing_gaps_nm or DEFAULT_GAPS_NM)
                base, top = texts
                picture = overlay(
                    parse(base), parse(top, horizontal="m4", vertical="m3")
                )
                expansion = expand(picture, native, name="ota", symmetry=symmetry)
                draw(layout, expansion, native)
                return layout.cell.fingerprint()

            for output, top in (
                ("trunk", OUTPUT_TRUNK),
                ("branch", OUTPUT_BRANCH),
                ("m4", OUTPUT_M4),
            ):
                with self.subTest(pdk=pdk_name, output=output):
                    names = relabelling(ROUTING, top)
                    first, relabelled = relabelled_fingerprints(
                        draws, [ROUTING, top], [SYMMETRY], names
                    )
                    self.assertEqual(relabelled, first)


if __name__ == "__main__":
    unittest.main()
