"""Ledare's pictures, routing and lowering on the OTA (ic/blocks/ota): its
symmetry and explanation are as drawn, and every edit that the edit tools
accept keeps its routing, on both PDKs, but for the edits that change what
its symmetry check finds, which it pins. It is drawn on the native rows
alone, replays, draws the same without its picture's orders, and draws the
same under other names.

The block's own layout tests are in ic/blocks/ota/ota_layout_test.py.
"""

import unittest
from collections.abc import Callable, Mapping, Sequence
from dataclasses import replace
from typing import cast
from unittest.mock import patch

from ic.blocks.ota import ota_layout as layout_module
from ic.blocks.ota import ota_parameters
from ic.blocks.ota.ota import ota
from ic.blocks.ota.ota_layout import (
    ROUTING,
    SYMMETRY,
    TECHNIQUES,
    ota_layout,
    place_ota,
)
from ic.blocks.ota.ota_pb2 import OtaParameters
from ic.ledare.layout.layout import (
    Layout,
    NativeRows,
    parameters_single_cuts,
)
from ic.ledare.layout.routing import (
    Bundle,
    Collector,
    ConstraintError,
    Routing,
    lower,
)
from ic.ledare.layout.routing.lowered import objects_of
from ic.ledare.layout.routing.lowering import Object
from ic.ledare.layout.routing.lowering.constraints import Constraints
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
    completed_digest,
)
from ic.ledare.layout.routing.renaming import (
    drawn,
    fingerprints,
    relabelled_fingerprints,
    relabelling,
)
from ic.ledare.pdk import pdk as pdks


def _layerless(native: NativeRows) -> dict[str, Object]:
    """The rows' objects as this test lowers them, each standing for every
    layer (`lowered.objects_of`, its layers dropped)."""
    return {name: replace(o, layers=()) for name, o in objects_of(native).items()}


PDKS = ota_parameters.PROCESSES


def params(name: str) -> OtaParameters:
    return ota_parameters.parameters(name)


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


# How many edits the tools accept on the picture, and what they do. A
# column inserted left of X, or inserted or deleted right of O, lengthens or
# shortens one input's stub and not the other's: the symmetry check loses
# the pair of their free ends, and reports both. One between X and O moves
# the axis half a column off T, whose elements then lose their images. A
# move of X or of O moves a column off its image under mirror_x.
EDITS = """
ROUTING
  ROUTING: 39 same, 57 symmetry
    moves and swaps: 24 symmetry
    symmetry: insert_columns 23-26 29-64, delete_columns 31-35 37 41 43-47 55-59, move_column 28>(27 30-37) 50>(42-49 52-58)
"""

# By PDK: how many orders draw()'s one lowering takes of those that the
# picture leaves out, each pair of drawn objects that the differences prove
# apart on no side, a row's own objects among them, with any relation that
# keeps them apart, by the IR's rule (decisions/authored_routing.md, "A
# picture's layout completes its orders in the lowering's solve, ..."), and
# their digest, which the failure lists to re-pin. All by line: on
# gf180mcuD 40, on m1 and m2, the 18 that the picture's rule, the relations
# that the picture draws, took, the pair's out and x collectors below the
# load's, and the inputs' gate accesses and their runs on the line below
# them below the pair's tail collector, and 22 against the rows' own
# objects, as the bias row's tail collector's vias below the gate of its
# ibias device and the pair's tail collector's above the inputs' metal; on
# sky130A 13, all against the rows' own objects, as the bias row's tail
# collector's vias and escapes above vss's rail, where the picture's rule
# took none, the differences proving every pair that it related apart.
COMPLETED = {
    "gf180mcuD": (40, "bf4a8aee93076a76"),
    "sky130A": (13, "e11b91133043cea9"),
}


