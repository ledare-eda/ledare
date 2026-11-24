"""Tests the checks of a cell's pins (`pinning`) against the edges where a
schematic says that a parent joins its ports: on layouts drawn from
graphs kept as text and on pins drawn to break them; and that `finish` runs
them on every cell, whoever drew its pins."""

from __future__ import annotations

import re
import unittest
from collections import OrderedDict
from collections.abc import Callable
from pathlib import Path
from types import MappingProxyType
from typing import Any, cast

from ledare import units, units_pb2
from ledare.layout import cell_pb2, pinning
from ledare.layout.cell import Pin, Shape
from ledare.layout.geometry import Rect
from ledare.layout.inverter_case import (
    STAGE,
    draw_inverter,
    draw_stage,
    place_inverter,
)
from ledare.layout.layout import Layout, LayoutError
from ledare.layout.routing import graph_texts
from ledare.layout.routing.graph import Export
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.schematic import (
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


class Unprintable:
    """A value whose repr raises, as a refusal must not call it."""

    def __repr__(self) -> str:
        raise RuntimeError("no repr")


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
        """The stage's output's pin, which its graph exports as the whole
        of its column, from the NMOS's drain, below the gates, through the
        PMOS's drain to the top edge, so that it reaches below its input's,
        which rises from the bottom edge to the gates."""
        for name in _PDKS:
            with self.subTest(name):
                layout = _layout(pdk_lib.load(name))
                place_inverter(layout)
                self.assertIn(
                    Export("y", "wire.Y.top-pmos+1", run=True),
                    graph_texts.read(STAGE).exports,
                )
                graph_texts.drawn(layout, STAGE)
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

    def test_a_pin_at_its_edge_off_its_stated_place(self) -> None:
        """Of the pins that reach their port's edge, one must be centred
        where the parameters state, along the edge; a port without pins
        there, or without an edge, is left out."""
        box = Rect(0, 0, 10_000, 20_000)
        pins = [
            Pin("a", "m3", Rect(0, 19_000, 500, 20_000)),
            Pin("y", "m2", Rect(9900, 100, 10_000, 1300)),
            Pin("y", "m2", Rect(9800, 300, 9950, 1500)),
            Pin("z", "m3", Rect(1, 1, 2, 2)),
        ]
        edges: dict[str, Edge] = {"a": "top", "y": "right", "z": "bottom"}
        self.assertEqual(
            pinning.misplaced(pins, box, edges, {"a": 250, "y": 700, "z": 3, "q": 1}),
            [],
        )
        self.assertEqual(
            pinning.misplaced(pins, box, edges, {"y": 801, "a": 251}),
            [
                "port a's pins at the cell's top edge are centred at x = 0.25 um, "
                "but the parameters state x = 0.251 um (Layout.pins_at)",
                "port y's pins at the cell's right edge are centred at y = 0.7 um, "
                "but the parameters state y = 0.801 um (Layout.pins_at)",
            ],
        )

    def test_an_unknown_edge_is_a_key_error_of_its_word(self) -> None:
        pins = [Pin("a", "m3", Rect(0, 19_000, 500, 20_000))]
        edges: Any = {"a": "up"}
        with self.assertRaises(KeyError) as raised:
            pinning.misplaced(pins, Rect(0, 0, 10_000, 20_000), edges, {"a": 1})
        self.assertEqual(raised.exception.args, ("up",))
        # Taken for the left where only its reach is read.
        self.assertEqual(
            pinning.unreached(pins, Rect(-5, 0, 10_000, 20_000), edges),
            [
                "port a's pins don't reach the cell's up edge, at x = -0.005 um, "
                "where the schematic says that a parent joins it: they reach "
                "x = 0 um at least"
            ],
        )

    def test_the_checks_take_exactly_the_types_that_they_state(self) -> None:
        """Pins, a Rect, and dicts of str to str and of str to int, each
        refused otherwise with a TypeError that names its type, never read
        another way, nor printed, as its `__repr__` could raise in the
        TypeError's place; names are valid Unicode text, and places ints of
        64 bits."""
        box = Rect(0, 0, 10_000, 20_000)
        pins = [Pin("a", "m3", Rect(0, 19_000, 500, 20_000))]
        edges: dict[str, Edge] = {"a": "top"}
        refused: list[tuple[type[Exception], str, Callable[[], object]]] = [
            (
                TypeError,
                "edges must be a dict of str to str, not OrderedDict",
                lambda: pinning.unreached(pins, box, cast(Any, OrderedDict(edges))),
            ),
            (
                TypeError,
                "edges must be a dict of str to str, not mappingproxy",
                lambda: pinning.unreached(
                    pins, box, cast(Any, MappingProxyType(edges))
                ),
            ),
            (
                TypeError,
                "edges must be a dict of str to str, not one that maps 'a' to a "
                "value of type NoneType",
                lambda: pinning.unreached(pins, box, cast(Any, {"a": None})),
            ),
            (
                TypeError,
                "edges must be a dict of str to str, not one with a key of type int",
                lambda: pinning.unreached(pins, box, cast(Any, {1: "top"})),
            ),
            (
                TypeError,
                "edges must be a dict of str to str, not one that maps 'a' to a "
                "value of type Unprintable",
                lambda: pinning.unreached(pins, box, cast(Any, {"a": Unprintable()})),
            ),
            (
                TypeError,
                "edges must be a dict of str to str, not one with a key of type "
                "Unprintable",
                lambda: pinning.unreached(pins, box, cast(Any, {Unprintable(): "top"})),
            ),
            (
                TypeError,
                "positions must be a dict of str to int, not one that maps 'a' to a "
                "value of type bool",
                lambda: pinning.misplaced(pins, box, edges, cast(Any, {"a": True})),
            ),
            (
                TypeError,
                "positions must be a dict of str to int, not one that maps 'a' to a "
                "value of type Unprintable",
                lambda: pinning.misplaced(
                    pins, box, edges, cast(Any, {"a": Unprintable()})
                ),
            ),
            (
                OverflowError,
                "positions['a'] is 9223372036854775808, past the 64 bits of a length in nm",
                lambda: pinning.misplaced(pins, box, edges, {"a": 2**63}),
            ),
            (
                TypeError,
                "pins must be Pins, not Shape",
                lambda: pinning.unreached(
                    cast(Any, [Shape("m3", box, "a")]), box, edges
                ),
            ),
            (
                UnicodeEncodeError,
                "surrogates not allowed",
                lambda: pinning.unreached([Pin("x\ud800", "m3", box)], box, edges),
            ),
            (
                UnicodeEncodeError,
                "surrogates not allowed",
                lambda: pinning.unreached(pins, box, {"x\ud800": "top"}),
            ),
        ]
        for error, words, call in refused:
            with self.subTest(words=words):
                with self.assertRaises(error) as raised:
                    call()
                self.assertIn(words, str(raised.exception))
        with self.assertRaises(TypeError):
            pinning.unreached(pins, cast(Any, (0, 0, 1, 1)), edges)

    def test_finish_checks_the_edges_of_a_graphs_pins(self) -> None:
        """The stage's pins reach the edges where its schematic says that a
        parent joins them: a's the bottom, and y's, its whole column, the
        top. Metal drawn above them makes the cell taller than y's pin
        reaches."""
        pdk = pdk_lib.load("gf180mcuD")
        layout = _layout(pdk)
        draw_stage(layout)
        box = layout.cell.bbox
        # Written into the cell directly, as a shape drawn after the routing.
        layout.cell.add(
            "m1",
            Rect(box.x0, box.y1 + 1000, box.x0 + 1000, box.y1 + 2000),
            "",
            cell_pb2.Shape.BLOCK,
        )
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
        """A block whose cell holds a port's pin drawn by hand (`Cell.pin`), its
        graph leaving the port out, is checked alike: y's pin over its
        column, from the NMOS's drain up to the top edge, as `draw_stage`
        drew it before its routing could, passes, and one that stops short
        of the edge doesn't."""
        unexported = Path(__file__).parent / "testdata" / "stage_unexported.txtpb"
        for short in (0, 500):
            with self.subTest(short=short):
                layout = _layout(pdk_lib.load("gf180mcuD"))
                place_inverter(layout)
                graph_texts.drawn(layout, unexported)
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
                layout.cell.add("m3", pin, "y", cell_pb2.Shape.BLOCK)
                layout.cell.pin("y", "m3", pin)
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
