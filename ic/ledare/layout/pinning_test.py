"""Tests the checks of a cell's pins (`pinning`) against the edges where a
schematic says that a parent joins its ports: on layouts drawn from
routing pictures and on pins drawn to break them; and that `finish` runs
them on every cell, whoever drew its pins."""

from __future__ import annotations

import re
import unittest

from ic.ledare import units, units_pb2
from ic.ledare.layout import pinning
from ic.ledare.layout.cell import Pin
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.inverter_case import (
    STAGE,
    draw_inverter,
    draw_stage,
    place_inverter,
)
from ic.ledare.layout.layout import Layout, LayoutError
from ic.ledare.layout.routing.pictures import draw, expand, parse
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic.schematic import (
    Edge,
    Netlist,
    PortSpec,
    generator,
    ground,
    inp,
    out,
    supply,
)

_PDKS = ("gf180mcuD", "sky130A")


def _ports(a: Edge | None = None, y: Edge | None = None) -> list[PortSpec]:
    return [inp("a", edge=a), out("y", edge=y), supply("vdd"), ground("vss")]


def _inverter(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    core = pdk.device_class("core")
    w, l = units.length_nm(p), core.min_length_nm
    netlist.add("MP", core.pmos(w=2 * w, l=l), d="y", g="a", s="vdd", b="vdd")
    netlist.add("MN", core.nmos(w=w, l=l), d="y", g="a", s="vss", b="vss")


@generator(parameters=units_pb2.Length, ports=_ports(a="bottom", y="top"))
def inverter(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """An inverter whose parent joins its input at its bottom edge and its
    output at its top."""
    _inverter(p, pdk, netlist)


@generator(parameters=units_pb2.Length, ports=_ports())
def anywhere(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """The inverter, whose parent joins its ports anywhere."""
    _inverter(p, pdk, netlist)


def _layout(pdk: pdk_lib.Pdk, edges: bool = True) -> Layout:
    block = (inverter if edges else anywhere)(units.um(1), pdk)
    return Layout(block, pdk)


class EdgesTest(unittest.TestCase):
    """Each port reaches the edge where its schematic says that a parent
    joins it."""

    def test_the_schematic_declares_edges_on_ports(self) -> None:
        pdk = pdk_lib.load("gf180mcuD")
        self.assertEqual(inverter(units.um(1), pdk).edges, {"a": "bottom", "y": "top"})
        self.assertEqual(anywhere(units.um(1), pdk).edges, {})
        # Only ports that declare an edge change the circuit, and its name.
        self.assertNotEqual(
            inverter(units.um(1), pdk).name, anywhere(units.um(1), pdk).name
        )

    def test_pins_of_a_drawn_cell(self) -> None:
        """The inverter's supplies' straps, over the cell's height, reach
        both edges, and its signals' pins the top edge from the gates and
        the drains, and not the bottom."""
        for name in _PDKS:
            with self.subTest(name):
                layout = _layout(pdk_lib.load(name), edges=False)
                draw_inverter(layout)
                cell = layout.finish()
                reached: list[dict[str, Edge]] = [
                    {"a": "top", "y": "top", "vdd": "top", "vss": "top"},
                    {"vdd": "bottom", "vss": "bottom"},
                ]
                for edges in reached:
                    self.assertEqual(pinning.unreached(cell.pins, cell.bbox, edges), [])
                box = cell.bbox
                (a,) = [pin.rect for pin in cell.pins if pin.net == "a"]
                self.assertGreater(a.y0, box.y0)
                self.assertEqual(
                    pinning.unreached(cell.pins, box, {"a": "bottom"}),
                    [
                        "port a's pins don't reach the cell's bottom edge, at y = "
                        f"{box.y0 / 1000:g} um, where the schematic says that a "
                        f"parent joins it: they reach y = {a.y0 / 1000:g} um at least"
                    ],
                )

    def test_a_stages_output_is_its_whole_column(self) -> None:
        """The stage's output's pin, which its picture marks ↕, is the whole
        of its column, from the NMOS's drain, below the gates, through the
        PMOS's drain to the top edge, so that it reaches below its input's,
        which rises from the bottom edge to the gates."""
        for name in _PDKS:
            with self.subTest(name):
                layout = _layout(pdk_lib.load(name))
                native = place_inverter(layout)
                expansion = expand(parse(STAGE), native, name="stage")
                self.assertIn(
                    "@y: port y, exporting the whole column through "
                    "wire.Y.top-pmos+1, from nmos.y.sd.access.via to the cell's "
                    "top edge",
                    expansion.explain(),
                )
                draw(layout, expansion, native)
                cell = layout.finish()
                box = cell.bbox
                (a,) = [pin.rect for pin in cell.pins if pin.net == "a"]
                (y,) = [pin.rect for pin in cell.pins if pin.net == "y"]
                self.assertEqual((a.y0, y.y1), (box.y0, box.y1))
                self.assertLess(y.y0, a.y1)

    def test_a_pin_short_of_its_edge(self) -> None:
        box = Rect(0, 0, 10_000, 20_000)
        pins = [
            Pin("a", "m3", Rect(0, 2000, 300, 20_000)),
            Pin("y", "m3", Rect(1000, 0, 1300, 15_000)),
            Pin("y", "m3", Rect(2000, 5000, 2300, 18_500)),
        ]
        edges: dict[str, Edge] = {"a": "bottom", "y": "top", "z": "top"}
        self.assertEqual(
            pinning.unreached(pins, box, edges),
            [
                "port a's pins don't reach the cell's bottom edge, at y = 0 um, "
                "where the schematic says that a parent joins it: they reach "
                "y = 2 um at least",
                "port y's pins don't reach the cell's top edge, at y = 20 um, where "
                "the schematic says that a parent joins it: they reach y = 18.5 um "
                "at most",
            ],
        )

    def test_a_pin_short_of_its_left_or_right_edge(self) -> None:
        box = Rect(0, 0, 10_000, 20_000)
        pins = [
            Pin("a", "m2", Rect(500, 1000, 10_000, 1300)),
            Pin("y", "m2", Rect(0, 3000, 9_000, 3300)),
            Pin("y", "m2", Rect(2000, 5000, 8_500, 5300)),
        ]
        self.assertEqual(
            pinning.unreached(pins, box, {"a": "left", "y": "right"}),
            [
                "port a's pins don't reach the cell's left edge, at x = 0 um, "
                "where the schematic says that a parent joins it: they reach "
                "x = 0.5 um at least",
                "port y's pins don't reach the cell's right edge, at x = 10 um, "
                "where the schematic says that a parent joins it: they reach "
                "x = 9 um at most",
            ],
        )
        self.assertEqual(pinning.unreached(pins, box, {"a": "right", "y": "left"}), [])

    def test_finish_checks_the_edges_of_a_pictures_pins(self) -> None:
        """The stage's pins reach the edges where its schematic says that a
        parent joins them: a's the bottom, and y's, its whole column, the
        top. Metal drawn above them makes the cell taller than y's pin
        reaches."""
        pdk = pdk_lib.load("gf180mcuD")
        layout = _layout(pdk)
        draw_stage(layout)
        box = layout.cell.bbox
        layout.add("m1", Rect(box.x0, box.y1 + 1000, box.x0 + 1000, box.y1 + 2000))
        with self.assertRaisesRegex(
            LayoutError,
            re.escape(
                f"port y's pins don't reach the cell's top edge, at y = "
                f"{(box.y1 + 2000) / 1000:g} um, where the schematic says that a "
                f"parent joins it: they reach y = {box.y1 / 1000:g} um at most"
            ),
        ):
            layout.finish()

    def test_finish_checks_the_edges_of_a_pin_drawn_by_hand(self) -> None:
        """A block that draws a port's pin itself (`Layout.pin`), its
        picture leaving the port out, is checked alike: y's pin over its
        column, from the NMOS's drain up to the top edge, as `draw_stage`
        drew it before the picture could, passes, and one that stops short
        of the edge doesn't."""
        unexported = STAGE.replace("║@y↕ @vss↕║", "║    @vss↕║")
        self.assertNotEqual(unexported, STAGE)
        for short in (0, 500):
            with self.subTest(short=short):
                layout = _layout(pdk_lib.load("gf180mcuD"))
                native = place_inverter(layout)
                draw(layout, expand(parse(unexported), native, name="stage"), native)
                box = layout.cell.bbox
                self.assertEqual([p for p in layout.cell.pins if p.net == "y"], [])
                (column,) = [
                    s.rect
                    for s in layout.cell.shapes
                    if (s.layer, s.net) == ("m3", "y") and s.rect.y1 == box.y1
                ]
                bottom = min(
                    s.rect.y0
                    for s in layout.cell.shapes
                    if (s.layer, s.net) == ("m3", "y")
                    and (s.rect.x0, s.rect.x1) == (column.x0, column.x1)
                )
                # A pin is on one shape of its net: the column's metal is two
                # wires, joined at the PMOS's drain, so the pin's is drawn too.
                pin = Rect(column.x0, bottom, column.x1, box.y1 - short)
                layout.add("m3", pin, "y")
                layout.pin("y", "m3", pin)
                if not short:
                    layout.finish()
                    continue
                with self.assertRaisesRegex(
                    LayoutError,
                    re.escape(
                        f"port y's pins don't reach the cell's top edge, at y = "
                        f"{box.y1 / 1000:g} um, where the schematic says that a "
                        f"parent joins it: they reach y = {pin.y1 / 1000:g} um at "
                        "most"
                    ),
                ):
                    layout.finish()


if __name__ == "__main__":
    unittest.main()
