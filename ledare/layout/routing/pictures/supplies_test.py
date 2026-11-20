"""Supplies that compose by abutment and straps: a tap row's rail drawn on
to the cell's left and right edges (← →), named as a port (`@vss`) to
export it there; a column exported whole (`@vss↕`), a strap from the
cell's top edge to its bottom through vias or a column from where it ends
to an edge; the boundary rule of a cell that abuts its
neighbours (Layout.abut), which the lowering keeps and finish checks; and
pins whose places along their edges the parameters state (Layout.pins_at),
which the lowering fixes and finish checks. With the routing IR beneath
them: a wire's width and its continuation of a terminal, and a run's
export."""

from __future__ import annotations

import re
import unittest
from collections.abc import Mapping, Sequence
from dataclasses import replace
from typing import cast

from ledare import units
from ledare.layout import abutment, connectivity, pinning
from ledare.layout.cell import Pin, Shape
from ledare.layout.geometry import Rect
from ledare.layout.layout import Layout, LayoutError, NativeRows, row, tap
from ledare.layout.layout import layout as declares_layout
from ledare.layout.routing import Unproven
from ledare.layout.routing.lowered import apply_lowering, objects_of
from ledare.layout.routing.lowering import Object
from ledare.layout.routing.lowering.metric import ConstraintError
from ledare.layout.routing.pictures import (
    Drawn,
    Expansion,
    Explained,
    Picture,
    PictureError,
    Symmetry,
    contacts,
    draw,
    expand,
    explaining,
    mirror_x,
    parse,
    supplies_test_pb2,
)
from ledare.layout.routing.pictures._design import Design, Layer
from ledare.layout.routing.pictures.editing import (
    delete_columns,
    insert_columns,
)
from ledare.layout.routing.pictures.sources import Source
from ledare.layout.routing.pictures.testing import Composition, edit_outcomes
from ledare.parameters_pb2 import EdgePin
from ledare.pdk import pdk as pdks
from ledare.schematic.intents import Symmetric
from ledare.schematic.schematic import (
    Block,
    Edge,
    Netlist,
    PortSpec,
    generator,
    ground,
    inp,
    out,
)
from ledare.units_pb2 import Length


def _layerless(native: NativeRows) -> dict[str, Object]:
    """The rows' objects as this test lowers them, each standing for every
    layer (`lowered.objects_of`, its layers dropped)."""
    return {name: replace(o, layers=()) for name, o in objects_of(native).items()}


_PDKS = ("gf180mcuD", "sky130A")

# The ground tap's rail goes on to the cell's left and right edges, where
# it is vss's pin, as its name is a port's. The inputs' pins rise to the top
# edge and the outputs' fall to the bottom, so that something that meets a
# neighbour reaches every edge.
RAILS = """
                   A               B
top                ↑               ↑
                   ║@ina       @inb║
                   ║               ║
            ina.g↑ •               • inb.g↑
pair     [  vss.sd↓                          ]  # M1 | M2
         [                                   ]
          outa.sd↓ •               • outb.sd↓
ground  ←[─────────║────── @vss ───║─────────]→
                   ║@outa     @outb║
bot                ↓               ↓
"""

# Its rail's line as written in ASCII.
RAILS_WRITTEN = RAILS.replace(
    "ground  ←[─────────║────── @vss ───║─────────]→",
    "ground  <[=========|====== @vss ===|=========]>",
)

# The inputs leave their gates' vias on m2 for columns of their own, C and
# D, whose x nothing but the picture's orders bounds.
JOGGED = """
              C    A               B    D
top           ↑                         ↑
              ║@ina                 @inb║
              ║                         ║
              •━━━━• ina.g↑ inb.g↑ •━━━━•
pair     [  vss.sd↓                          ]  # M1 | M2
         [                                   ]
          outa.sd↓ •               • outb.sd↓
ground  ←[─────────║────── @vss ───║─────────]→
                   ║@outa     @outb║
bot                ↓               ↓
"""

# vss's strap, on the axis, rises from the pair's middle source, which its
# track below the pair collects, to the top edge, and falls through a
# landing on the ground rail to the bottom: one pin from edge to edge, as
# its port is marked ↕.
STRAP = """
                   A       S       B
top                ↑       ↑       ↑
                   ║@ina   ║   @inb║
                   ║       ║@vss↕  ║
            ina.g↑ •       ║       • inb.g↑
pair     [                 ║                 ]  # M1 | M2
         [                 ║                 ]
          outa.sd↓ •       ║       • outb.sd↓
         vss.sd↓ ━━║━━━━━━━•━━━━━━━║━━ vss.sd↓
                   ║       ║       ║
ground   [─────────║─ vss ─•───────║─────────]
                   ║@outa  ║  @outb║
bot                ↓       ↓       ↓
"""

_SYMMETRY = mirror_x(ina="inb", outa="outb", A="B")

_EDGES: dict[str, Edge] = {
    "ina": "top",
    "inb": "top",
    "outa": "bottom",
    "outb": "bottom",
}


def _devices(pdk: pdks.Pdk, netlist: Netlist) -> None:
    device = pdk.device_class("core").nmos(w=units.um(4), l=units.um(1), fingers=2)
    netlist.add("M1", device, d="outa", g="ina", s="vss", b="vss")
    netlist.add("M2", device, d="outb", g="inb", s="vss", b="vss")
    netlist.add_intents(Symmetric(("M1", "M2")))


