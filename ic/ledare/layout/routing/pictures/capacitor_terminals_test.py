"""A capacitor row's labels in a picture (pictures.md, "Passive
terminals"): its capacitor's terminals by the schematic's names
(``CC.a``), on any of its row's lines, which a run on their metal starts
at and a via lands on from above only, as the bottom plate is below them;
the lowering's space between the plate and other metal of its layer; and
what the layout makes of capacitor rows (`Layout.place_rows`)."""

from __future__ import annotations

import unittest
from collections.abc import Sequence

from ic.ledare import units
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import (
    Layout,
    LayoutError,
    NativeRows,
    capacitors,
    clear,
    row,
    tap,
)
from ic.ledare.layout.routing import Design, Unproven
from ic.ledare.layout.routing import graph as core
from ic.ledare.layout.routing.lowering import apply_lowering
from ic.ledare.layout.routing.pictures import (
    Expansion,
    Picture,
    PictureError,
    Symmetry,
    draw,
    expand,
    parse,
)
from ic.ledare.layout.routing.pictures.capacitor_cases import (
    AMONG_GF180MCUD,
    AMONG_SKY130A,
    CASES,
    OVER_GF180MCUD,
    OVER_SKY130A,
    over,
)
from ic.ledare.layout.routing.pictures.sources import Source
from ic.ledare.layout.routing.pictures.testing import (
    Composition,
    edit_outcomes,
    summary,
)
from ic.ledare.pdk import pdk as pdks
from ic.ledare.schematic.intents import Symmetric
from ic.ledare.schematic.schematic import Block, Netlist, ground, inout

_PDKS = ("gf180mcuD", "sky130A")

# What explain lists of the capacitor's and the resistor's terminals of the
# capacitor over a resistor on gf180mcuD: left to right, each with its net
# and the label that takes it.
OVER_CONTACTS = """\
  cc terminal
      -3.53  CC.b (out)  L4C23 CC.b
       0.00  CC.a (z)    L3C37 CC.a
  rz terminal
       0.00  RZ.a (x)  L7C31 RZ.a
       0.00  RZ.b (z)  L6C36 RZ.b"""


def _placed(name: str, pdk_name: str = "gf180mcuD") -> tuple[Layout, NativeRows]:
    pdk = pdks.load(pdk_name)
    layout = Layout(CASES[name].block(pdk), pdk)
    return layout, CASES[name].place(layout)


def _expanded(name: str, pdk: str = "gf180mcuD", text: str | None = None) -> Expansion:
    _, native = _placed(name, pdk)
    picture = parse(CASES[name].texts[pdk] if text is None else text)
    return expand(picture, native, name=name)


def _edited(text: str, line: int, old: str, new: str) -> str:
    """``text`` with ``old`` on its line ``line`` (the header's 0) replaced
    by ``new``, as long."""
    lines = text.strip("\n").splitlines()
    assert old in lines[line], (lines[line], old)
    lines[line] = lines[line].replace(old, new, 1)
    return "\n".join(lines)


def _apart(a: Rect, b: Rect) -> int:
    """How far apart two rectangles are, along the axis that parts them
    more; negative where they overlap."""
    return max(a.x0 - b.x1, b.x0 - a.x1, a.y0 - b.y1, b.y0 - a.y1)


def _plate(layout: Layout) -> Shape:
    """The capacitor's bottom plate among the layout's shapes: on its
    layer, under the top plate."""
    (rules,) = layout.tech.rules.capacitors
    (top,) = [s.rect for s in layout.cell.shapes if s.layer == rules.plate]
    (plate,) = [
        s
        for s in layout.cell.shapes
        if s.layer == rules.bottom and s.rect.contains(top)
    ]
    return plate


