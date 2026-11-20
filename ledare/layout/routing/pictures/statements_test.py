"""A picture's statements of techniques, shield, clear and spacing: refused
as written where they can't mean anything, checked by expand against the
picture, listed by explain, stated to the layout by draw and checked by
finish against the drawn cell; a spacing is kept by the lowering too."""

from __future__ import annotations

import re
import unittest
from collections.abc import Sequence
from dataclasses import replace
from typing import cast

from ledare import units, units_pb2
from ledare.layout import child_cells, inverter_case, techniques
from ledare.layout import layout as layout_lib
from ledare.layout.cell import Pin, Shape
from ledare.layout.geometry import Rect
from ledare.layout.layout import Layout, LayoutError, NativeRows, row, tap
from ledare.layout.routing.graph import Spacing
from ledare.layout.routing.lowered import apply_lowering, objects_of
from ledare.layout.routing.lowering.metric import ConstraintError
from ledare.layout.routing.pictures import (
    Expansion,
    Explained,
    Picture,
    PictureError,
    Stated,
    clear,
    draw,
    expand,
    explain,
    least_widths,
    no_end_pads,
    overlay,
    parse,
    shield,
    spacing,
)
from ledare.layout.routing.pictures.expansion import explaining
from ledare.layout.taps.tap_distance_testing import fixture_pdk
from ledare.pdk import pdk as pdks
from ledare.schematic.schematic import (
    Block,
    Netlist,
    generator,
    ground,
    inp,
    no_connect,
    out,
    supply,
)

_PDKS = ("gf180mcuD", "sky130A")

# ina's gate rises on A, between vss's columns S and T, which land on the
# top tap's rail and join under A; V takes them down beside the rows to
# both rows' sources. Nothing but the pair's own nets is drawn within its
# brackets.
SHIELDED = """
                S     A        T      V
top        [────•──── vss ─────•────]
                ║              ║
high    ←━@ina━━║━━━━━•        ║
                ║     ║        ║
                ║     • ina.g↑ ║
                •━━━━━━━━━━━━━━•━━━━━━•
                                      ║
pair       [  vss.sd↓ ━━━━━━━━━━━━•]━━•  # M1
              out.sd↓ ━━━━━•━━━@out   ║
                                      ║@vss
other      [  vss.sd↑ ━━━━━━━━━━━━•]━━•  # M2
"""

# What a shield asks of SHIELDED.
ASKS = (
    "ina's column at L3–5C23 flanked along each line by vss's metal of its "
    "layer, nearest on both sides, landing on vss's rails or being its port, "
    "with no other net's column over it or between them on a neighbouring layer"
)

# Without T: nothing beside A on its right.
NO_RIGHT = """
                S     A        T      V
top        [────•──── vss ──────────]
                ║
        ←━@ina━━║━━━━━•
                ║     ║
                ║     • ina.g↑
                •━━━━━━━━━━━━━━━━━━━━━•
                                      ║
pair       [  vss.sd↓ ━━━━━━━━━━━━•]━━•  # M1
              out.sd↓ ━━━━━•━━━@out   ║
                                      ║@vss
other      [  vss.sd↑ ━━━━━━━━━━━━•]━━•  # M2
"""

# A column of out between S and A, from the top edge down to a feed to its
# port.
BETWEEN = """
                S     A        T      V
top        [────•──║─ vss ─────•────]
                ║  ║           ║
        ←━@ina━━║━━║━━•        ║
        @out━━━━║━━•  ║        ║
                ║     • ina.g↑ ║
                •━━━━━━━━━━━━━━•━━━━━━•
                                      ║
pair       [  vss.sd↓ ━━━━━━━━━━━━•]━━•  # M1
              out.sd↓ ━━━━━•━━━@out   ║
                                      ║@vss
other      [  vss.sd↑ ━━━━━━━━━━━━•]━━•  # M2
"""

# The same column of x on m4, a layer above A's: between A and S, if not
# on A's layer.
BETWEEN_ABOVE = """
                S     A        T      V
top        [────•──┇─ vss ─────•────]
                ║  ┇           ║
        ←━@ina━━║━━┇━━•        ║
          @x━━━━║━━•  ║        ║
                ║     • ina.g↑ ║
                •━━━━━━━━━━━━━━•━━━━━━•
                                      ║
pair       [  vss.sd↓ ━━━━━━━━━━━━•]━━•  # M1
              out.sd↓ ━━━━━•━━━@out   ║
                                      ║@vss
other      [  vss.sd↑ ━━━━━━━━━━━━•]━━•  # M2
"""

# An m4 column of x over A, drawn over SHIELDED's lines high to high+2.
OVER = """
high                  ┇@x
                      ┇
                      ┇
"""

# S and T joined above A rather than landed on the rail, and no port of
# vss: the shield is vss only through the rows' sources, which nothing
# straps to a rail.
UNLANDED = """
                S     A        T      V
top        [──────────── vss ───────]
                ╔══════════════╗
        ←━@ina━━║━━━━━•        ║
                ║     ║        ║
                ║     • ina.g↑ ║
                •━━━━━━━━━━━━━━•━━━━━━•
                                      ║
pair       [  vss.sd↓ ━━━━━━━━━━━━•]━━•  # M1
              out.sd↓ ━━━━━•━━━@out   ║
                                      ║
other      [  vss.sd↑ ━━━━━━━━━━━━•]━━•  # M2
"""

# UNLANDED with vss's port on V: the shield is the port.
PORTED = UNLANDED.replace(
    "                                      ║\nother",
    "                                      ║@vss\nother",
)

# UNLANDED with the pair's sources strapped up to the top tap's rail, and
# vss's port after the straps: the shield reaches the rail through the
# sources' collector and its contacts.
STRAPPED = UNLANDED.replace(
    "pair       [  vss.sd↓ ━━━━━━━━━━━━•]━━•  # M1\n",
    "pair       [  vss.sd↓ ━━━━━━━━━━━━•]━━•  # M1\n"
    "           [  vss.sd↑ @vss         ]  ║\n",
)