def _ports(edges: Mapping[str, Edge]) -> list[PortSpec]:
    return [
        inp("ina", edge=edges.get("ina")),
        inp("inb", edge=edges.get("inb")),
        out("outa", edge=edges.get("outa")),
        out("outb", edge=edges.get("outb")),
        ground("vss"),
    ]


def _block(pdk: pdks.Pdk, edges: Mapping[str, Edge]) -> Block:
    netlist = Netlist()
    _devices(pdk, netlist)
    return netlist.build("supplies", _ports(edges))


def _rows(layout: Layout) -> NativeRows:
    rows = (row("M1 | M2", name="pair", sd="down"), tap("vss", name="ground"))
    return layout.place_rows(*rows, gaps=[2000])


def _placed(
    pdk_name: str, edges: Mapping[str, Edge] = _EDGES
) -> tuple[Layout, NativeRows]:
    pdk = pdks.load(pdk_name)
    layout = Layout(_block(pdk, edges), pdk)
    return layout, _rows(layout)


def _expanded(
    layout: Layout,
    native: NativeRows,
    picture: str,
    symmetry: Sequence[Symmetry] = (),
) -> Expansion:
    return expand(parse(picture), native, name="supplies", symmetry=symmetry)


def _drawn(
    pdk_name: str,
    picture: str,
    symmetry: Sequence[Symmetry] = (),
    *,
    abut: bool | Sequence[Edge] = False,
    stated: Sequence[EdgePin] | None = None,
    edges: Mapping[str, Edge] = _EDGES,
) -> tuple[Layout, Drawn]:
    layout, native = _placed(pdk_name, edges)
    if abut:
        layout.abut(*(abutment.SIDES if abut is True else abut))
    if stated is not None:
        layout.pins_at(stated)
    expansion = _expanded(layout, native, picture, symmetry)
    return layout, draw(layout, expansion, native)


@generator(parameters=supplies_test_pb2.Parameters, ports=_ports(_EDGES))
def supplies(p: supplies_test_pb2.Parameters, pdk: pdks.Pdk, netlist: Netlist) -> None:
    """The block, from parameters that state where its pins stand."""
    _devices(pdk, netlist)


@declares_layout(schematic=supplies)
def stating_layout(p: supplies_test_pb2.Parameters, layout: Layout) -> None:
    """RAILS, with the pins where the parameters state them."""
    native = _rows(layout)
    layout.pins_at(p.pins)
    draw(layout, _expanded(layout, native, RAILS, [_SYMMETRY]), native)


@generator(parameters=supplies_test_pb2.TwoPins, ports=_ports(_EDGES))
def two_pinned(p: supplies_test_pb2.TwoPins, pdk: pdks.Pdk, netlist: Netlist) -> None:
    """The block, from parameters with two fields of stated pins."""
    _devices(pdk, netlist)


@declares_layout(schematic=two_pinned)
def two_pinned_layout(p: supplies_test_pb2.TwoPins, layout: Layout) -> None:
    """RAILS, never drawn: the framework refuses the parameters first."""
    native = _rows(layout)
    draw(layout, _expanded(layout, native, RAILS, [_SYMMETRY]), native)


@declares_layout(schematic=supplies)
def restating_layout(p: supplies_test_pb2.Parameters, layout: Layout) -> None:
    """RAILS, stating no places of its own rather than the parameters'."""
    native = _rows(layout)
    layout.pins_at([])
    draw(layout, _expanded(layout, native, RAILS, [_SYMMETRY]), native)


@declares_layout(schematic=supplies)
def ignoring_layout(p: supplies_test_pb2.Parameters, layout: Layout) -> None:
    """RAILS, ignoring where the parameters state the pins."""
    native = _rows(layout)
    draw(layout, _expanded(layout, native, RAILS, [_SYMMETRY]), native)


def _pins(layout: Layout, net: str) -> list[Pin]:
    return sorted(
        (p for p in layout.cell.pins if p.net == net), key=lambda p: p.rect.x0
    )


def _rail(native: NativeRows) -> Rect:
    (rail,) = [r.rail for r in native.rows if r.rail is not None]
    return rail.shape.rect