class ExpandTest(unittest.TestCase):
    def test_a_run_starts_at_each_terminal_on_its_metal(self) -> None:
        # The terminals' labels stand on either of the row's lines, and the
        # run that touches each starts at a pin of its terminal, on the
        # metal above the bottom plate.
        for pdk, metal in (("gf180mcuD", "m5"), ("sky130A", "m4")):
            with self.subTest(pdk=pdk):
                expansion = _expanded("over", pdk)
                pins = {
                    n.name: n.source
                    for n in expansion.graph.nodes
                    if isinstance(n, core.Pin)
                }
                starts = sorted(
                    (pins[end], s.layer)
                    for s in expansion.graph.segments
                    for end in (s.start, s.end)
                    if end in pins and pins[end].startswith("cc.")
                )
                self.assertEqual(starts, [("cc.CC.a", metal), ("cc.CC.b", metal)])
                labels = {
                    lb.text: lb.line
                    for lb in parse(CASES["over"].texts[pdk]).labels
                    if lb.kind == "terminal"
                }
                self.assertEqual((labels["CC.a"], labels["CC.b"]), (2, 3))

    def test_explain_lists_the_terminals_among_the_contacts(self) -> None:
        text = _expanded("over").explain("gf180mcuD")
        listing = text.split("\nContacts on gf180mcuD, left to right: ")[1]
        listing = listing.split("\nClaims that the contacts contradict")[0]
        self.assertEqual(listing.split("\n", 1)[1], OVER_CONTACTS)

    def test_what_a_capacitor_label_cant_say(self) -> None:
        # Line 4 of the capacitor over a resistor holds CC.b's run from
        # out's via; line 3 holds CC.a, whose run goes down to the
        # resistor's terminal. Line 5 of the capacitor among the rows holds
        # both, CC.a's run to out's column.
        sky = OVER_SKY130A
        gf = OVER_GF180MCUD
        for name, pdk, text, message in (
            (
                "over",
                "sky130A",
                _edited(sky, 4, "•┅┅┅┅┅┅┅[┅CC.b", "•═══════[•CC.b"),
                "the via that lands on CC.b goes up from its metal, m4, but m3 "
                "meets it, below, where the capacitor's bottom plate is: draw a "
                "run on m4 from CC.b out of cc, and the via beyond it",
            ),
            (
                "over",
                "sky130A",
                _edited(sky, 4, "•┅┅┅┅┅┅┅[┅CC.b", "•┄┄┄┄┄┄┄[•CC.b"),
                "no via lands on CC.b: its m4, over the bottom plate's cuts, is "
                "only as wide as their enclosure, narrower than a via's pad: draw "
                "a run on m4 from CC.b out of cc, and the via beyond it",
            ),
            (
                "over",
                "gf180mcuD",
                _edited(gf, 4, "•┄┄┄┄┄┄┄[┄CC.b", "•┄┄┄┄┄┄┄[•CC.b"),
                "no via lands on CC.b: its m5, over the bottom plate's cuts",
            ),
            (
                "among",
                "gf180mcuD",
                _edited(AMONG_GF180MCUD, 5, "CC.a┄┄]", "CC.a•┄]"),
                "a landing on CC.a joins m5 alone, which a via can't: no metal "
                "is above it: draw a run on m5 from CC.a instead",
            ),
            (
                "over",
                "sky130A",
                _edited(sky, 4, "•┅┅┅┅┅┅┅[┅CC.b", "•═══════[═CC.b"),
                "a run that touches CC.b starts at the terminal, on its metal, "
                "m4, not m3: draw it on m4$",
            ),
            (
                "over",
                "sky130A",
                _edited(_edited(sky, 4, "┇", "║"), 5, "┇", "║"),
                "a run that touches CC.a starts at the terminal, on its metal, "
                "m4, not m3: draw it on m4, or land on it with a via from m4 up$",
            ),
            (
                "over",
                "gf180mcuD",
                _edited(gf, 3, "[               CC.a", "[── out ──      CC.a"),
                "cc is a row of a capacitor, which has no rail: draw none on its lines",
            ),
            (
                "over",
                "gf180mcuD",
                _edited(gf, 3, "CC.a", "CX.a"),
                "cc has no terminal CX.a: it draws CC, each with terminals a and b",
            ),
            (
                "among",
                "gf180mcuD",
                _edited(AMONG_GF180MCUD, 5, "CC.a┄┄]┄┄┄┄┄•", "CC.a  ]     •"),
                "CC.a touches nothing",
            ),
        ):
            with self.subTest(message=message):
                with self.assertRaisesRegex(PictureError, message):
                    _expanded(name, pdk, text)

    def test_a_via_lands_on_terminal_a_from_above(self) -> None:
        # On SKY130, whose m5 is above the terminals' m4, a via lands on
        # CC.a's pad over the top plates, and the layout finishes.
        text = _edited(AMONG_SKY130A, 5, "CC.a┅┅]┅┅┅┅┅•", "CC.a•┄]┄┄┄┄┄•")
        layout, native = _placed("among", "sky130A")
        expansion = expand(parse(text), native, name="among")
        nodes = {n.name: n for n in expansion.graph.nodes}
        landing = nodes["cc.CC.a.landing"]
        assert isinstance(landing, core.Via)
        self.assertEqual((landing.bottom, landing.top), ("m4", "m5"))
        draw(layout, expansion, native)
        layout.finish()

    def test_a_terminal_is_a_passive_rows(self) -> None:
        text = _edited(CASES["among"].texts["gf180mcuD"], 3, "[ vdd.sd↑ ", "[ MP.a•   ")
        with self.assertRaisesRegex(
            PictureError,
            "MP.a names a passive device's terminal, but pmos is no passive row",
        ):
            _expanded("among", "gf180mcuD", text)


