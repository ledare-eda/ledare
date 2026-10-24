"""The OTA's layout: its picture is kept formatted, its symmetry and
explanation are as drawn, and every edit that the edit tools accept keeps
its routing, on both PDKs, but for the edits that change what its symmetry
check finds, which it pins. It is drawn on the native rows alone, replays,
and draws the same under other names; it refuses gaps that don't place and
the low-offset OTA's quads' settings.

What the layout draws is pinned by the block's layout golden.
"""

import textwrap
import unittest
from collections.abc import Callable, Sequence
from dataclasses import replace
from pathlib import Path
from typing import cast
from unittest.mock import patch

from python.runfiles import runfiles

from ic.blocks.ota import ota_layout as layout_module
from ic.blocks.ota.ota import ota
from ic.blocks.ota.ota_layout import (
    GAPS_NM,
    ROUTING,
    SYMMETRY,
    TECHNIQUES,
    ota_layout,
    place_ota,
)
from ic.blocks.ota.ota_pb2 import OtaParams
from ic.ledare import parameters
from ic.ledare.layout.layout import Layout, LayoutError, NativeRows
from ic.ledare.layout.routing import (
    Bundle,
    Collector,
    Routing,
    UnspecifiedGeometry,
    lower,
)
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

PDKS = ("gf180mcuD", "sky130A")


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


class OtaLayoutTest(unittest.TestCase):
    def test_picture_is_kept_formatted(self) -> None:
        source = textwrap.dedent(ROUTING).strip("\n") + "\n"
        self.assertEqual(parse(ROUTING).formatted(), source)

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
        # Neither the rows engine nor a plan draws any of it; the routing
        # replays from its Python, states every order that the lowering
        # needs, and leaves the native rows as placed.
        for name in PDKS:
            with self.subTest(pdk=name):
                pdk = pdks.load(name)
                p = params(name)
                target = Layout(ota(p, pdk), pdk)
                with (
                    patch.object(Layout, "rows", side_effect=AssertionError),
                    patch.object(Layout, "plan", side_effect=AssertionError),
                ):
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
                    self.assertEqual(result.completed, ())
                    cell = target.finish()
                    self.assertEqual(cell.proto(), ota_layout(p, pdk).proto())
                self.assertEqual(tuple(target.cell.shapes[: len(before)]), before)
                self.assertEqual(
                    native.fingers,
                    {"M1": 6, "M2": 6, "M3": 4, "M4": 4, "M5": 4, "M6": 2},
                )
                self.assertEqual(target.plans, ())
                self.assertEqual(
                    {(pin.net, pin.layer) for pin in cell.pins},
                    {
                        ("inp", "m2"),
                        ("inn", "m2"),
                        ("out", "m3"),
                        ("ibias", "m1"),
                        ("vdd", "m1"),
                        ("vss", "m1"),
                    },
                )
                # The picture states its symmetry as correspondences.
                self.assertTrue(expansion.graph.correspondences)
                self.assertTrue(any(isinstance(n, Bundle) for n in replay.definitions))
                self.assertTrue(
                    any(isinstance(n, Collector) for n in replay.definitions)
                )
                self.assertLess(len(result.lowered.runs), len(replay.graph().segments))
                self.assertTrue(result.lowered.access_bounds)

    def test_missing_orders_emit_nothing(self) -> None:
        for name in PDKS:
            with self.subTest(pdk=name):
                pdk = pdks.load(name)
                target = Layout(ota(params(name), pdk), pdk)
                native = place_ota(target)
                graph = expand(
                    parse(ROUTING), native, name="ota", symmetry=[SYMMETRY]
                ).graph
                before = tuple(target.cell.shapes)
                with self.assertRaises(UnspecifiedGeometry):
                    lower(
                        target, replace(graph, orders=()), native.pins, native.objects
                    )
                self.assertEqual(tuple(target.cell.shapes), before)
                self.assertFalse(target.cell.pins)

    def test_gaps(self) -> None:
        # The default gaps stated draw as unset; gaps that don't place are
        # refused before anything is drawn.
        pdk = pdks.load("gf180mcuD")
        p = params(pdk.name)
        stated = params(pdk.name)
        stated.routing_gaps_nm.extend(GAPS_NM)
        self.assertEqual(ota_layout(stated, pdk).proto(), ota_layout(p, pdk).proto())
        for gaps in ((600, 1000, 1200), (600, -1, 1200, 600)):
            with self.subTest(gaps=gaps):
                p = params(pdk.name)
                p.routing_gaps_nm.extend(gaps)
                with self.assertRaisesRegex(LayoutError, "gap"):
                    ota_layout(p, pdk)
                target = Layout(ota(p, pdk), pdk)
                with self.assertRaisesRegex(LayoutError, "gap"):
                    place_ota(target, p.routing_gaps_nm)
                self.assertFalse(target.cell.shapes)

    def test_refuses_the_quads_columns_clear(self) -> None:
        # The low-offset OTA's settings, which this layout doesn't read:
        # CLEAR is an error that names the parameter, and ANY draws as unset.
        pdk = pdks.load("gf180mcuD")
        p = params(pdk.name)
        descriptor = p.DESCRIPTOR
        assert descriptor is not None
        for field in ("pair_columns", "load_columns"):
            enum = descriptor.fields_by_name[field].enum_type
            assert enum is not None
            with self.subTest(field):
                any_ = params(pdk.name)
                setattr(any_, field, enum.values_by_name["ANY"].number)
                self.assertEqual(
                    ota_layout(any_, pdk).proto(), ota_layout(p, pdk).proto()
                )
                clear = params(pdk.name)
                setattr(clear, field, enum.values_by_name["CLEAR"].number)
                with self.assertRaisesRegex(
                    LayoutError, f"^{field} is CLEAR, which only the low-offset"
                ):
                    ota_layout(clear, pdk)

    def test_reversed_names_draw_the_same(self) -> None:
        # The lowering draws the graph the same whatever its objects are
        # called (ic/ledare/layout/routing/renaming.py).
        for pdk_name in PDKS:
            pdk = pdks.load(pdk_name)
            p = params(pdk_name)

            def placed(
                p: OtaParams = p, pdk: pdks.Pdk = pdk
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
                p: OtaParams = p,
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


if __name__ == "__main__":
    unittest.main()