class RailParseTest(unittest.TestCase):
    def test_a_rails_arrows_are_its_last_cells(self) -> None:
        picture = parse(RAILS)
        self.assertEqual(picture.rail_edges, {(7, 8): "left", (7, 46): "right"})
        self.assertEqual(picture.edges.keys() & picture.rail_edges.keys(), set())
        # The arrows are the rail's, so its net's.
        self.assertEqual(picture.rails[(7, 8)], "vss")
        self.assertEqual(picture.rails[(7, 46)], "vss")
        (name,) = [lb for lb in picture.labels if lb.kind == "rail"]
        self.assertTrue(name.exported)
        self.assertEqual(name.net, "vss")

    def test_ascii_is_kept_in_unicode(self) -> None:
        self.assertEqual(parse(RAILS_WRITTEN).formatted(), RAILS.lstrip("\n"))
        self.assertEqual(parse(RAILS).formatted(), RAILS.lstrip("\n"))
        strap = STRAP.replace("@vss↕", "@vss:")
        self.assertEqual(parse(strap).formatted(), STRAP.lstrip("\n"))

    def test_a_rails_arrow_stands_at_the_pictures_edge(self) -> None:
        # A label drawn further left, on the top line.
        lines = RAILS.split("\n")
        lines[2] = "top    x.sd↓       ↑               ↑"
        with self.assertRaisesRegex(
            PictureError,
            "line 8, column 9: ← isn't on the picture's leftmost column, column 8",
        ):
            parse("\n".join(lines))

    def test_a_rail_without_arrows_named_as_a_port_is_exported_whole(self) -> None:
        plain = RAILS.replace("←[", " [").replace("]→", "] ")
        for name in _PDKS:
            with self.subTest(pdk=name):
                layout, native = _placed(name)
                draw(layout, _expanded(layout, native, plain), native)
                (pin,) = _pins(layout, "vss")
                self.assertEqual(pin.rect, _rail(native))

    def test_an_edit_keeps_a_rails_arrows(self) -> None:
        kept = RAILS.lstrip("\n")
        # The rail grows, within its row's brackets or across one, between
        # the bracket and an arrow, and its arrows stay its last cells.
        for at in (12, 10):
            edited = insert_columns(kept, at)
            self.assertEqual(
                parse(edited).rail_edges, {(7, 8): "left", (7, 47): "right"}
            )
        self.assertIn("←─[─", insert_columns(kept, 10))
        # An arrow apart from its rail ends nothing.
        with self.assertRaisesRegex(PictureError, "→ ends no run"):
            parse(kept.replace("]→", "] →"))
        # Nor can an arrow go.
        with self.assertRaisesRegex(PictureError, "change what the picture says"):
            delete_columns(kept, 9)

    def test_every_accepted_edit_keeps_the_routing(self) -> None:
        for name in _PDKS:
            for label, picture in (("RAILS", RAILS), ("STRAP", STRAP)):
                with self.subTest(pdk=name, picture=label):
                    _, native = _placed(name)

                    def expanded(
                        drawn: Picture, declared: Sequence[Symmetry]
                    ) -> Expansion:
                        return expand(drawn, native, name="supplies", symmetry=declared)

                    outcomes = edit_outcomes(
                        [Source("PICTURE", picture)],
                        Composition(("PICTURE",)),
                        expanded,
                        [_SYMMETRY] if picture == RAILS else [],
                    )
                    self.assertIn("same", {o.verdict for o in outcomes})
                    self.assertEqual(
                        [
                            str(o)
                            for o in outcomes
                            if o.verdict not in ("same", "symmetry")
                        ],
                        [],
                    )


class RailLoweringTest(unittest.TestCase):
    def test_the_rail_reaches_the_left_and_right_edges(self) -> None:
        for name in _PDKS:
            for symmetry in ((), (_SYMMETRY,)):
                with self.subTest(pdk=name, symmetric=bool(symmetry)):
                    layout, native = _placed(name)
                    rail = _rail(native)
                    expansion = _expanded(layout, native, RAILS, symmetry)
                    self.assertEqual(expansion.asymmetric, ())
                    draw(layout, expansion, native)
                    box = layout.cell.bbox
                    left, right = _pins(layout, "vss")
                    # Each pin is the rail's own height, from its end to the
                    # cell's edge.
                    self.assertEqual((left.rect.x0, right.rect.x1), (box.x0, box.x1))
                    for pin in (left, right):
                        self.assertEqual((pin.rect.y0, pin.rect.y1), (rail.y0, rail.y1))
                    # From the rail's end, which it overlaps by its height.
                    self.assertEqual(left.rect.x1, rail.x0 + rail.height)
                    self.assertEqual(right.rect.x0, rail.x1 - rail.height)
                    self.assertEqual(
                        connectivity.check(layout.cell.shapes, layout.tech), []
                    )
                    self.assertEqual(
                        pinning.unreached(layout.cell.pins, box, _EDGES), []
                    )

    def test_the_explanation_notes_each_rails_arrow(self) -> None:
        layout, native = _placed("gf180mcuD")
        text = _expanded(layout, native, RAILS).explain()
        self.assertIn(
            "L8C9  ←: rail.ground.left takes ground's rail (vss) on to the cell's "
            "left edge, m1",
            text,
        )
        self.assertIn(
            "L8C28  @vss: port vss, exporting rail.ground.left, rail.ground.right",
            text,
        )