# x rises from the other row's drain over the pair, to a port above it.
OVER_PAIR = """
                S     A        T      V
top        [────•──── vss ─────•────]
                ║              ║
        ←━@ina━━║━━━━━•        ║
                ║     ║        ║
                ║     • ina.g↑ ║
                •━━━━━━━━━━━━━━•━━━━━━•
                        •━@x          ║
pair       [  vss.sd↓ ━━║━━━━━━━━━•]━━•  # M1
              out.sd↓ ━━║━━•━━━@out   ║
                        • x.sd↑       ║@vss
other      [  vss.sd↑ ━━━━━━━━━━━━•]━━•  # M2
"""

# Only a via of x, and only a bend of x, just within the pair's bracket,
# on the pair and a tap alone.
VIA_WITHIN = """
                    ║
pair       [        •]━━@x  # M1
ground     [── vss ──]
"""
BEND_WITHIN = """
                    ┃
pair       [        ┗]━━@x  # M1
ground     [── vss ──]
"""


def _block(pdk: pdks.Pdk, *, vdd: bool = False) -> Block:
    """M1, the pair, and M2, the other row, whose gate is port y; with
    `vdd`, M2's source on a supply, for a second net that may shield."""
    netlist = Netlist()
    nmos = pdk.device_class("core").nmos(w=units.um(2), l=units.um(1), fingers=2)
    netlist.add("M1", nmos, d="out", g="ina", s="vss", b="vss")
    netlist.add(
        "M2", nmos, d=no_connect("x"), g="y", s="vdd" if vdd else "vss", b="vss"
    )
    ports = [inp("ina"), inp("y"), out("out"), ground("vss")]
    return netlist.build("stated", ports + ([supply("vdd")] if vdd else []))


def _placed(
    pdk_name: str, *, vdd: bool = False, single: Sequence[str] = ()
) -> tuple[Layout, NativeRows]:
    # Its rows are 7.79 um from their tap on sky130A, which draws them at
    # Magic's 15 um (decisions/rows.md, "A fixture of Ledare's whose subject
    # isn't the tap distance ..."). The nets of `single` keep single cuts.
    pdk = fixture_pdk(pdk_name)
    layout = Layout(_block(pdk, vdd=vdd), pdk)
    if single:
        layout.state(
            layout_lib.single_cuts(
                single, why="the test's subject is the routing, not the cuts"
            )
        )
    native = layout.place_rows(
        tap("vss", name="top"),
        row("M1", name="pair", sd="down"),
        row("M2", name="other", sd="up"),
        gaps=[3000, 2000],
    )
    # No picture routes y: its pin is the strap of M2's gates.
    (strap,) = (
        s
        for s in layout.cell.shapes
        if s.net == "y" and s.layer == layout.tech.conductors[0]
    )
    layout.pin("y", strap.layer, strap.rect)
    return layout, native


@generator(
    parameters=units_pb2.Length,
    ports=[inp("a"), out("y"), supply("vdd"), ground("vss")],
)
def inverter(p: units_pb2.Length, pdk: pdks.Pdk, netlist: Netlist) -> None:
    """An inverter, a block to place over the pair."""
    core = pdk.device_class("core")
    width, length = units.length_nm(p), core.min_length_nm
    netlist.add("MP", core.pmos(w=2 * width, l=length), d="y", g="a", s="vdd", b="vdd")
    netlist.add("MN", core.nmos(w=width, l=length), d="y", g="a", s="vss", b="vss")


@layout_lib.layout(schematic=inverter)
def inverter_layout(p: units_pb2.Length, layout: Layout) -> None:
    inverter_case.draw_inverter(layout)


def _parent(pdk: pdks.Pdk) -> Block:
    """The pair, M1, and an inverter, X1, driving z, which nothing else is
    on."""
    netlist = Netlist()
    nmos = pdk.device_class("core").nmos(w=units.um(2), l=units.um(1), fingers=2)
    netlist.add("M1", nmos, d="out", g="ina", s="vss", b="vss")
    netlist.add(
        "X1",
        inverter(units.um(1), pdk),
        a="ina",
        y=no_connect("z"),
        vdd="vdd",
        vss="vss",
    )
    ports = [inp("ina"), out("out"), supply("vdd"), ground("vss")]
    return netlist.build("stated_parent", ports)


def _alone(pdk_name: str) -> NativeRows:
    """The pair above a tap, alone."""
    pdk = pdks.load(pdk_name)
    layout = Layout(_block(pdk), pdk)
    return layout.place_rows(
        row("M1", name="pair", sd="down"), tap("vss", name="ground"), gaps=[1000]
    )


def _expanded(
    text: str | Picture, stated: Sequence[Stated], native: NativeRows | None = None
) -> Expansion:
    native = native or _placed("gf180mcuD")[1]
    picture = parse(text) if isinstance(text, str) else text
    return expand(picture, native, name="stated", techniques=stated)


def _refused(
    text: str | Picture, stated: Sequence[Stated], native: NativeRows | None = None
) -> str:
    """Why expand refuses ``text`` with ``stated``."""
    try:
        _expanded(text, stated, native)
    except PictureError as error:
        return str(error)
    raise AssertionError("expand took it")