class DrawTest(unittest.TestCase):
    def test_the_bottom_plate_keeps_its_space(self) -> None:
        # Other nets' shapes on the bottom plate's layer stand the capacitor
        # rules' space from it:
        # the row's own space (NativeRows.object_spaces), which the orders
        # against its bound keep, holds them there.
        for pdk in _PDKS:
            for name in CASES:
                with self.subTest(pdk=pdk, case=name):
                    layout, native = _placed(name, pdk)
                    draw(
                        layout,
                        expand(CASES[name].routing(pdk), native, name=name),
                        native,
                    )
                    layout.finish()
                    (rules,) = layout.tech.rules.capacitors
                    plate = _plate(layout)
                    others = [
                        s.rect
                        for s in layout.cell.shapes
                        if s.layer == rules.bottom and s.net != plate.net
                    ]
                    self.assertTrue(others)
                    nearest = min(_apart(r, plate.rect) for r in others)
                    self.assertGreaterEqual(nearest, rules.space_nm)

    def test_without_its_space_the_proof_refuses_unrelated_metal(self) -> None:
        # Without the row's own space, SKY130's unrelated m3 column is
        # too close. GF's nearest via is on the plate's own net and may join.
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                layout, native = _placed("over", pdk)
                expansion = expand(CASES["over"].routing(pdk), native, name="over")
                if pdk == "sky130A":
                    with self.assertRaisesRegex(
                        Unproven,
                        r"wire.X.top-rz\+1 \(m3, x\) and row.cc \(m3, out\) lack a "
                        "proven separation of 1.2 um from a MIM capacitor's bottom "
                        "plate on another net",
                    ):
                        apply_lowering(
                            layout,
                            expansion.graph,
                            native.pins,
                            native.objects,
                            native.object_layers,
                        )
                else:
                    apply_lowering(
                        layout,
                        expansion.graph,
                        native.pins,
                        native.objects,
                        native.object_layers,
                    )

    def test_the_plate_s_space_widens_a_gap(self) -> None:
        # On sky130A, CC.a's m4 run ending at a via on the line below the
        # row, and an m3 column from it down to RZ.b, put the via's m3 pad
        # under the plate: the routing widens the gap between the rows
        # until the pad stands the plate's space below it.
        lines = OVER_SKY130A.strip("\n").splitlines()
        column = lines[5].index("┇")
        lines[5] = lines[5][:column] + "•" + lines[5][column + 1 :]
        lines.insert(6, lines[5].replace("•", "║"))
        layout, native = _placed("over", "sky130A")
        placed = native.rows[0].envelope.y0 - native.rows[1].envelope.y1
        draw(layout, expand(parse("\n".join(lines)), native, name="over"), native)
        layout.finish()
        widened = layout.native_rows
        assert widened is not None
        gap = widened.rows[0].envelope.y0 - widened.rows[1].envelope.y1
        self.assertEqual((placed, gap), (1200, 1385))
        plate = _plate(layout)
        others = [
            s.rect for s in layout.cell.shapes if s.layer == "m3" and s is not plate
        ]
        self.assertEqual(min(_apart(r, plate.rect) for r in others), 1200)

    def test_a_via_down_from_terminal_b_is_refused_on_the_plate(self) -> None:
        # The plate's space is for other nets (above), but its own net's
        # metal that the routing doesn't join to it keeps the layer's: a via
        # at CC.b, whose terminal is the m4 over the plate's cuts, joins the
        # terminal, not the plate below it, which no pin of the routing is
        # on. Its m3 pad, on the plate, and its via3 cut, among the plate's
        # cuts, which the solve may stand it nearer than their space, lack a
        # separation from them (decisions/authored_routing.md, "The lowering
        # fills the gap between two shapes of one net ...").
        layout, native = _placed("over", "sky130A")
        design = Design("joined")
        pin = design.pin("b", source="cc.CC.b")
        design.via("down", bottom="m3", top="m4", at=pin)
        with self.assertRaisesRegex(
            Unproven,
            r"down \(via3, out\) and native\.cc\.CC\.b \(via3, out\) lack a "
            "proven separation, as shapes of one net that the routing doesn't "
            "join on via3",
        ) as raised:
            apply_lowering(
                layout,
                design.finish().graph(),
                native.pins,
                native.objects,
                native.object_layers,
                native.object_spaces,
            )
        self.assertIn(
            ("down", "m3", "row.cc", "m3"),
            {
                (lack.first, lack.first_layer, lack.second, lack.second_layer)
                for lack in raised.exception.lacks
            },
        )

    def test_an_objects_own_space_is_on_a_metal_that_it_stands_for(self) -> None:
        layout, native = _placed("over", "sky130A")
        expansion = expand(CASES["over"].routing("sky130A"), native, name="over")
        for spaces, message in (
            ({"row.none": {"m3": 1200}}, "row.none: spaces need an object"),
            ({"row.cc": {}}, "row.cc: spaces need an object, and at least one"),
            (
                {"row.cc": {"m5": 1200}},
                "on a layer that it stands for, in nonnegative nm.*not 1200 on m5",
            ),
            ({"row.cc": {"capm": 1200}}, "not 1200 on capm"),
            ({"row.cc": {"m3": -1}}, "not -1 on m3"),
        ):
            with self.subTest(spaces=spaces):
                with self.assertRaisesRegex(LayoutError, message):
                    apply_lowering(
                        layout,
                        expansion.graph,
                        native.pins,
                        native.objects,
                        native.object_layers,
                        spaces,
                    )