class StrapTest(unittest.TestCase):
    def test_a_strap_is_one_pin_from_edge_to_edge(self) -> None:
        for name in _PDKS:
            with self.subTest(pdk=name):
                layout, _ = _drawn(name, STRAP)
                box = layout.cell.bbox
                (pin,) = _pins(layout, "vss")
                self.assertEqual((pin.rect.y0, pin.rect.y1), (box.y0, box.y1))
                self.assertEqual(
                    connectivity.check(layout.cell.shapes, layout.tech), []
                )
                # Unmarked, the port exports the wire it stands beside: from
                # the top edge down to the landing on the rail.
                short, _ = _drawn(name, STRAP.replace("@vss↕", "@vss "))
                (part,) = _pins(short, "vss")
                self.assertEqual(part.rect.y1, short.cell.bbox.y1)
                self.assertGreater(part.rect.y0, short.cell.bbox.y0)

    def test_a_column_is_one_pin_from_where_it_ends(self) -> None:
        """Without its arrow at the bottom, the strap's column ends at its
        landing on the ground rail: its port, marked ↕, exports it whole,
        from there up to the top edge, through the via where vss's track
        joins it, where the unmarked port's wire ends."""
        column = _without_bottom_arrow(STRAP)
        for name in _PDKS:
            with self.subTest(pdk=name):
                layout, _ = _drawn(name, column)
                box = layout.cell.bbox
                (pin,) = _pins(layout, "vss")
                # The pin is the column's wire at its x, all of it, down to
                # the landing, whose pad reaches below the wire's end.
                metal = [
                    s.rect
                    for s in layout.cell.shapes
                    if (s.layer, s.net) == (pin.layer, "vss")
                    and (s.rect.x0, s.rect.x1) == (pin.rect.x0, pin.rect.x1)
                ]
                lowest = min(r.y0 for r in metal)
                self.assertLessEqual(lowest, pin.rect.y0)
                self.assertLess(pin.rect.y0 - lowest, layout.tech.width(pin.layer))
                self.assertEqual(pin.rect.y1, box.y1)
                self.assertGreater(pin.rect.y0, box.y0)
                short, _ = _drawn(name, column.replace("@vss↕", "@vss "))
                (part,) = _pins(short, "vss")
                self.assertGreater(part.rect.y0, pin.rect.y0)
                self.assertEqual(
                    connectivity.check(layout.cell.shapes, layout.tech), []
                )

    def test_the_explanation_says_where_the_column_ends(self) -> None:
        layout, native = _placed("gf180mcuD")
        strap = _expanded(layout, native, STRAP).explain()
        self.assertRegex(
            strap,
            r"@vss: port vss, exporting the whole column through \S+, from "
            r"the cell's bottom edge to the cell's top edge",
        )
        column = _expanded(layout, native, _without_bottom_arrow(STRAP)).explain()
        self.assertRegex(
            column,
            r"@vss: port vss, exporting the whole column through \S+, from "
            r"ground\.landing to the cell's top edge",
        )

    def test_a_pin_that_reaches_one_edge_only_is_noted(self) -> None:
        """vss, which the schematic declares no edge for, is noted where
        its pin reaches one edge only: as a column or the strap's wire that
        its port stands beside, to the top edge, or as the rail with one
        arrow, to the right; but not as the strap from edge to edge, nor as
        the rail to the left and the right edges."""

        def noted(side: str) -> str:
            return (
                f"@vss: port vss, reaching only the cell's {side} edge, which the "
                "schematic doesn't declare: a parent that is to join it there "
                f'needs edge="{side}"'
            )

        for label, picture, found in (
            ("strap", STRAP, []),
            ("rail", RAILS, []),
            ("column", _without_bottom_arrow(STRAP), [("L3C29", noted("top"))]),
            ("wire", STRAP.replace("@vss↕", "@vss "), [("L3C29", noted("top"))]),
            (
                "rail to the right",
                RAILS.replace("←[", " ["),
                [("L8C28", noted("right"))],
            ),
        ):
            with self.subTest(picture=label):
                layout, native = _placed("gf180mcuD")
                expansion = _expanded(layout, native, picture)
                with explaining(), self.assertRaises(Explained) as caught:
                    draw(layout, expansion, native)
                self.assertEqual(
                    [
                        (contacts.at(cell), note)
                        for cell, note in caught.exception.expansion.notes
                        if "doesn't declare" in note
                    ],
                    found,
                )


def _without_bottom_arrow(picture: str) -> str:
    """STRAP with its column S ending at its landing on the ground rail."""
    lines = picture.split("\n")
    for i in (-3, -2):
        lines[i] = lines[i][:27] + " " + lines[i][28:]
    return "\n".join(lines)