class DeclarationTest(unittest.TestCase):
    def test_a_declaration_names_what_it_states(self) -> None:
        self.assertEqual(str(shield("clk", by="vss")), 'shield("clk", by="vss")')
        self.assertEqual(str(clear("pair")), 'clear("pair")')
        self.assertEqual(str(clear("latch", "pair")), 'clear("latch", "pair")')

    def test_a_declaration_that_means_nothing_is_refused(self) -> None:
        for make, message in (
            (lambda: shield("vss", by="vss"), "a net can't shield itself"),
            (lambda: shield("", by="vss"), r'shield\("", by="vss"\): name the net to'),
            (lambda: shield("clk", by=" "), "name the net that shields it"),
            (lambda: clear(), r"clear\(\): name the rows to keep clear"),
            (lambda: clear("pair", ""), "'' names no row"),
            (lambda: clear("pair", "pair"), "names pair twice"),
        ):
            with self.subTest(message), self.assertRaisesRegex(PictureError, message):
                make()

    def test_a_spacing_reads_one_way_whichever_set_comes_first(self) -> None:
        stated = spacing(("outp", "outn"), "clk", times=2)
        self.assertEqual(str(stated), 'spacing("clk", ("outn", "outp"), times=2)')
        self.assertEqual(stated, spacing("clk", ["outn", "outp", "outn"], times=2))
        self.assertNotEqual(stated, spacing("clk", ("outn", "outp"), times=3))

    def test_a_spacing_that_means_nothing_is_refused(self) -> None:
        for make, message in (
            (lambda: spacing("clk", (), times=2), "name a net, or nets, on each side"),
            (lambda: spacing("", "out", times=2), "name a net, or nets, on each side"),
            (lambda: spacing("clk", ("clk", "out"), times=2), "clk is on both sides"),
            (lambda: spacing("clk", "out", times=1), "times=1: a whole number"),
            (lambda: spacing("clk", "out", times=0), "times=0: a whole number"),
            # Factors that aren't whole numbers are deferred.
            (
                lambda: spacing("clk", "out", times=cast(int, 2.5)),
                "times=2.5: a whole number",
            ),
            (lambda: spacing("clk", "out", times=True), "times=True: a whole number"),
        ):
            with self.subTest(message), self.assertRaisesRegex(PictureError, message):
                make()

    def test_a_picture_states_no_vias_that_keep_one_cut(self) -> None:
        # A statement of vias (`at`) is a block's parameters', which the
        # lowering checks with the vias' images; a picture's names nets.
        stated = layout_lib.single_cuts("vss", at="via.A.top", why="w")
        with self.assertRaisesRegex(
            PictureError, r"a picture states nets' single cuts whole"
        ):
            _expanded(SHIELDED, [stated])

    def test_a_picture_holds_no_gaps_equal_by_a_statement(self) -> None:
        # Its declarations hold equal the gaps that they keep each other's
        # images, which draw states (`Alike`): a picture states none itself.
        stated = layout_lib.alike(("top", "pair"), ("pair", "other"), why="w")
        self.assertIn(
            "a picture holds gaps equal by its declarations",
            _refused(SHIELDED, [stated]),
        )

    def test_a_layout_without_a_picture_states_them_too(self) -> None:
        # Layout's own, which refuse with a LayoutError, not a PictureError.
        self.assertEqual(layout_lib.shield("clk", by="vss"), shield("clk", by="vss"))
        self.assertEqual(layout_lib.clear("pair"), clear("pair"))
        self.assertEqual(
            layout_lib.spacing("clk", "out", times=2), spacing("clk", "out", times=2)
        )
        self.assertEqual(
            layout_lib.least_widths("clk", layers="m2", why="measured load"),
            least_widths("clk", layers="m2", why="measured load"),
        )
        self.assertEqual(
            layout_lib.no_end_pads("clk", layers="m2", why="measured load"),
            no_end_pads("clk", layers="m2", why="measured load"),
        )
        with self.assertRaisesRegex(PictureError, "why"):
            no_end_pads("clk", why="")
        for make in (
            lambda: layout_lib.shield("vss", by="vss"),
            layout_lib.clear,
            lambda: layout_lib.spacing("clk", "out", times=1),
        ):
            with self.assertRaises(LayoutError) as caught:
                make()
            self.assertNotIsInstance(caught.exception, PictureError)


class ShieldTest(unittest.TestCase):
    def test_columns_flanked_by_landed_shields_hold(self) -> None:
        expansion = _expanded(SHIELDED, [shield("ina", by="vss")])
        (verdict,) = expansion.techniques
        self.assertEqual(verdict.problems, ())
        self.assertEqual(str(verdict), f'shield("ina", by="vss"): holds: {ASKS}')

    def test_a_column_without_a_shield_beside_it_is_named(self) -> None:
        self.assertEqual(
            _refused(NO_RIGHT, [shield("ina", by="vss")]),
            'shield("ina", by="vss"): ina\'s column at L3C23 has no vss column on '
            f"its right ({ASKS})",
        )

    def test_another_nets_metal_nearer_than_the_shield_is_named(self) -> None:
        self.assertRegex(
            _refused(BETWEEN, [shield("ina", by="vss")]),
            "^"
            + re.escape(
                'shield("ina", by="vss"): ina\'s column at L3C23 has out\'s m3 '
                "nearest on its left, at L3C20, not a vss column ("
            ),
        )

    def test_another_nets_column_on_a_neighbouring_layer_is_named(self) -> None:
        # Between the column and its shield...
        self.assertRegex(
            _refused(BETWEEN_ABOVE, [shield("ina", by="vss")]),
            "^"
            + re.escape(
                'shield("ina", by="vss"): ina\'s column at L3C23 has x\'s m4 column '
                "between it and its vss column on its left, at L3C20 ("
            ),
        )
        # ...or over it, here drawn in an overlay.
        over = overlay(parse(SHIELDED), parse(OVER, vertical="m4"))
        self.assertRegex(
            _refused(over, [shield("ina", by="vss")]),
            "^"
            + re.escape(
                'shield("ina", by="vss"): ina\'s column at L3C23 has x\'s m4 column '
                "over it ("
            ),
        )

    def test_a_shield_that_lands_on_no_rail_is_named(self) -> None:
        self.assertRegex(
            _refused(UNLANDED, [shield("ina", by="vss")]),
            "^"
            + re.escape(
                'shield("ina", by="vss"): ina\'s column at L3C23 has vss\'s m3 on '
                "its left, at L3C17, which lands on no vss rail and isn't vss's "
                "port; ina's column at L3C23 has vss's m3 on its right, at L3C32, "
                "which lands on no vss rail and isn't vss's port ("
            ),
        )

    def test_a_shield_that_is_its_nets_port_lands(self) -> None:
        (verdict,) = _expanded(PORTED, [shield("ina", by="vss")]).techniques
        self.assertEqual(verdict.problems, ())

    def test_a_shield_lands_through_contacts_strapped_to_a_rail(self) -> None:
        # Through the collector's contacts, which the pair straps to the top
        # tap's rail, and through vss's port after the straps; each alone
        # lands it. The drawn cell holds it too.
        for pdk_name in _PDKS:
            with self.subTest(pdk_name):
                layout, native = _placed(pdk_name)
                stated = [shield("ina", by="vss")]
                for text in (STRAPPED, STRAPPED.replace(" @vss ", "      ")):
                    (verdict,) = _expanded(text, stated, native).techniques
                    self.assertEqual(verdict.problems, ())
                expansion = _expanded(STRAPPED, stated, native)
                draw(layout, expansion, native)
                layout.finish()

    def test_a_net_without_columns_has_nothing_to_shield(self) -> None:
        # out's runs are m2: a track and its feed.
        self.assertEqual(
            _refused(SHIELDED, [shield("out", by="vss")]),
            'shield("out", by="vss"): out has no column (out\'s columns, its '
            "vertical runs on m3 or above, flanked by vss's)",
        )


