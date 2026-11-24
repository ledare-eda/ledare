"""A cell that abuts its neighbours (`Layout.abut`), which the lowering
keeps and `finish` checks, and pins whose places along their edges the
parameters state (`Layout.pins_at`), which the lowering fixes and `finish`
checks, and `finish`'s refusal of what extends the cell past a pin, on
cells routed from graphs kept as text (graph_texts.py): the
supplies' pictures that the pictures' supplies_test drew, kept as
testdata/supplies_*.txtpb, and edges_test's SIDES, kept as
testdata/edges_sides.txtpb, each naming the program that wrote it, so that
these tests outlive the pictures (stick_blocks.md, 7e5)."""

from __future__ import annotations

import re
import sys
import unittest
from collections.abc import Mapping, Sequence
from pathlib import Path
from typing import cast

from ledare import units
from ledare.layout import abutment, cell_pb2
from ledare.layout.cell import Pin, Shape
from ledare.layout.geometry import Rect
from ledare.layout.layout import Layout, LayoutError, NativeRows
from ledare.layout.layout import layout as declares_layout
from ledare.layout.routing import graph_texts
from ledare.layout.routing.lowering.metric import ConstraintError
from ledare.layout.stated_pins_test_pb2 import Parameters, TwoPins
from ledare.layout.stick.cases import case_drawing, fixture_goldens
from ledare.layout.stick.diagram import DiagramLayout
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

_PDKS = ("gf180mcuD", "sky130A")
_TESTDATA = Path(__file__).parent / "testdata"

# The pair above its ground tap: the tap's rail on to the left and right
# edges, vss's pin; the inputs' pins up to the top edge and the outputs'
# down to the bottom, mirror images. Each file's comment sketches it.
RAILS = _TESTDATA / "supplies_rails.txtpb"
# RAILS's picture with no declaration of its symmetry.
RAILS_PLAIN = _TESTDATA / "supplies_rails_plain.txtpb"
# RAILS's, the rail not taken on to the edges.
UNARROWED = _TESTDATA / "supplies_rails_unarrowed.txtpb"
# vss's strap on the axis from the top edge to the bottom, one pin.
STRAP = _TESTDATA / "supplies_strap.txtpb"
# STRAP's, vss's port the strap's segment at the top edge alone.
UNEXPORTED = _TESTDATA / "supplies_strap_unexported.txtpb"
# RAILS's, the inputs on columns of their own whose x the orders bound.
JOGGED = _TESTDATA / "supplies_jogged.txtpb"
# The inputs on m2 to the left and right edges, their pins there; the
# outputs unpinned.
SIDES = _TESTDATA / "edges_sides.txtpb"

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


# The pair's rows, a stick diagram of rows alone, 2 um apart
# (testdata/abutting_*.stk), by the edges at which it abuts: none, or those
# that `_drawn` names.
_ABUTTING: dict[tuple[Edge, ...], str] = {
    (): "abutting_none.stk",
    tuple(abutment.SIDES): "abutting_all.stk",
    ("top", "bottom"): "abutting_top_bottom.stk",
    ("bottom",): "abutting_bottom.stk",
}


def _placed(
    pdk_name: str,
    edges: Mapping[str, Edge] = _EDGES,
    abut: tuple[Edge, ...] = (),
) -> tuple[Layout, NativeRows]:
    """The pair's rows placed as the drawing step places a diagram's, the
    cell abutting its neighbours at `abut`'s edges, as the diagram's
    expansion states it."""
    pdk = pdks.load(pdk_name)
    layout = Layout(_block(pdk, edges), pdk)
    return layout, case_drawing.rows(layout, _ABUTTING[abut], expanded=bool(abut))


def _drawn(
    pdk_name: str,
    graph: Path,
    *,
    abut: bool | Sequence[Edge] = False,
    stated: Sequence[EdgePin] | None = None,
) -> Layout:
    """``graph`` lowered on the pair's rows on ``pdk_name``, the cell
    abutting its neighbours at ``abut``'s edges (all where True), its pins
    where ``stated`` states them."""
    edges = tuple(abutment.SIDES) if abut is True else tuple(abut or ())
    layout, _ = _placed(pdk_name, abut=edges)
    if stated is not None:
        layout.pins_at(stated)
    graph_texts.drawn(layout, graph)
    return layout


def _pins(layout: Layout, net: str) -> list[Pin]:
    return [p for p in layout.cell.pins if p.net == net]