class AbutmentTest(unittest.TestCase):
    def test_an_abutting_cell_keeps_its_shapes_from_its_edges(self) -> None:
        for name in _PDKS:
            with self.subTest(pdk=name):
                layout, _ = _drawn(name, RAILS, [_SYMMETRY], abut=True)
                cell = layout.finish()
                box = cell.bbox
                # Nothing but the pins comes nearer an edge than its margin.
                allowed = {(p.layer, p.rect) for p in cell.pins}
                margins = abutment.margins(layout.tech, cell.shapes)
                for shape, keep in zip(cell.shapes, margins):
                    if (shape.layer, shape.rect) in allowed or not keep:
                        continue
                    r = shape.rect
                    self.assertGreaterEqual(
                        min(r.x0 - box.x0, box.x1 - r.x1, r.y0 - box.y0, box.y1 - r.y1),
                        keep,
                        shape,
                    )
                # Without the margins, the cell is smaller.
                plain, _ = _drawn(name, RAILS, [_SYMMETRY])
                self.assertLess(plain.cell.bbox.area, box.area)

    def test_finish_refuses_a_shape_at_an_abutting_edge(self) -> None:
        # Drawn after the routing, an n-well at the left edge.
        layout, _ = _drawn("gf180mcuD", RAILS, [_SYMMETRY], abut=True)
        box = layout.cell.bbox
        well = Rect(box.x0, box.y0 + 2000, box.x0 + 1000, box.y0 + 3000)
        layout.add("nwell", well)
        with self.assertRaisesRegex(
            LayoutError,
            re.escape(
                f"nwell ({box.x0 / 1000:g}, {(box.y0 + 2000) / 1000:g})-"
                f"({(box.x0 + 1000) / 1000:g}, {(box.y0 + 3000) / 1000:g}) um is "
                "0 um from the cell's left edge, where the cell abuts its neighbours"
            ),
        ):
            layout.finish()
        # Abutting only at the top and bottom, the left edge is free.
        layout, _ = _drawn("gf180mcuD", RAILS, [_SYMMETRY], abut=("top", "bottom"))
        box = layout.cell.bbox
        layout.add("nwell", Rect(box.x0, box.y0 + 2000, box.x0 + 1000, box.y0 + 3000))
        layout.finish()

    def test_a_cell_that_doesnt_abut_isnt_checked(self) -> None:
        layout, _ = _drawn("gf180mcuD", RAILS.replace("←[", " [").replace("]→", "] "))
        layout.finish()

    def test_only_an_edges_own_wires_may_reach_it(self) -> None:
        tech = _placed("gf180mcuD")[0].tech
        box = Rect(0, 0, 10000, 10000)
        pin = Shape("m3", Rect(4000, 9000, 4280, 10000), "a")
        allowed: dict[Edge, list[Shape]] = {"top": [pin]}
        self.assertEqual(abutment.crowded(tech, [pin], box, ("top",), allowed), [])
        # Not at another edge; nor a wider shape there, nor another net's.
        self.assertEqual(
            len(abutment.crowded(tech, [pin], box, ("top",), {"bottom": [pin]})), 1
        )
        wider = Shape("m3", Rect(3900, 9000, 4280, 10000), "a")
        self.assertEqual(
            len(abutment.crowded(tech, [wider], box, ("top",), allowed)), 1
        )
        other = Shape("m3", Rect(4000, 9000, 4280, 10000), "b")
        self.assertEqual(
            len(abutment.crowded(tech, [other], box, ("top",), allowed)), 1
        )
        # An allowed shape that stops short of the edge allows nothing.
        short = Shape("m3", Rect(4000, 9000, 4280, 9990), "a")
        self.assertEqual(
            len(abutment.crowded(tech, [short], box, ("top",), {"top": [short]})), 1
        )
        # A port's pins may reach its own edge, not another.
        pins = [Pin("a", "m3", Rect(4000, 0, 4280, 1000))]
        at_bottom = abutment.edge_shapes([], pins, {"a": "top"})
        self.assertEqual(at_bottom["bottom"], [])
        shape = Shape("m3", pins[0].rect, "a")
        self.assertEqual(
            len(abutment.crowded(tech, [shape], box, ("bottom",), at_bottom)), 1
        )
        at_own = abutment.edge_shapes([], pins, {"a": "bottom"})
        self.assertEqual(abutment.crowded(tech, [shape], box, ("bottom",), at_own), [])
        # Half the space that the layout draws two nets' metal at
        # (`Tech.drawn_space`, 0.31 um on m3) away is far enough; a grid
        # step less isn't.
        [keep] = abutment.margins(tech, [other])
        self.assertEqual(keep, 155)
        away = Shape("m3", Rect(4000, 9000, 4280, 10000 - keep), "b")
        self.assertEqual(abutment.crowded(tech, [away], box, ("top",), {}), [])
        near = Shape("m3", Rect(4000, 9000, 4280, 10000 - keep + 5), "b")
        self.assertEqual(len(abutment.crowded(tech, [near], box, ("top",), {})), 1)

    def test_a_wire_to_an_edge_that_meets_nothing_keeps_its_margin(self) -> None:
        # Not marked ↕, vss's port exports the strap's segment beside it,
        # at the top edge, and its segment at the bottom edge is no pin: a
        # neighbour has nothing there that it could meet.
        unexported = STRAP.replace("@vss↕", "@vss ")
        layout, _ = _drawn("gf180mcuD", unexported, [_SYMMETRY])
        layout.finish()
        layout, _ = _drawn("gf180mcuD", unexported, [_SYMMETRY], abut=("bottom",))
        with self.assertRaisesRegex(
            LayoutError, "um, vss is 0 um from the cell's bottom edge"
        ):
            layout.finish()
        layout, _ = _drawn("gf180mcuD", STRAP, [_SYMMETRY], abut=("bottom",))
        layout.finish()

    def test_a_shape_that_needs_more_space_keeps_more(self) -> None:
        # A narrow shape keeps half its layer's spacing from the edge, the
        # space that the layout draws two nets' metal at (`Tech.drawn_space`,
        # 0.255 um on gf180mcuD's m1, its least 0.23 um), so a shape that
        # needs more space around it keeps the rest: wide metal (gf180mcuD
        # M1.2b, sky130A met3.3d), and a MIM capacitor's bottom plate (its
        # capacitor rules' space).
        cases = (
            ("gf180mcuD", "m1", 255, 300),
            ("sky130A", "m3", 300, 400),
        )
        for name, layer, space, wide in cases:
            with self.subTest(pdk=name):
                tech = _placed(name)[0].tech
                narrow = Shape(layer, Rect(19000, 0, 20000, 20000), "a")
                broad = Shape(layer, Rect(0, 0, 20000, 20000), "a")
                half = tech.snap_up(-(-space // 2))
                self.assertEqual(
                    abutment.margins(tech, [narrow, broad]), [half, wide - half]
                )
                box = Rect(-5000, -5000, 20000 + half, 25000)
                self.assertEqual(
                    abutment.crowded(tech, [narrow], box, ("right",), {}), []
                )
                self.assertEqual(
                    len(abutment.crowded(tech, [broad], box, ("right",), {})), 1
                )
        tech = _placed("sky130A")[0].tech
        [rules] = tech.rules.capacitors
        bottom = Shape(rules.bottom, Rect(0, 0, 2000, 2000), "b")
        plate = Shape(rules.plate, Rect(140, 140, 1860, 1860), "t")
        half = tech.snap_up(-(-tech.space(rules.bottom) // 2))
        self.assertEqual(
            abutment.margins(tech, [bottom, plate])[0], rules.space_nm - half
        )
        # Alone, with no plate over it, the same metal is a narrow shape.
        self.assertEqual(abutment.margins(tech, [bottom]), [half])

    def test_abut_names_edges(self) -> None:
        layout, _ = _placed("gf180mcuD")
        with self.assertRaisesRegex(LayoutError, "'middle' is no edge"):
            layout.abut(cast(Edge, "middle"))
        with self.assertRaisesRegex(LayoutError, "name the sides"):
            layout.abut()


def _stated(**positions: int) -> list[EdgePin]:
    return [EdgePin(port=port, at=Length(nm=nm)) for port, nm in positions.items()]


class StatedPinsTest(unittest.TestCase):
    def test_the_lowering_fixes_stated_pins_where_they_are(self) -> None:
        symmetry = [mirror_x(ina="inb", outa="outb", A="B", C="D")]
        for name in _PDKS:
            with self.subTest(pdk=name):
                layout, _ = _drawn(name, JOGGED, symmetry)
                (ina,) = _pins(layout, "ina")
                # Two pitches further out, mirrored, where nothing else is.
                x = (ina.rect.x0 + ina.rect.x1) // 2 - 2 * layout.column_pitch()
                stated = _stated(ina=x, inb=-x)
                moved, _ = _drawn(name, JOGGED, symmetry, stated=stated)
                (pin,) = _pins(moved, "ina")
                self.assertEqual(pin.rect.x0 + pin.rect.x1, 2 * x)
                (pin,) = _pins(moved, "inb")
                self.assertEqual(pin.rect.x0 + pin.rect.x1, -2 * x)
                moved.finish()

    def test_a_stated_place_that_the_picture_cant_take_is_infeasible(self) -> None:
        # The input's column stands on its gate's contact, whose x is fixed.
        layout, native = _placed("gf180mcuD")
        layout.pins_at(_stated(ina=-20000))
        expansion = _expanded(layout, native, RAILS)
        with self.assertRaises(ConstraintError):
            draw(layout, expansion, native)

    def test_finish_checks_the_stated_places(self) -> None:
        layout, _ = _drawn("gf180mcuD", RAILS, [_SYMMETRY])
        (ina,) = _pins(layout, "ina")
        x = (ina.rect.x0 + ina.rect.x1) // 2
        # Stated after drawing, elsewhere: the drawn pin isn't there.
        layout.pins_at(_stated(ina=x + 1000))
        with self.assertRaisesRegex(
            LayoutError,
            re.escape(
                f"port ina's pins at the cell's top edge are centred at x = "
                f"{x / 1000:g} um, but the parameters state x = {(x + 1000) / 1000:g} um"
            ),
        ):
            layout.finish()
        # A grid step off the pin's centre, within its width, is no more
        # where the parameters state.
        self.assertGreater(ina.rect.width, 2 * layout.tech.grid)
        layout, _ = _drawn("gf180mcuD", RAILS, [_SYMMETRY])
        layout.pins_at(_stated(ina=x + layout.tech.grid))
        with self.assertRaisesRegex(LayoutError, "port ina's pins at the cell's top"):
            layout.finish()
        layout, _ = _drawn("gf180mcuD", RAILS, [_SYMMETRY])
        layout.pins_at(_stated(ina=x))
        layout.finish()

    def test_pins_at_refuses_what_means_nothing(self) -> None:
        for edges, stated, message in (
            (_EDGES, _stated(vdd=0), "has no port 'vdd'"),
            ({}, _stated(ina=0), "the schematic declares no edge for ina"),
            (_EDGES, _stated(ina=3), "off the 5 nm grid"),
            (_EDGES, [EdgePin(port="ina")], "states no place"),
        ):
            with self.subTest(message=message):
                layout, _ = _placed("gf180mcuD", edges)
                with self.assertRaisesRegex(LayoutError, message):
                    layout.pins_at(stated)
        twice = _stated(ina=0) + _stated(ina=10)
        with self.assertRaisesRegex(LayoutError, "stated twice"):
            _placed("gf180mcuD")[0].pins_at(twice)

    def test_pins_at_takes_a_place_that_an_i64_of_nm_holds(self) -> None:
        # The checks are the statements crate's (`statements::pin_problem`,
        # `pin_grid_problem`), through `_core`, which takes a place in nm as
        # an i64: one beyond it raises an OverflowError at the boundary,
        # where the Python's own check said that 1e20 um was off the grid
        # (proposals/done/procedural_layouts.md, "As built (3c)").
        layout, _ = _placed("gf180mcuD", _EDGES)
        with self.assertRaisesRegex(OverflowError, "too large to convert"):
            layout.pins_at([EdgePin(port="ina", at=Length(um=1e20))])

    def test_a_layout_takes_the_places_that_the_parameters_state(self) -> None:
        pdk = pdks.load("gf180mcuD")
        (ina,) = _pins(ignoring_layout.draw(supplies_test_pb2.Parameters(), pdk), "ina")
        x = (ina.rect.x0 + ina.rect.x1) // 2
        params = supplies_test_pb2.Parameters(pins=_stated(ina=x, inb=-x))
        stating_layout.draw(params, pdk)
        # A layout that doesn't read them would leave the pins wherever it
        # draws them.
        with self.assertRaisesRegex(
            LayoutError,
            re.escape(
                "ignoring_layout: the parameters state where the pins of ina, inb "
                "stand (pins), but the layout doesn't give them to Layout.pins_at"
            ),
        ):
            ignoring_layout.draw(params, pdk)
        # Nor does one that states other places than the parameters' own.
        with self.assertRaisesRegex(
            LayoutError, "restating_layout: the parameters state where the pins"
        ):
            restating_layout.draw(params, pdk)
        # A block states its pins in one field, which the framework finds by
        # its type.
        with self.assertRaisesRegex(
            LayoutError,
            re.escape("the parameters have 2 fields of stated pins (pins, others)"),
        ):
            two_pinned_layout.draw(supplies_test_pb2.TwoPins(), pdk)


class RoutingTest(unittest.TestCase):
    """The routing IR beneath: a wire's width and its continuation of a
    terminal, and a straight run's export."""

    def test_a_wire_that_continues_the_rail_to_the_edge(self) -> None:
        # From the rail's end, at its height, as tall as it: no coordinate
        # but the rail's.
        for name in _PDKS:
            with self.subTest(pdk=name):
                layout, native = _placed(name)
                rail = _rail(native)
                (row_,) = [r for r in native.rows if r.rail is not None]
                assert row_.rail is not None
                d = Design("wide")
                end = d.pin("end", source=row_.rail.name)
                edge = d.boundary("edge", layer="m1", side="left")
                wire = d.wire(
                    "rail", end, edge, layer="m1", direction="left", continues=True
                )
                d.export("vss_port", "vss", wire)
                drawn = apply_lowering(
                    layout,
                    d.finish().graph(),
                    native.pins,
                    _layerless(native),
                )
                at = {n: (x, y) for n, x, y in drawn.points}
                half = rail.height // 2
                self.assertEqual(at["end"], (rail.x0 + half, rail.y0 + half))
                (pin,) = _pins(layout, "vss")
                self.assertEqual((pin.rect.y0, pin.rect.y1), (rail.y0, rail.y1))
                self.assertEqual(pin.rect.x0, layout.cell.bbox.x0)

    def test_only_a_wire_marked_to_continue_the_rail_continues_it(self) -> None:
        # The pair's first source is strapped down to the rail, beside the
        # wire that takes the rail to the edge. Marked to continue the rail,
        # the wire is as wide as it, and what touches the rail joins it
        # through the rail's metal. Unmarked, whatever its width, the proof
        # lacks the separation between it and the strap.
        layout, native = _placed("gf180mcuD")
        rail = _rail(native)
        half = rail.height // 2

        def design(width: int, continues: bool) -> Design:
            (row_,) = [r for r in native.rows if r.rail is not None]
            assert row_.rail is not None
            d = Design("continued")
            end = d.pin("end", source=row_.rail.name)
            edge = d.boundary("edge", layer="m1", side="left")
            d.wire(
                "rail",
                end,
                edge,
                layer="m1",
                direction="left",
                width=width,
                continues=continues,
            )
            (pair,) = [r for r in native.rows if r.rail is None]
            source = d.pin("source", source=pair.sources("vss", kind="sd")[0])
            foot = d.pin("tap", source=row_.rail.name)
            d.wire("strap", source, foot, layer="m1", direction="down")
            return d

        narrow = 2 * half - 4 * layout.tech.grid
        self.assertGreaterEqual(narrow, layout.tech.width("m1"))
        for width in (narrow, 2 * half):
            with self.subTest(width=width), self.assertRaisesRegex(Unproven, "rail"):
                layout, native = _placed("gf180mcuD")
                graph = design(width, continues=False).finish().graph()
                apply_lowering(layout, graph, native.pins, _layerless(native))
        layout, native = _placed("gf180mcuD")
        graph = design(0, continues=True).finish().graph()
        drawn = dict(
            apply_lowering(layout, graph, native.pins, _layerless(native)).shapes
        )
        self.assertEqual(drawn["rail"].rect.height, rail.height)
        # A width other than the rail's height can't continue it.
        layout, native = _placed("gf180mcuD")
        graph = design(narrow, continues=True).finish().graph()
        with self.assertRaisesRegex(
            LayoutError, "rail: continues .*, which is .* um across it, but is"
        ):
            apply_lowering(layout, graph, native.pins, _layerless(native))

    def test_a_wire_as_wide_as_its_terminal_meets_nothing_unmarked(self) -> None:
        # A wire from the input's gate to the top edge, as wide as the
        # gate's contact is across it, neither exported nor marked to
        # continue it: where the cell abuts its neighbours there, nothing
        # of a neighbour's meets it, and finish refuses it, as it refuses
        # the same wire of the layer's least width.
        for width in (None, 0):
            layout, native = _placed("gf180mcuD")
            layout.abut("top")
            gate = native.pins["pair.ina.gate.0"]
            d = Design("gate")
            start = d.pin("gate", source="pair.ina.gate.0")
            layer = cast(Layer, gate.layer)
            top = d.boundary("top", layer=layer, side="top")
            across = gate.rect.width if width is None else width
            d.wire("up", start, top, layer=layer, direction="up", width=across)
            with self.subTest(width=across):
                apply_lowering(
                    layout,
                    d.finish().graph(),
                    native.pins,
                    _layerless(native),
                )
                with self.assertRaisesRegex(
                    LayoutError,
                    "ina is 0 um from the cell's top edge, where the cell abuts",
                ):
                    layout.finish()

    def test_only_a_rail_along_it_is_continued(self) -> None:
        # The same wire from the input's gate, marked to continue it: the
        # gate is no rail, so the lowering refuses the mark.
        layout, native = _placed("gf180mcuD")
        layout.abut("top")
        gate = native.pins["pair.ina.gate.0"]
        layer = cast(Layer, gate.layer)
        d = Design("gate")
        start = d.pin("gate", source="pair.ina.gate.0")
        top = d.boundary("top", layer=layer, side="top")
        d.wire("up", start, top, layer=layer, direction="up", continues=True)
        with self.assertRaisesRegex(
            LayoutError,
            "up: continues pair.ina.gate.0, which is no tap row's rail",
        ):
            apply_lowering(
                layout,
                d.finish().graph(),
                native.pins,
                _layerless(native),
            )
        # A rail is continued along it, left or right, and not across it.
        layout, native = _placed("gf180mcuD")
        (row_,) = [r for r in native.rows if r.rail is not None]
        assert row_.rail is not None
        d = Design("across")
        end = d.pin("end", source=row_.rail.name)
        bottom = d.boundary("bottom", layer="m1", side="bottom")
        d.wire("down", end, bottom, layer="m1", direction="down", continues=True)
        with self.assertRaisesRegex(
            LayoutError,
            f"down: continues {re.escape(row_.rail.name)} down, across it: a rail "
            "is continued along it, left or right",
        ):
            apply_lowering(
                layout,
                d.finish().graph(),
                native.pins,
                _layerless(native),
            )

    def test_a_wire_narrower_than_its_layer_allows_is_refused(self) -> None:
        layout, native = _placed("sky130A")
        d = Design("thin")
        a = d.pin("a", source=next(iter(native.pins)))
        b = d.junction("b", layer="m1")
        d.wire("w", a, b, layer="m1", direction="right", width=100)
        with self.assertRaisesRegex(
            LayoutError, "w: 0.1 um wide, under m1's least width, 0.14 um"
        ):
            apply_lowering(
                layout,
                d.finish().graph(),
                native.pins,
                _layerless(native),
            )

    def test_a_runs_export_is_its_whole_run(self) -> None:
        layout, native = _placed("gf180mcuD")
        (row_,) = [r for r in native.rows if r.rail is not None]
        assert row_.rail is not None
        d = Design("run")
        landing = d.via(
            "landing", bottom="m1", top="m3", at=d.pin("tap", source=row_.rail.name)
        )
        top = d.boundary("top", layer="m3", side="top")
        bottom = d.boundary("bottom", layer="m3", side="bottom")
        upper = d.wire("upper", landing, top, layer="m3", direction="up")
        d.wire("lower", landing, bottom, layer="m3", direction="down")
        d.export("vss_port", "vss", upper, run=True)
        drawn = apply_lowering(
            layout, d.finish().graph(), native.pins, _layerless(native)
        )
        x = {n: x for n, x, _ in drawn.points}["landing"]
        (pin,) = _pins(layout, "vss")
        box = layout.cell.bbox
        self.assertEqual((pin.rect.y0, pin.rect.y1), (box.y0, box.y1))
        self.assertEqual(pin.rect.x0 + pin.rect.x1, 2 * x)

    def test_the_authoring_api_refuses_what_means_nothing(self) -> None:
        d = Design("bad")
        a, b = d.junction("a", layer="m2"), d.junction("b", layer="m2")
        with self.assertRaisesRegex(LayoutError, "a wire's width is positive"):
            d.wire("w", a, b, layer="m2", direction="right", width=-1)
        with self.assertRaisesRegex(LayoutError, "continues the terminal at its start"):
            d.wire("w", a, b, layer="m2", direction="right", continues=True)
        terminal = d.pin("t", source="x")
        with self.assertRaisesRegex(LayoutError, "only a wire is in a straight run"):
            d.export("e", "n", terminal, run=True)


if __name__ == "__main__":
    unittest.main()