# What a spacing of ina from vss asks of SHIELDED, where both are drawn on
# m2 and m3.
SPACED_ASKS = (
    "ina's metal and vss's, on each layer from m2 up where both are drawn "
    "(m2, m3), at least 2 times the layer's least spacing apart"
)


def _least_gap(shapes: Sequence[Shape], a: str, b: str, layer: str) -> int:
    """The least distance between ``a``'s and ``b``'s shapes on ``layer``,
    along x or along y, as finish measures it."""
    return min(
        max(
            s.rect.x0 - f.rect.x1,
            f.rect.x0 - s.rect.x1,
            s.rect.y0 - f.rect.y1,
            f.rect.y0 - s.rect.y1,
        )
        for f in shapes
        if f.layer == layer and f.net == a
        for s in shapes
        if s.layer == layer and s.net == b
    )


class SpacingTest(unittest.TestCase):
    def test_nets_drawn_on_one_layer_hold_and_their_facing_orders_are_listed(
        self,
    ) -> None:
        expansion = _expanded(SHIELDED, [spacing("ina", "vss", times=2)])
        (verdict,) = expansion.techniques
        self.assertEqual(verdict.problems, ())
        self.assertEqual(verdict.layers, ("m2", "m3"))
        text = str(verdict)
        self.assertTrue(
            text.startswith(f'spacing("ina", "vss", times=2): holds: {SPACED_ASKS}\n'),
            text,
        )
        # A's column faces S's and T's, which the expansion orders on m3.
        self.assertRegex(
            text, r"\n  facing on m3: [^\n]*wire\.S\.[^\n]* left of wire\.A\.[^\n]*"
        )
        self.assertRegex(text, r"wire\.A\.\S+ left of wire\.T\.")
        # Into the routing IR, named as written, for the lowering.
        (ir,) = expansion.graph.spacings
        self.assertEqual(
            (ir.name, ir.a, ir.b, ir.times),
            ('spacing("ina", "vss", times=2)', ("ina",), ("vss",), 2),
        )

    def test_a_net_without_metal_from_m2_up_is_named(self) -> None:
        # y is the other row's gate, which SHIELDED doesn't draw.
        self.assertEqual(
            _refused(SHIELDED, [spacing("ina", "y", times=2)]),
            'spacing("ina", "y", times=2): y has no metal on m2 or above '
            "(ina's metal and y's, on each layer from m2 up where both are drawn, "
            "at least 2 times the layer's least spacing apart)",
        )

    def test_nets_drawn_on_no_layer_alike_are_named(self) -> None:
        # x's column over A is m4 alone.
        over = overlay(parse(SHIELDED), parse(OVER, vertical="m4"))
        self.assertEqual(
            _refused(over, [spacing("ina", "x", times=2)]),
            'spacing("ina", "x", times=2): ina and x are drawn on no layer alike '
            "(ina on m2, m3, x on m4), so nothing is kept apart (ina's metal and "
            "x's, on each layer from m2 up where both are drawn, at least 2 times "
            "the layer's least spacing apart)",
        )

    def test_the_lowering_keeps_the_distance_where_the_nets_face(self) -> None:
        # Without the statement, A stands a spacing from S and T; with it,
        # twice that, on m2 and m3 alike, in a cell as large. ina and vss
        # keep single cuts, as the subject is the distance, not the cuts:
        # their second cuts take room that the spacing moves the columns
        # into, so that with them the spacing widens the cell, and on
        # sky130A keeps some of their vias at one cut.
        for pdk_name in _PDKS:
            with self.subTest(pdk_name):
                found = {}
                for stated in ((), (spacing("ina", "vss", times=2),)):
                    layout, native = _placed(pdk_name, single=("ina", "vss"))
                    expansion = _expanded(SHIELDED, stated, native)
                    draw(layout, expansion, native)
                    layout.finish()
                    shapes = list(layout.cell.shapes)
                    found[bool(stated)] = (
                        {m: _least_gap(shapes, "ina", "vss", m) for m in ("m2", "m3")},
                        layout.cell.bbox,
                    )
                tech = layout.tech
                (plain, box), (spaced, spaced_box) = found[False], found[True]
                self.assertEqual(box, spaced_box)
                for m in ("m2", "m3"):
                    self.assertLess(plain[m], 2 * tech.space(m), plain)
                    self.assertGreaterEqual(spaced[m], 2 * tech.space(m), spaced)

    def test_a_distance_that_cant_fit_names_the_spacing_in_the_conflict(
        self,
    ) -> None:
        layout, native = _placed("gf180mcuD")
        stated = [spacing("ina", "vss", times=20)]
        expansion = _expanded(SHIELDED, stated, native)
        with self.assertRaises(ConstraintError) as caught:
            draw(layout, expansion, native)
        # A spacing keeps a room of an end pad as it keeps a pad, its words
        # naming the room (decisions/authored_routing.md, "The lowering keeps
        # the room of the end pad ...").
        self.assertRegex(
            str(caught.exception),
            r"\n  order\.\S+: \S+ \(L\d+C\d+\) (below|left of) \S+ \(L\d+C\d+\) on "
            r"m[23](, keeping the room of .+? would release)?, 5\.6 um apart on m[23] "
            r"by spacing\(\"ina\", \"vss\", times=20\): ",
        )

    def test_explain_lists_each_layers_distance_once_drawn(self) -> None:
        for pdk_name, expected in (
            ("gf180mcuD", "0.56 um on m2, 0.56 um on m3 (gf180mcuD)"),
            ("sky130A", "0.28 um on m2, 0.6 um on m3 (sky130A)"),
        ):
            with self.subTest(pdk_name):
                layout, native = _placed(pdk_name)
                stated = [spacing("ina", "vss", times=2)]
                with explaining():
                    expansion = _expanded(SHIELDED, stated, native)
                    with self.assertRaises(Explained) as caught:
                        draw(layout, expansion, native)
                (verdict,) = caught.exception.expansion.techniques
                self.assertEqual(verdict.distance_text(), expected)
                self.assertIn(
                    f'  spacing("ina", "vss", times=2): holds: {SPACED_ASKS}\n'
                    f"    {expected}\n    facing on m2: ",
                    caught.exception.expansion.explain(),
                )