def _stated(**positions: int) -> list[EdgePin]:
    return [EdgePin(port=port, at=Length(nm=nm)) for port, nm in positions.items()]


@generator(parameters=Parameters, ports=_ports(_EDGES))
def supplies(p: Parameters, pdk: pdks.Pdk, netlist: Netlist) -> None:
    """The block, from parameters that state where its pins stand."""
    _devices(pdk, netlist)


def stating_layout() -> DiagramLayout:
    """The pair routed by its stick diagram (testdata/abutting_stated.stk),
    whose drawing places the pins where the parameters state them."""
    return case_drawing.layout(supplies, "abutting_stated.stk")


@generator(parameters=TwoPins, ports=_ports(_EDGES))
def two_pinned(p: TwoPins, pdk: pdks.Pdk, netlist: Netlist) -> None:
    """The block, from parameters with two fields of stated pins."""
    _devices(pdk, netlist)


def two_pinned_layout() -> DiagramLayout:
    """The same diagram, never drawn: the framework refuses the parameters
    first."""
    return case_drawing.layout(two_pinned, "abutting_stated.stk")


@declares_layout(schematic=supplies)
def restating_layout(p: Parameters, layout: Layout) -> None:
    """RAILS, stating no places of its own rather than the parameters'."""
    case_drawing.rows(layout, "abutting_none.stk")
    layout.pins_at([])
    graph_texts.drawn(layout, RAILS)


@declares_layout(schematic=supplies)
def ignoring_layout(p: Parameters, layout: Layout) -> None:
    """RAILS, ignoring where the parameters state the pins."""
    case_drawing.rows(layout, "abutting_none.stk")
    graph_texts.drawn(layout, RAILS)


class AbutmentTest(unittest.TestCase):
    def test_an_abutting_cell_keeps_its_shapes_from_its_edges(self) -> None:
        for name in _PDKS:
            with self.subTest(pdk=name):
                layout = _drawn(name, RAILS, abut=True)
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
                plain = _drawn(name, RAILS)
                self.assertLess(plain.cell.bbox.area, box.area)

    def test_finish_refuses_a_shape_at_an_abutting_edge(self) -> None:
        # Drawn after the routing, an n-well at the left edge.
        layout = _drawn("gf180mcuD", RAILS, abut=True)
        box = layout.cell.bbox
        well = Rect(box.x0, box.y0 + 2000, box.x0 + 1000, box.y0 + 3000)
        layout.cell.add("nwell", well, "", cell_pb2.Shape.BLOCK)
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
        layout = _drawn("gf180mcuD", RAILS, abut=("top", "bottom"))
        box = layout.cell.bbox
        layout.cell.add(
            "nwell",
            Rect(box.x0, box.y0 + 2000, box.x0 + 1000, box.y0 + 3000),
            "",
            cell_pb2.Shape.BLOCK,
        )
        layout.finish()

    def test_a_cell_that_doesnt_abut_isnt_checked(self) -> None:
        _drawn("gf180mcuD", UNARROWED).finish()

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
        # Not marked whole, vss's port exports the strap's segment beside
        # it, at the top edge, and its segment at the bottom edge is no pin:
        # a neighbour has nothing there that it could meet.
        _drawn("gf180mcuD", UNEXPORTED).finish()
        layout = _drawn("gf180mcuD", UNEXPORTED, abut=("bottom",))
        with self.assertRaisesRegex(
            LayoutError, "um, vss is 0 um from the cell's bottom edge"
        ):
            layout.finish()
        _drawn("gf180mcuD", STRAP, abut=("bottom",)).finish()

    def test_a_shape_that_needs_more_space_keeps_more(self) -> None:
        # A narrow shape keeps half its layer's spacing from the edge, the
        # space that the layout draws two nets' metal at, so a shape that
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