class OtaPictureTest(unittest.TestCase):
    def asymmetric(self, picture: str) -> tuple[str, ...]:
        pdk = pdks.load("gf180mcuD")
        layout = Layout(ota(params(pdk.name), pdk), pdk)
        expansion = expand(
            parse(picture), place_ota(layout), name="ota", symmetry=[SYMMETRY]
        )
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
        picture = parse(ROUTING)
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
            ota_layout.draw(params(pdk.name), pdk)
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

    def test_an_overlays_vias_on_the_vdd_rail_land_on_it(self) -> None:
        # Explain notes the vias as landings, on the rail or on its bracket
        # beside it, and lists only the m4 between them as passing over the
        # rail. A bend there would land too and join its nets, so overlay()
        # refuses it. Each via has the rail on one side, beyond the load's
        # straps to it; in the middle of the rail, it would stand anywhere
        # along it (pictures.md, "Landings on a rail").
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
            ota_layout.draw(params(pdk.name), pdk)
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
            ota_layout.draw(params(pdk.name), pdk)
        expansion = caught.exception.expansion
        text = expansion.explain()
        orders = len(expansion.graph.orders)
        self.assertIn(
            "\nSymmetry:\n"
            "  mirror_x 0, 4 pairs and 2 points on its axis: "
            'mirror_x(x="out", inp="inn", X="O")\n'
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

    def test_accepted_edits_keep_the_routing(self) -> None:
        for pdk_name in PDKS:
            with self.subTest(pdk=pdk_name):
                pdk = pdks.load(pdk_name)
                native = place_ota(Layout(ota(params(pdk.name), pdk), pdk))

                def expanded(
                    picture: Picture,
                    symmetry: Sequence[Symmetry],
                    native: NativeRows = native,
                ) -> Expansion:
                    return expand(picture, native, name="ota", symmetry=symmetry)

                assert_edits_keep_routing(
                    self,
                    layout_module,
                    [(Composition(("ROUTING",)), parse(ROUTING))],
                    expanded,
                    symmetry=[SYMMETRY],
                    expected=EDITS,
                )

    def test_drawn_on_the_native_rows_alone(self) -> None:
        # The native rows draw no routing; the routing replays from its
        # Python, takes in its one lowering the orders that the picture
        # leaves out (COMPLETED), and leaves the native rows as it placed
        # them again, as far apart as it needs (their gaps are auto), shape
        # for shape.
        for name in PDKS:
            with self.subTest(pdk=name):
                pdk = pdks.load(name)
                p = params(name)
                target = Layout(ota(p, pdk), pdk)
                # The nets that keep single cuts, stated as the block's
                # layout states them, before the rows are placed.
                target.state(*parameters_single_cuts(p))
                native = place_ota(target)
                before = tuple(target.cell.shapes)
                self.assertFalse(target.cell.pins)
                self.assertFalse(any(s.layer in ("m2", "m3") for s in before))
                expansion = expand(
                    parse(ROUTING),
                    native,
                    name="ota",
                    symmetry=[SYMMETRY],
                    techniques=TECHNIQUES,
                )
                program = expansion.routing
                namespace: dict[str, object] = {}
                exec(program.python(), namespace)
                replay = cast(Callable[[], Routing], namespace["build"])()
                self.assertEqual(replay.graph(), program.graph())
                result = draw(target, expansion, native)
                got, listed = completed_digest(result.completed)
                self.assertEqual((len(result.completed), got), COMPLETED[name], listed)
                cell = target.finish()
                self.assertEqual(cell.proto(), ota_layout(p, pdk).proto())
                self.assertEqual(len(result.native.shapes), len(before))
                self.assertEqual(
                    tuple(target.cell.shapes[: len(before)]), result.native.shapes
                )
                # The picture states its symmetry as correspondences.
                self.assertTrue(expansion.graph.correspondences)
                self.assertTrue(any(isinstance(n, Bundle) for n in replay.definitions))
                self.assertTrue(
                    any(isinstance(n, Collector) for n in replay.definitions)
                )
                self.assertLess(len(result.lowered.runs), len(replay.graph().segments))
                # The orders that the lowering completes hold every access's
                # landing clear of the rows' metal in its lane, wherever the
                # rows move, so none needs a bound by that metal
                # (routing/native_access_test.py tests those bounds).
                self.assertEqual(result.lowered.access_bounds, ())

    def test_draws_the_same_without_its_orders(self) -> None:
        # The graph lowered with the orders that its picture writes removed
        # draws the cell that the picture draws, shape for shape: its solve
        # puts every pair apart, from the contacts' fixed coordinates where
        # the proof finds them so, else by the orders that the lowering
        # completes, as it completes every graph's (`passes.first`), and its
        # objective and tie-breaks choose the same layout. But on gf180mcuD,
        # where the input pair's gate accesses stand their two cuts along y,
        # the picture's orders that keep them between row.bias and row.pair,
        # each the largest space of the graph's layers from a row's object,
        # stand them 15 nm higher than the lowering does without them, which
        # moves inn's and inp's shapes and nothing else. With the order
        # between X's and O's columns turned, which their contacts' x
        # contradict, it raises, and leaves the layout as it was given.
        for name in PDKS:
            with self.subTest(pdk=name):
                pdk = pdks.load(name)
                pictured = Layout(ota(params(name), pdk), pdk)
                native = place_ota(pictured)
                expansion = expand(
                    parse(ROUTING), native, name="ota", symmetry=[SYMMETRY]
                )
                draw(pictured, expansion, native)
                target = Layout(ota(params(name), pdk), pdk)
                native = place_ota(target)
                graph = expand(
                    parse(ROUTING), native, name="ota", symmetry=[SYMMETRY]
                ).graph
                before = tuple(target.cell.shapes)
                turned = tuple(
                    replace(o, items=tuple(reversed(o.items)))
                    if o.items == ("wire.X.load+1-pair", "wire.O.load+1-pair")
                    else o
                    for o in graph.orders
                )
                self.assertNotEqual(turned, graph.orders)
                with self.assertRaisesRegex(
                    ConstraintError, "wire.O.load.1-pair left of wire.X.load.1-pair"
                ):
                    lower(
                        target.snapshot(),
                        replace(graph, orders=turned),
                        native.pins,
                        _layerless(native),
                    )
                # Nothing but the native rows, as they were placed.
                self.assertIs(target.native_rows, native)
                self.assertEqual(tuple(target.cell.shapes), before)
                self.assertFalse(target.cell.pins)
                result = lower(
                    target.snapshot(),
                    replace(graph, orders=()),
                    native.pins,
                    _layerless(native),
                )
                target.apply(result.routed)
                self.assertEqual(
                    _moved_nets(pictured, target, name),
                    {"inn", "inp"} if name == "gf180mcuD" else set(),
                )

    def test_reversed_names_draw_the_same(self) -> None:
        # The lowering draws the graph the same whatever its objects are
        # called (ic/ledare/layout/routing/renaming.py).
        for pdk_name in PDKS:
            pdk = pdks.load(pdk_name)
            p = params(pdk_name)

            def placed(
                p: OtaParameters = p, pdk: pdks.Pdk = pdk
            ) -> tuple[Layout, NativeRows]:
                layout = Layout(ota(p, pdk), pdk)
                return layout, place_ota(layout)

            with self.subTest(pdk=pdk_name):
                layout, native = placed()
                expansion = expand(
                    parse(ROUTING), native, name="ota", symmetry=[SYMMETRY]
                )
                first, renamed = fingerprints(placed, drawn(layout, expansion, native))
                self.assertEqual(renamed, first)

    def test_relabelled_columns_and_lines_draw_the_same(self) -> None:
        # The picture's columns relabelled so that their names sort the
        # other way round draw the same layout
        # (ic/ledare/layout/routing/renaming.py).
        names = relabelling(ROUTING)
        for pdk_name in PDKS:
            pdk = pdks.load(pdk_name)
            p = params(pdk_name)

            def draws(
                texts: Sequence[str],
                symmetry: Sequence[Symmetry],
                names: Mapping[str, str],
                p: OtaParameters = p,
                pdk: pdks.Pdk = pdk,
            ) -> str:
                layout = Layout(ota(p, pdk), pdk)
                native = place_ota(layout)
                (text,) = texts
                expansion = expand(parse(text), native, name="ota", symmetry=symmetry)
                draw(layout, expansion, native)
                return layout.cell.fingerprint()

            with self.subTest(pdk=pdk_name):
                first, relabelled = relabelled_fingerprints(
                    draws, [ROUTING], [SYMMETRY], names
                )
                self.assertEqual(relabelled, first)


def _moved_nets(a: Layout, b: Layout, pdk: str) -> set[str]:
    """The nets of the shapes that one of ``a``'s and ``b``'s cells on
    ``pdk`` draws and the other doesn't, or where they stand."""

    def shapes(layout: Layout) -> set[tuple[str, str, int, int, int, int]]:
        return {
            (s.layer, s.net, s.rect.x0, s.rect.y0, s.rect.x1, s.rect.y1)
            for cell in layout.cell.library(pdk).cells
            for s in cell.geometry.shapes
        }

    return {net for _, net, *_ in shapes(a) ^ shapes(b)}


if __name__ == "__main__":
    unittest.main()