class ClearTest(unittest.TestCase):
    def test_rows_with_only_their_own_metal_hold(self) -> None:
        # vss's columns S and T, the pair's bulk's and its sources', may
        # stand over it; with the tap above, so may ina's track.
        expansion = _expanded(
            SHIELDED, [clear("pair"), clear("top", "pair"), clear("pair", "other")]
        )
        self.assertEqual([v.problems for v in expansion.techniques], [(), (), ()])
        self.assertEqual(
            str(expansion.techniques[0]),
            'clear("pair"): holds: pair\'s brackets, L8C13–35, hold the metal of '
            "ina, out and vss only, the rows' devices' terminals and bulks and "
            "their taps' nets",
        )
        self.assertEqual(
            str(expansion.techniques[1]),
            'clear("top", "pair"): holds: the brackets of top and pair and the '
            "lines between them, L1–8C13–35, hold the metal of ina, out and vss "
            "only, the rows' devices' terminals and bulks and their taps' nets",
        )

    def test_another_nets_metal_within_the_brackets_is_named(self) -> None:
        self.assertEqual(
            _refused(OVER_PAIR, [clear("pair")]),
            "clear(\"pair\"): x's m3 column at L8C25 is within pair's brackets "
            "(pair's brackets, L8C13–35, hold the metal of ina, out and vss only, "
            "the rows' devices' terminals and bulks and their taps' nets)",
        )
        # The other row's own drain may.
        expansion = _expanded(OVER_PAIR, [clear("other")])
        self.assertEqual(expansion.techniques[0].problems, ())

    def test_a_via_or_a_bend_of_another_net_within_the_brackets_is_named(
        self,
    ) -> None:
        # Next to the bracket, with their runs outside the pair's lines.
        native = _alone("gf180mcuD")
        for text, what in ((VIA_WITHIN, "via"), (BEND_WITHIN, "m2 bend")):
            with self.subTest(what):
                self.assertRegex(
                    _refused(text, [clear("pair")], native),
                    "^"
                    + re.escape(
                        f"clear(\"pair\"): x's {what} at L2C21 is within pair's "
                        "brackets (pair's brackets, L2C13–21, "
                    ),
                )

    def test_rows_that_cant_be_kept_clear_are_named(self) -> None:
        for stated, message in (
            (clear("load"), "no row named load; the rows are top, pair, other"),
            (
                clear("top", "other"),
                "its rows aren't next to each other, as pair is between them; "
                "name every row from the first to the last",
            ),
            (clear("top"), "its rows hold no transistors, whose diffusion it keeps"),
        ):
            with self.subTest(str(stated)):
                self.assertRegex(
                    _refused(SHIELDED, [stated]),
                    "^" + re.escape(f"{stated}: {message}"),
                )


class ExplainTest(unittest.TestCase):
    def test_explain_lists_each_statement_and_whether_it_holds(self) -> None:
        _, native = _placed("gf180mcuD")
        stated = [shield("ina", by="vss"), clear("pair")]
        with explaining():
            expansion = expand(
                parse(OVER_PAIR), native, name="stated", techniques=stated
            )
        text = expansion.explain()
        self.assertIn(
            f'\nTechniques:\n  shield("ina", by="vss"): holds: {ASKS}\n'
            "  clear(\"pair\"): doesn't hold: pair's brackets, L8C13–35, hold the "
            "metal of ina, out and vss only, the rows' devices' terminals and bulks "
            "and their taps' nets, but\n"
            "    x's m3 column at L8C25 is within pair's brackets\n"
            "Orders generated: ",
            text,
        )
        self.assertIn(
            "\nTechniques: none stated\n",
            expand(parse(OVER_PAIR), native, name="stated").explain(),
        )

    def test_explain_says_what_g13s_opt_outs_ask(self) -> None:
        _, native = _placed("gf180mcuD")
        stated = [
            least_widths(("ina", "out"), layers="m3", why="measured gate load"),
            no_end_pads(why="measured coupling"),
        ]
        with explaining():
            expansion = expand(
                parse(OVER_PAIR), native, name="stated", techniques=stated
            )
        text = expansion.explain()
        self.assertIn(
            "holds: ina and out's metal lines on m3 kept at their least width, "
            "not widened by G13, as measured gate load\n",
            text,
        )
        self.assertIn(
            "holds: every net's cuts at the ends of narrow lines on every layer "
            "left without G13's end pads, as measured coupling\n",
            text,
        )

    def test_explain_compares_a_spacings_distances_between_pdks(self) -> None:
        explained: dict[str, Expansion | str] = {}
        for pdk_name in _PDKS:
            layout, native = _placed(pdk_name)
            with explaining():
                stated = [spacing("ina", "vss", times=2)]
                expansion = _expanded(SHIELDED, stated, native)
                with self.assertRaises(Explained) as caught:
                    draw(layout, expansion, native)
            explained[pdk_name] = caught.exception.expansion
        self.assertIn(
            '\n  spacing("ina", "vss", times=2): 0.56 um on m2, 0.56 um on m3 '
            "(gf180mcuD); 0.28 um on m2, 0.6 um on m3 (sky130A)\n",
            explain.between(explained),
        )
        # Where the distances are the same, nothing is listed.
        same = {"one": explained["gf180mcuD"], "other": explained["gf180mcuD"]}
        self.assertNotIn("spacing(", explain.between(same))

    def test_explain_says_on_which_pdks_a_statement_is_made(self) -> None:
        # A layout may state a technique on one PDK only, as a width that a
        # PDK's parameters give: explain says where it isn't stated, and
        # where a statement without distances is.
        explained: dict[str, Expansion | str] = {}
        for pdk_name in _PDKS:
            layout, native = _placed(pdk_name)
            with explaining():
                stated: list[Stated] = []
                if pdk_name == "gf180mcuD":
                    stated = [spacing("ina", "vss", times=2), clear("pair")]
                expansion = _expanded(SHIELDED, stated, native)
                with self.assertRaises(Explained) as caught:
                    draw(layout, expansion, native)
            explained[pdk_name] = caught.exception.expansion
        between = explain.between(explained)
        self.assertIn(
            '\n  spacing("ina", "vss", times=2): 0.56 um on m2, 0.56 um on m3 '
            "(gf180mcuD); not stated (sky130A)\n",
            between,
        )
        self.assertIn(
            '\n  clear("pair"): stated (gf180mcuD); not stated (sky130A)\n', between
        )

    def test_draw_refuses_what_the_layout_cant_hold_even_while_explaining(
        self,
    ) -> None:
        # Else explain would list a shield by a net that isn't a supply as
        # holding, where the picture draws it.
        layout, native = _placed("gf180mcuD")
        stated = [shield("ina", by="out")]
        with explaining():
            expansion = expand(parse(SHIELDED), native, name="s", techniques=stated)
            with self.assertRaisesRegex(
                LayoutError, "out is not a supply or ground port"
            ):
                draw(layout, expansion, native)