def _paired(pdk: pdks.Pdk, capacitors: bool = True) -> Block:
    """A pair of transistors, with two capacitors from their drains, x and
    y, to ground, which the schematic pairs too; or, if not `capacitors`,
    one capacitor between the drains, C1, its own mirror image."""
    core = pdk.device_class("core")
    device = core.nmos(w=units.um(2), l=core.min_length_nm)
    cap = pdk.capacitor_class("mim").capacitor(w=units.um(6), l=units.um(5))
    netlist = Netlist()
    netlist.add("M1", device, d="x", g="i1", s="g", b="g")
    netlist.add("M2", device, d="y", g="i2", s="g", b="g")
    netlist.add_intents(Symmetric(("M1", "M2")))
    if capacitors:
        netlist.add("C1", cap, a="x", b="g")
        netlist.add("C2", cap, a="y", b="g")
        netlist.add_intents(Symmetric(("C1", "C2")))
    else:
        netlist.add("C1", cap, a="x", b="y")
    return netlist.build(
        "paired", [inout("x"), inout("y"), inout("i1"), inout("i2"), ground("g")]
    )


class LayoutTest(unittest.TestCase):
    def test_a_capacitor_is_drawn_once(self) -> None:
        pdk = pdks.load("gf180mcuD")
        layout = Layout(over(pdk), pdk)
        layout.capacitor("CC")
        with self.assertRaisesRegex(LayoutError, "CC is drawn more than once"):
            layout.place_rows(capacitors("CC", name="cc", contacts="left"))
        layout = Layout(over(pdk), pdk)
        layout.place_rows(capacitors("CC", name="cc", contacts="left"))
        self.assertEqual(layout.drawn, {"CC": 1})
        with self.assertRaisesRegex(LayoutError, "CC is drawn more than once"):
            layout.capacitor("CC")

    def test_a_capacitor_row_moves_with_the_rows_placed_again(self) -> None:
        # Where a lowering widens a gap, the rows are placed again, the
        # capacitor's row with them: its shapes, terminals and bound move
        # up by as much, and its own space stays.
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                layout, native = _placed("over", pdk)
                placed = native.rows[0].envelope.y0 - native.rows[1].envelope.y1
                moved = layout._widened((placed + 1000,))
                by = moved.rows[0].offset - native.rows[0].offset
                self.assertEqual(by, 1000)
                self.assertEqual(moved.rows[1].offset, native.rows[1].offset)
                for name in ("cc.CC.a", "cc.CC.b"):
                    self.assertEqual(
                        moved.pins[name].rect, native.pins[name].rect.moved(0, by)
                    )
                self.assertEqual(
                    moved.objects["row.cc"], native.objects["row.cc"].moved(0, by)
                )
                self.assertEqual(moved.object_spaces, native.object_spaces)

    def test_the_schematics_pairs_are_mirrored(self) -> None:
        # A row of one capacitor has no axis, so a capacitor that the
        # schematic pairs can't be drawn in one, whether or not another row
        # has an axis; without one, the pair of transistors in a row without
        # an axis isn't checked, as a common centroid row is symmetric
        # another way, beside a capacitor that the schematic doesn't pair.
        pdk = pdks.load("gf180mcuD")

        def placed(pair_row: str) -> None:
            Layout(_paired(pdk), pdk).place_rows(
                capacitors("C1", name="c1", contacts="left"),
                capacitors("C2", name="c2", contacts="right"),
                row(pair_row, name="pair", sd="up"),
                tap("g", name="ground"),
            )

        for pair_row in ("M1 | M2", "M1 M2"):
            with self.subTest(pair_row=pair_row):
                with self.assertRaisesRegex(
                    LayoutError,
                    r"capacitors\('C1', name='c1', contacts='left'\): the "
                    "schematic pairs C1 with C2, but a row of a capacitor has no "
                    "axis: draw paired capacitors with Layout.capacitor",
                ) as raised:
                    placed(pair_row)
                if pair_row == "M1 M2":
                    self.assertNotIn("M1", str(raised.exception))
        Layout(_paired(pdk, capacitors=False), pdk).place_rows(
            capacitors("C1", name="c1", contacts="left"),
            row("M1 M2", name="pair", sd="up"),
            tap("g", name="ground"),
        )

    def test_clear_keeps_rows_of_transistors_clear(self) -> None:
        layout, _ = _placed("among")
        with self.assertRaisesRegex(
            LayoutError, "cc is a row of a capacitor; it keeps"
        ):
            layout.state(clear("cc"))


# Every edit of the cases' pictures that the tools accept, on each PDK.
EDITS = {
    "over": """
OVER
  OVER: 77 same
    moves and swaps: 27 same
""",
    "among": """
AMONG
  AMONG: 66 same
    moves and swaps: 22 same
""",
}


class EditTest(unittest.TestCase):
    def test_every_accepted_edit_keeps_the_routing(self) -> None:
        for pdk in _PDKS:
            for name, case in CASES.items():
                with self.subTest(pdk=pdk, name=name):
                    _, native = _placed(name, pdk)

                    def expanded(
                        picture: Picture,
                        symmetry: Sequence[Symmetry],
                        native: NativeRows = native,
                        name: str = name,
                    ) -> Expansion:
                        return expand(picture, native, name=name, symmetry=symmetry)

                    composition = Composition((name.upper(),))
                    outcomes = edit_outcomes(
                        [Source(name.upper(), case.texts[pdk])],
                        composition,
                        expanded,
                    )
                    self.assertEqual(
                        summary(composition, outcomes), EDITS[name].lstrip("\n")
                    )


if __name__ == "__main__":
    unittest.main()