class PinEdgesTest(unittest.TestCase):
    def test_finish_refuses_what_extends_the_cell_past_a_pin(self) -> None:
        # ina's column was routed to the cell's top edge: an n-well drawn
        # after the routing above it moves the edge past the pin, which
        # finish refuses, naming the wire and both edges.
        layout = _drawn("gf180mcuD", RAILS)
        box = layout.cell.bbox
        layout.cell.add(
            "nwell",
            Rect(box.x0, box.y1, box.x0 + 1000, box.y1 + 1000),
            "",
            cell_pb2.Shape.BLOCK,
        )
        with self.assertRaisesRegex(
            LayoutError,
            r"\(m3, ina\) was routed to the cell's top edge, at y = "
            + re.escape(
                f"{box.y1 / 1000:g} um, but the cell now ends at y = "
                f"{(box.y1 + 1000) / 1000:g} um: draw what extends it before the "
                "routing"
            ),
        ):
            layout.finish()
        _drawn("gf180mcuD", RAILS).finish()
        # SIDES leaves the outputs unpinned, which finish refuses on its
        # own; its inputs' pins reach the left and right edges until
        # something extends the cell past the left one, which finish
        # refuses beside it, naming ina's wire.
        for extend in (False, True):
            with self.subTest(extend=extend):
                layout = _drawn("gf180mcuD", SIDES)
                box = layout.cell.bbox
                if extend:
                    layout.cell.add(
                        "nwell",
                        Rect(box.x0 - 1000, box.y0, box.x0, box.y0 + 1000),
                        "",
                        cell_pb2.Shape.BLOCK,
                    )
                with self.assertRaisesRegex(
                    LayoutError, "port outa, outb has no pin"
                ) as raised:
                    layout.finish()
                message = str(raised.exception)
                self.assertEqual("routed to the cell's" in message, extend, message)
                if extend:
                    self.assertRegex(
                        message,
                        r"\(m2, ina\) was routed to the cell's left edge, at x = "
                        + re.escape(
                            f"{box.x0 / 1000:g} um, but the cell now ends at x = "
                            f"{(box.x0 - 1000) / 1000:g} um"
                        ),
                    )


class StatedPinsTest(unittest.TestCase):
    def test_the_lowering_fixes_stated_pins_where_they_are(self) -> None:
        for name in _PDKS:
            with self.subTest(pdk=name):
                layout = _drawn(name, JOGGED)
                (ina,) = _pins(layout, "ina")
                # Two pitches further out, mirrored, where nothing else is.
                x = (ina.rect.x0 + ina.rect.x1) // 2 - 2 * layout.column_pitch()
                moved = _drawn(name, JOGGED, stated=_stated(ina=x, inb=-x))
                (pin,) = _pins(moved, "ina")
                self.assertEqual(pin.rect.x0 + pin.rect.x1, 2 * x)
                (pin,) = _pins(moved, "inb")
                self.assertEqual(pin.rect.x0 + pin.rect.x1, -2 * x)
                moved.finish()

    def test_a_stated_place_that_the_graph_cant_take_is_infeasible(self) -> None:
        # The input's column stands on its gate's contact, whose x is fixed.
        with self.assertRaises(ConstraintError):
            _drawn("gf180mcuD", RAILS_PLAIN, stated=_stated(ina=-20000))

    def test_finish_checks_the_stated_places(self) -> None:
        layout = _drawn("gf180mcuD", RAILS)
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
        layout = _drawn("gf180mcuD", RAILS)
        layout.pins_at(_stated(ina=x + layout.tech.grid))
        with self.assertRaisesRegex(LayoutError, "port ina's pins at the cell's top"):
            layout.finish()
        layout = _drawn("gf180mcuD", RAILS)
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
        # The checks are the statements crate's, through `_core`, which
        # takes a place in nm as an i64: one beyond it raises an
        # OverflowError at the boundary.
        layout, _ = _placed("gf180mcuD", _EDGES)
        with self.assertRaisesRegex(OverflowError, "too large to convert"):
            layout.pins_at([EdgePin(port="ina", at=Length(um=1e20))])

    def test_a_layout_takes_the_places_that_the_parameters_state(self) -> None:
        pdk = pdks.load("gf180mcuD")
        (ina,) = _pins(stating_layout().draw(Parameters(), pdk), "ina")
        # A micron further out than the diagram draws it unstated.
        x = (ina.rect.x0 + ina.rect.x1) // 2 - 1000
        params = Parameters(pins=_stated(ina=x, inb=-x))
        stated = stating_layout().draw(params, pdk)
        self.assertEqual(
            [(p.rect.x0 + p.rect.x1) // 2 for p in _pins(stated, "ina")], [x]
        )
        # A layout of Python's that doesn't read them would leave the pins
        # wherever it draws them, which a diagram's drawing can't: these two
        # are `LayoutGenerator`'s, and go with it.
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
            two_pinned_layout().draw(TwoPins(), pdk)


if __name__ == "__main__":
    rest = fixture_goldens.configured(sys.argv[1:])
    unittest.main(argv=[sys.argv[0], *rest])