class FinishTest(unittest.TestCase):
    """The statements hold whoever drew the cell: draw states them, and
    finish checks the drawn cell against them."""

    def _drawn(self, pdk_name: str) -> tuple[Layout, NativeRows]:
        layout, native = _placed(pdk_name)
        stated = [shield("ina", by="vss"), clear("pair")]
        expansion = expand(parse(SHIELDED), native, name="stated", techniques=stated)
        draw(layout, expansion, native)
        return layout, native

    def test_the_drawn_cell_holds_what_the_picture_states(self) -> None:
        for pdk_name in _PDKS:
            with self.subTest(pdk_name):
                layout, _ = self._drawn(pdk_name)
                layout.finish()

    def test_metal_of_another_net_between_a_column_and_its_shield(self) -> None:
        for pdk_name in _PDKS:
            with self.subTest(pdk_name):
                layout, _ = self._drawn(pdk_name)
                victim = _column(layout.cell.shapes, "ina")
                right = _beside(layout.cell.shapes, victim, "vss")
                grid = layout.tech.grid
                between = Rect(victim.x1 + grid, victim.y0, right.x0 - grid, victim.y1)
                layout.cell.add("m3", between, "out")
                with self.assertRaisesRegex(
                    LayoutError,
                    re.escape(
                        'shield("ina", by="vss"): ina\'s m3 column at x = '
                        f"{victim.cx / 1000:g} um has out's m3 nearest on its right, "
                        f"at x = {between.cx / 1000:g} um, from y = "
                    ),
                ):
                    layout.finish()

    def test_another_nets_column_on_a_neighbouring_layer(self) -> None:
        # Over the column, or between it and its shield, on m4.
        for pdk_name in _PDKS:
            with self.subTest(pdk_name):
                layout, _ = self._drawn(pdk_name)
                shapes, grid = list(layout.cell.shapes), layout.tech.grid
                victim = _column(shapes, "ina")
                right = _beside(shapes, victim, "vss")
                column = f'shield("ina", by="vss"): ina\'s m3 column at x = {victim.cx / 1000:g} um'
                stated = [techniques.Shielded("ina", "vss")]
                over = [*shapes, Shape("m4", victim, "out")]
                self.assertEqual(
                    techniques.unshielded_columns(
                        layout.tech, over, layout.cell.pins, stated
                    ),
                    [
                        f"{column} has out's m4 column over it from y = "
                        f"{victim.y0 / 1000:g} to {victim.y1 / 1000:g} um"
                    ],
                )
                gap = Rect(victim.x1 + grid, victim.y0, right.x0 - grid, victim.y1)
                layout.cell.add("m4", gap, "x")
                with self.assertRaisesRegex(
                    LayoutError,
                    re.escape(
                        f"{column} has x's m4 column between it and vss's m3 on its "
                        "right, from y = "
                    ),
                ):
                    layout.finish()

    def test_a_shield_missing_far_or_cut_off_from_its_rail_and_pin(self) -> None:
        for pdk_name in _PDKS:
            with self.subTest(pdk_name):
                layout, _ = self._drawn(pdk_name)
                tech, shapes, pins = (
                    layout.tech,
                    list(layout.cell.shapes),
                    layout.cell.pins,
                )
                stated = [techniques.Shielded("ina", "vss")]
                self.assertEqual(
                    techniques.unshielded_columns(tech, shapes, pins, stated), []
                )
                # Without the shield's column on the right, T.
                victim = _column(shapes, "ina")
                right = _beside(shapes, victim, "vss")
                t = right.x0 + right.x1

                def of_t(s: Shape) -> bool:
                    return (
                        s.layer == "m3"
                        and s.net == "vss"
                        and s.rect.x0 + s.rect.x1 == t
                    )

                missing = [s for s in shapes if not of_t(s)]
                found = techniques.unshielded_columns(tech, missing, pins, stated)
                self.assertTrue(
                    any("has no m3 on its right" in problem for problem in found),
                    found,
                )
                # On gf180mcuD, the pad on m3 of V's via to the line that
                # joins it to S and T, its two cuts one above the other,
                # reaches into A's span, further right than a shield stands.
                for problem in found:
                    self.assertRegex(
                        problem,
                        r"^shield\(\"ina\", by=\"vss\"\): ina's m3 column at x = \S+ "
                        r"um has (no m3 on its right from y = \S+ to \S+ um, where "
                        r"vss's should be|vss's m3 on its right, at x = \S+ um, from "
                        r"y = \S+ to \S+ um, \S+ um from it, where another m3 wire "
                        r"fits between \(from \S+ um\))$",
                    )
                # T moved right by room for another wire, landed by a pin.
                room = tech.width("m3") + 2 * tech.space("m3")
                moved = [
                    Shape(
                        s.layer,
                        Rect(s.rect.x0 + room, s.rect.y0, s.rect.x1 + room, s.rect.y1),
                        s.net,
                    )
                    if of_t(s)
                    else s
                    for s in shapes
                ]
                far = Rect.bounding(
                    s.rect for s, was in zip(moved, shapes, strict=True) if of_t(was)
                )
                found = techniques.unshielded_columns(
                    tech, moved, [*pins, Pin("vss", "m3", far)], stated
                )
                self.assertTrue(found, found)
                for problem in found:
                    self.assertRegex(
                        problem,
                        r"has vss's m3 on its right, at x = \S+ um, from y = \S+ to "
                        r"\S+ um, \S+ um from it, where another m3 wire fits between "
                        rf"\(from {room / 1000:g} um\)$",
                    )
                # Without the vias that land the shields on the top tap's
                # rail, the shields are vss's through the rows' sources, which
                # aren't strapped to a rail, and V, vss's pin, alone.
                tap = next(s.rect for s in shapes if s.layer == "tap")
                unlanded = [
                    s
                    for s in shapes
                    if not (tech.is_cut(s.layer) and s.rect.overlaps(tap))
                ]
                self.assertEqual(
                    techniques.unshielded_columns(tech, unlanded, pins, stated), []
                )
                found = techniques.unshielded_columns(tech, unlanded, (), stated)
                self.assertEqual(len(found), 2, found)
                for problem, side in zip(found, ("left", "right"), strict=True):
                    self.assertRegex(
                        problem,
                        f"has vss's m3 on its {side}, .* which joins neither vss's "
                        "tap rail nor its pin through metal$",
                    )

    def test_metal_nearer_than_a_spacing_asks(self) -> None:
        # A vss strip just right of A's column, a spacing from it, where the
        # spacing asks for twice that.
        for pdk_name in _PDKS:
            with self.subTest(pdk_name):
                layout, native = _placed(pdk_name)
                stated = [spacing("ina", "vss", times=2)]
                draw(layout, _expanded(SHIELDED, stated, native), native)
                tech = layout.tech
                victim = _column(layout.cell.shapes, "ina")
                space = tech.space("m3")
                near = Rect(
                    victim.x1 + space,
                    victim.y0,
                    victim.x1 + space + tech.width("m3"),
                    victim.y0 + tech.width("m3"),
                )
                layout.cell.add("m3", near, "vss")
                with self.assertRaisesRegex(
                    LayoutError,
                    re.escape('spacing("ina", "vss", times=2): ina\'s m3 at ')
                    + r"\(\S+, \S+\)-\(\S+, \S+\) um and vss's at "
                    + re.escape(
                        f"({near.x0 / 1000:g}, {near.y0 / 1000:g})-({near.x1 / 1000:g}, "
                        f"{near.y1 / 1000:g}) um are {space / 1000:g} um apart, less "
                        f"than {2 * space / 1000:g} um, 2 times m3's least spacing"
                    ),
                ):
                    layout.finish()

    def test_a_spacing_of_nets_without_metal_from_m2_up_is_named(self) -> None:
        layout, _ = _placed("gf180mcuD")
        tech = layout.tech
        shapes = [
            Shape("m1", Rect(0, 0, 1000, 280), "a"),
            Shape("m3", Rect(0, 0, 280, 1000), "b"),
        ]
        self.assertEqual(
            techniques.unspaced_nets(tech, shapes, [techniques.spaced("a", "b", 2)]),
            [
                'spacing("a", "b", times=2): a has no metal on m2, m3, m4, m5 to '
                "keep apart"
            ],
        )
        # Nor are two sets that are never on one layer, a on m2 and b on m3.
        shapes[0] = Shape("m2", Rect(0, 0, 1000, 280), "a")
        self.assertEqual(
            techniques.unspaced_nets(tech, shapes, [techniques.spaced("a", "b", 2)]),
            [
                'spacing("a", "b", times=2): a and b have metal on no layer alike '
                "(m2, against m3), so it keeps nothing apart"
            ],
        )

    def test_metal_of_a_placed_block_nearer_than_a_spacing_asks(self) -> None:
        # The inverter's vdd and y, which the parent names z, nearer than 20
        # times the spacing within the inverter's cell.
        pdk = pdks.load("gf180mcuD")
        block = _parent(pdk)
        layout = Layout(block, pdk, child_cells.drawn(block, pdk, [inverter_layout]))
        layout.place_rows(
            row("M1", name="pair", sd="down"), tap("vss", name="ground"), gaps=[1000]
        )
        layout.state(spacing("vdd", "z", times=20))
        layout.instance("X1")
        with self.assertRaisesRegex(
            LayoutError,
            r'spacing\("vdd", "z", times=20\): (vdd|z)\'s m\d at \(.*?\)-\(.*?\) um '
            r"and (vdd|z)'s at \(.*?\)-\(.*?\) um are \S+ um apart, less than \S+ "
            "um, 20 times",
        ):
            layout.finish()

    def test_metal_of_another_net_over_a_row_kept_clear(self) -> None:
        for pdk_name in _PDKS:
            with self.subTest(pdk_name):
                layout, native = self._drawn(pdk_name)
                layout.cell.add("m4", native.rows[1].active, "y")
                with self.assertRaisesRegex(
                    LayoutError,
                    re.escape('clear("pair"): m4 of y crosses its span, its rows\' '),
                ):
                    layout.finish()

    def test_metal_of_a_placed_block_over_a_row_kept_clear(self) -> None:
        # The inverter's z and vdd, which aren't the pair's nets, as the
        # parent names them: centred on the pair, the span holds the
        # inverter's m3 columns of them, between its rows, beside its gates'
        # straps of a, which the parent names ina, the pair's net.
        pdk = pdks.load("gf180mcuD")
        block = _parent(pdk)
        layout = Layout(block, pdk, child_cells.drawn(block, pdk, [inverter_layout]))
        native = layout.place_rows(
            row("M1", name="pair", sd="down"), tap("vss", name="ground"), gaps=[1000]
        )
        layout.state(clear("pair"))
        child = layout.instance("X1")
        pair, box = native.rows[0].active, child.cell.bbox
        grid = layout.tech.grid
        child.move((pair.cx - box.cx) // grid * grid, (pair.cy - box.cy) // grid * grid)
        with self.assertRaisesRegex(
            LayoutError,
            re.escape('clear("pair"): m3 of vdd and z crosses its span, its rows\''),
        ):
            layout.finish()


class StateTest(unittest.TestCase):
    def test_the_layout_refuses_what_it_cant_hold(self) -> None:
        layout, _ = _placed("gf180mcuD", vdd=True)
        for stated, message in (
            (
                techniques.Shielded("ina", "out"),
                'shield("ina", by="out"): out is not a supply or ground port',
            ),
            (techniques.Cleared(("load",)), 'clear("load"): no row named load'),
            (techniques.Shielded("vss", "vss"), "a net can't shield itself"),
        ):
            with (
                self.subTest(str(stated)),
                self.assertRaisesRegex(LayoutError, re.escape(message)),
            ):
                layout.state(stated)

    def test_a_net_is_shielded_by_one_net(self) -> None:
        layout, _ = _placed("gf180mcuD", vdd=True)
        layout.state(shield("ina", by="vss"))
        layout.state(shield("ina", by="vss"))
        message = 'shield("ina", by="vdd"): ina is already shielded by vss'
        with self.assertRaisesRegex(LayoutError, re.escape(message)):
            layout.state(shield("ina", by="vdd"))
        message = 'shield("out", by="vdd"): out is already shielded by vss'
        with self.assertRaisesRegex(LayoutError, re.escape(message)):
            layout.state(shield("out", by="vss"), shield("out", by="vdd"))

    def test_a_spacing_names_the_schematics_nets(self) -> None:
        layout, _ = _placed("gf180mcuD")
        message = 'spacing("clk", "ina", times=2): clk is not a net of stated'
        with self.assertRaisesRegex(LayoutError, re.escape(message)):
            layout.state(spacing("ina", "clk", times=2))

    def test_a_net_isnt_spaced_from_its_own_shield(self) -> None:
        # In either order, and in one call; another net may be spaced from
        # the shield.
        message = (
            'spacing("ina", "vss", times=2): vss shields ina (shield("ina", '
            'by="vss")) within room for another wire of it, which a spacing of '
            "the two contradicts once it asks for that room (from 3 times the "
            "least spacing, where a layer's wires are as wide as its spacing) and "
            "short of it narrows: state one or the other"
        )
        for first, second in (
            ((shield("ina", by="vss"),), (spacing("ina", "vss", times=2),)),
            ((spacing("ina", "vss", times=2),), (shield("ina", by="vss"),)),
            ((), (shield("ina", by="vss"), spacing(("ina", "out"), "vss", times=2))),
        ):
            with self.subTest(first=first, second=second):
                layout, _ = _placed("gf180mcuD")
                layout.state(*first)
                expected = (
                    message.replace(
                        'spacing("ina", "vss"', 'spacing(("ina", "out"), "vss"'
                    )
                    if not first
                    else message
                )
                with self.assertRaisesRegex(LayoutError, re.escape(expected)):
                    layout.state(*second)
        layout, _ = _placed("gf180mcuD")
        layout.state(shield("ina", by="vss"), spacing("out", "vss", times=2))
        # A shielded net that sorts after its shield, x after vdd.
        layout, _ = _placed("gf180mcuD", vdd=True)
        layout.state(shield("x", by="vdd"))
        with self.assertRaisesRegex(
            LayoutError,
            re.escape('spacing("vdd", "x", times=2): vdd shields x ('),
        ):
            layout.state(spacing("x", "vdd", times=2))
        # The routing IR's spacing, which the lowering keeps, too.
        layout, native = _placed("gf180mcuD")
        layout.state(shield("ina", by="vss"))
        graph = replace(
            _expanded(SHIELDED, [], native).graph,
            spacings=(Spacing("apart", ("ina",), ("vss",), 2),),
        )
        with self.assertRaisesRegex(
            LayoutError,
            re.escape('spacing apart: spacing("ina", "vss", times=2): vss shields ina'),
        ):
            apply_lowering(layout, graph, native.pins, objects_of(native))
        # A picture that states both is refused when drawn.
        layout, native = _placed("gf180mcuD")
        stated = [shield("ina", by="vss"), spacing("ina", "vss", times=2)]
        expansion = _expanded(SHIELDED, stated, native)
        with self.assertRaisesRegex(LayoutError, re.escape(message)):
            draw(layout, expansion, native)

    def test_it_states_none_of_them_if_one_cant_hold(self) -> None:
        layout, native = _placed("gf180mcuD")
        with self.assertRaisesRegex(LayoutError, "no row named load"):
            layout.state(clear("pair"), clear("load"))
        # So finish doesn't check the pair kept clear.
        expansion = expand(parse(SHIELDED), native, name="stated")
        draw(layout, expansion, native)
        layout.cell.add("m4", native.rows[1].active, "y")
        with self.assertRaises(LayoutError) as caught:
            layout.finish()
        self.assertNotIn("clear(", str(caught.exception))

    def test_only_on_native_rows_before_finish(self) -> None:
        pdk = pdks.load("gf180mcuD")
        message = "state techniques after place_rows"
        with self.assertRaisesRegex(LayoutError, message):
            Layout(_block(pdk), pdk).state(clear("pair"))
        layout, native = _placed("gf180mcuD")
        draw(layout, expand(parse(SHIELDED), native, name="stated"), native)
        layout.finish()
        with self.assertRaisesRegex(LayoutError, "is finished and can't change"):
            layout.state(clear("pair"))


def _column(shapes: Sequence[Shape], net: str) -> Rect:
    """``net``'s m3 column: its shapes on m3, joined."""
    return Rect.bounding(s.rect for s in shapes if s.layer == "m3" and s.net == net)


def _beside(shapes: Sequence[Shape], column: Rect, by: str) -> Rect:
    """``by``'s nearest m3 right of ``column``."""
    return min(
        (
            s.rect
            for s in shapes
            if s.layer == "m3" and s.net == by and s.rect.x0 >= column.x1
        ),
        key=lambda r: r.x0,
    )


if __name__ == "__main__":
    unittest.main()
