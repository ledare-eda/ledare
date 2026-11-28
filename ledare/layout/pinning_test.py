"""Tests the checks of a cell's pins (`pinning`) against the edges where a
schematic says that a parent joins its ports: on layouts drawn from procedural
scripts through `script_layout`, `draw`, and `finish_placed`, and on pins
drawn to break them; and that `finish` runs them on every cell, whoever drew
its pins."""

from __future__ import annotations

import re
import tempfile
import unittest
from collections import OrderedDict
from collections.abc import Callable
from pathlib import Path
from types import MappingProxyType
from typing import Any, cast

from google.protobuf import text_format

from ledare import parameters_pb2, units, units_pb2
from ledare.layout import cell_pb2, layout_test_pb2, pinning, placed_rows_testing
from ledare.layout.cell import Cell, Pin, Shape, from_library
from ledare.layout.draw import placed_pb2 as draw_placed_pb2
from ledare.layout.errors import LayoutError
from ledare.layout.geometry import Rect
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.procedural.testing import schematic_script
from ledare.schematic.schematic import (
    Block,
    Edge,
    PortSpec,
    ground,
    inp,
    out,
    supply,
)

_PDKS = ("gf180mcuD", "sky130A")
_SCRIPT_LAYOUT = "_main/ledare/layout/procedural/script_layout"
_DRAW = "_main/ledare/layout/draw/draw"
_FINISH_PLACED = "_main/ledare/layout/draw/finish_placed"
_LAYOUT_TEST_DESCRIPTORS = "_main/ledare/layout/layout_test_descriptors.binpb"
_TESTDATA = "_main/ledare/layout/testdata"
_SINGLE_CUTS_WHY = (
    "the supply's landing and the output's access on the PMOS "
    "stand too near for the lowering to prove two cuts' pads "
    "apart on both: with vdd's one cut, y's vias hold two"
)


def _ports(a: Edge | None = None, y: Edge | None = None) -> list[PortSpec]:
    return [inp("a", edge=a), out("y", edge=y), supply("vdd"), ground("vss")]


def _inverter_script(
    p: units_pb2.Length,
    pdk: pdk_lib.Pdk,
    a: Edge | None = None,
    y: Edge | None = None,
) -> str:
    w = units.length_nm(p)
    length = pdk.device_class("core").min_length_nm
    a_edge = f', edge = "{a}"' if a is not None else ""
    y_edge = f', edge = "{y}"' if y is not None else ""
    return f"""
        ports([inp("a"{a_edge}), out("y"{y_edge}), supply("vdd"), ground("vss")])
        pmos("MP", "core", d = "y", g = "a", s = "vdd", b = "vdd", w = {2 * w}, l = {length})
        nmos("MN", "core", d = "y", g = "a", s = "vss", b = "vss", w = {w}, l = {length})
    """


@schematic_script(parameters=units_pb2.Length)
def inverter(p: units_pb2.Length, pdk: pdk_lib.Pdk) -> str:
    """An inverter whose parent joins its input at its bottom edge and its
    output at its top."""
    return _inverter_script(p, pdk, a="bottom", y="top")


@schematic_script(parameters=units_pb2.Length)
def anywhere(p: units_pb2.Length, pdk: pdk_lib.Pdk) -> str:
    """The inverter, whose parent joins its ports anywhere."""
    return _inverter_script(p, pdk)


def _script_parameters(pdk_name: str) -> layout_test_pb2.Stated:
    if pdk_name == "gf180mcuD":
        return layout_test_pb2.Stated(
            w=units.um(1),
            single_cuts=[parameters_pb2.SingleCuts(nets=["vdd"], why=_SINGLE_CUTS_WHY)],
        )
    return layout_test_pb2.Stated(w=units.um(1))


def _draw_script(block: Block, pdk: pdk_lib.Pdk, script_name: str) -> tuple[Cell, str]:
    """Draws `block` on `pdk` using procedural script `script_name`, returning
    the finished `Cell` and the expanded text description written by
    `script_layout`."""
    script_bin = placed_rows_testing.runfile(_SCRIPT_LAYOUT)
    draw_bin = placed_rows_testing.runfile(_DRAW)
    descriptors = placed_rows_testing.runfile(_LAYOUT_TEST_DESCRIPTORS)
    script_path = placed_rows_testing.runfile(f"{_TESTDATA}/{script_name}")
    params = _script_parameters(pdk.name)
    variant = script_name.removesuffix(".stk.star")

    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        params_path = work / "parameters.binpb"
        params_path.write_bytes(params.SerializeToString(deterministic=True))
        params_text = work / "parameters.txtpb"
        descriptor = params.DESCRIPTOR
        assert descriptor is not None
        params_text.write_text(
            f"# proto-message: {descriptor.full_name}\n"
            f"{text_format.MessageToString(params)}"
        )
        circuit_path = work / "circuit.binpb"
        circuit_path.write_bytes(block.package.SerializeToString(deterministic=True))
        descriptor_path = work / "descriptor.binpb"
        descriptor_path.write_bytes(
            pdk.descriptor.SerializeToString(deterministic=True)
        )
        declarations_path = work / "declarations.binpb"
        statements_path = work / "rows_statements.binpb"
        rows_path = work / "rows.binpb"
        expanded_path = work / "expanded.binpb"
        text_path = work / "text.txt"
        cells_path = work / "cells.binpb"

        placed_rows_testing.run(
            [
                str(script_bin),
                f"--script={script_path}",
                f"--name={script_name}",
                f"--descriptors={descriptors}",
                f"--parameters-text={params_text}",
                f"--parameters={params_path}",
                f"--circuit={circuit_path}",
                f"--pdk-descriptor={descriptor_path}",
                f"--declarations={declarations_path}",
                f"--rows-statements={statements_path}",
                f"--rows={rows_path}",
                f"--expanded={expanded_path}",
                f"--text={text_path}",
            ],
            f"script_layout on {script_name}",
        )
        placed_rows_testing.run(
            [
                str(draw_bin),
                "draw",
                f"--block=//ledare/layout:{variant}",
                f"--variant={variant}",
                f"--pdk={pdk.name}",
                f"--script={script_path}",
                f"--descriptors={descriptors}",
                "--pdks=gf180mcuD,sky130A",
                f"--parameters-text={params_text}",
                f"--parameters={params_path}",
                f"--circuit-in={circuit_path}",
                f"--pdk-descriptor={descriptor_path}",
                f"--declarations={declarations_path}",
                f"--statements={statements_path}",
                f"--rows={rows_path}",
                f"--expanded={expanded_path}",
                f"--gds={work / 'drawn.gds'}",
                f"--cells={cells_path}",
                f"--drawing={work / 'drawing.binpb'}",
                f"--drawn-circuit={work / 'drawn_circuit.binpb'}",
                f"--circuit={work / 'circuit_drawn.binpb'}",
                f"--drawn={work / 'drawn.binpb'}",
                f"--lowered-rows={work / 'lowered_rows.binpb'}",
            ],
            f"draw on {script_name}",
        )
        cell = from_library(cell_pb2.Library.FromString(cells_path.read_bytes()))
        return cell, text_path.read_text()


def _lower_and_finish_edited(
    block: Block,
    pdk: pdk_lib.Pdk,
    script_name: str,
    edit: Callable[[draw_placed_pb2.Placed], None],
) -> Cell:
    """Lowers `script_name` on `block` / `pdk` via `script_layout` +
    `draw --lowered`, applies `edit` to the lowered `Placed` state, and
    finishes it through `finish_placed`."""
    script_bin = placed_rows_testing.runfile(_SCRIPT_LAYOUT)
    draw_bin = placed_rows_testing.runfile(_DRAW)
    finish_bin = placed_rows_testing.runfile(_FINISH_PLACED)
    descriptors = placed_rows_testing.runfile(_LAYOUT_TEST_DESCRIPTORS)
    script_path = placed_rows_testing.runfile(f"{_TESTDATA}/{script_name}")
    params = _script_parameters(pdk.name)
    variant = script_name.removesuffix(".stk.star")

    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        params_path = work / "parameters.binpb"
        params_path.write_bytes(params.SerializeToString(deterministic=True))
        params_text = work / "parameters.txtpb"
        descriptor = params.DESCRIPTOR
        assert descriptor is not None
        params_text.write_text(
            f"# proto-message: {descriptor.full_name}\n"
            f"{text_format.MessageToString(params)}"
        )
        circuit_path = work / "circuit.binpb"
        circuit_path.write_bytes(block.package.SerializeToString(deterministic=True))
        descriptor_path = work / "descriptor.binpb"
        descriptor_path.write_bytes(
            pdk.descriptor.SerializeToString(deterministic=True)
        )
        declarations_path = work / "declarations.binpb"
        statements_path = work / "rows_statements.binpb"
        rows_path = work / "rows.binpb"
        expanded_path = work / "expanded.binpb"
        lowered_path = work / "lowered.binpb"
        edited_path = work / "edited.binpb"
        cells_path = work / "cells.binpb"

        placed_rows_testing.run(
            [
                str(script_bin),
                f"--script={script_path}",
                f"--name={script_name}",
                f"--descriptors={descriptors}",
                f"--parameters-text={params_text}",
                f"--parameters={params_path}",
                f"--circuit={circuit_path}",
                f"--pdk-descriptor={descriptor_path}",
                f"--declarations={declarations_path}",
                f"--rows-statements={statements_path}",
                f"--rows={rows_path}",
                f"--expanded={expanded_path}",
                f"--text={work / 'text.txt'}",
            ],
            f"script_layout on {script_name}",
        )
        placed_rows_testing.run(
            [
                str(draw_bin),
                "draw",
                f"--block=//ledare/layout:{variant}",
                f"--variant={variant}",
                f"--pdk={pdk.name}",
                f"--script={script_path}",
                f"--descriptors={descriptors}",
                "--pdks=gf180mcuD,sky130A",
                f"--parameters-text={params_text}",
                f"--parameters={params_path}",
                f"--circuit-in={circuit_path}",
                f"--pdk-descriptor={descriptor_path}",
                f"--declarations={declarations_path}",
                f"--statements={statements_path}",
                f"--rows={rows_path}",
                f"--expanded={expanded_path}",
                f"--gds={work / 'unused.gds'}",
                f"--cells={work / 'unused_cells.binpb'}",
                f"--drawing={work / 'unused_drawing.binpb'}",
                f"--drawn-circuit={work / 'unused_drawn.binpb'}",
                f"--circuit={work / 'unused_circuit.binpb'}",
                f"--lowered={lowered_path}",
            ],
            f"draw --lowered on {script_name}",
        )
        placed = draw_placed_pb2.Placed.FromString(lowered_path.read_bytes())
        edit(placed)
        edited_path.write_bytes(placed.SerializeToString())
        placed_rows_testing.run(
            [
                str(finish_bin),
                f"--placed={edited_path}",
                f"--declarations={declarations_path}",
                f"--circuit-in={circuit_path}",
                f"--pdk-descriptor={descriptor_path}",
                f"--cells={cells_path}",
            ],
            f"finish_placed on {script_name}",
        )
        return from_library(cell_pb2.Library.FromString(cells_path.read_bytes()))


def _bbox_of(geometry: cell_pb2.Geometry) -> Rect:
    rects = [Rect.of(s.rect) for s in geometry.shapes] + [
        Rect.of(p.rect) for p in geometry.pins
    ]
    return Rect.bounding(rects)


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
                pdk = pdk_lib.load(name)
                cell, _ = _draw_script(
                    anywhere(units.um(1), pdk), pdk, "pinning_inverter.stk.star"
                )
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
                pdk = pdk_lib.load(name)
                cell, expanded_text = _draw_script(
                    inverter(units.um(1), pdk), pdk, "pinning_stage.stk.star"
                )
                self.assertIn(
                    "  y at wire.Y.top-pmos+1, its whole straight run\n",
                    expanded_text,
                )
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
        block = inverter(units.um(1), pdk)
        recorded: list[Rect] = []

        def add_above(placed: draw_placed_pb2.Placed) -> None:
            box = _bbox_of(placed.cell)
            recorded.append(box)
            added = placed.cell.shapes.add(
                layer="m1", net="", source=cell_pb2.Shape.BLOCK
            )
            added.rect.CopyFrom(
                cell_pb2.Rect(
                    x0=box.x0, y0=box.y1 + 1000, x1=box.x0 + 1000, y1=box.y1 + 2000
                )
            )

        with self.assertRaises(LayoutError) as raised:
            _lower_and_finish_edited(block, pdk, "pinning_stage.stk.star", add_above)
        (box,) = recorded
        self.assertRegex(
            str(raised.exception),
            re.escape(
                f"port y's pins don't reach the cell's top edge, at y = "
                f"{(box.y1 + 2000) / 1000:g} um, where the schematic says that a "
                f"parent joins it: they reach y = {box.y1 / 1000:g} um at most"
            ),
        )

    def test_finish_checks_the_edges_of_a_pin_drawn_by_hand(self) -> None:
        """A block whose cell holds a port's pin drawn by hand, its graph
        leaving the port out, is checked alike: y's pin over its column, from
        the NMOS's drain up to the top edge, passes, and one that stops short
        of the edge doesn't."""
        pdk = pdk_lib.load("gf180mcuD")
        block = inverter(units.um(1), pdk)
        for short in (0, 500):
            with self.subTest(short=short):
                recorded: list[tuple[Rect, Rect]] = []

                def add_pin(placed: draw_placed_pb2.Placed, drop: int = short) -> None:
                    box = _bbox_of(placed.cell)
                    self.assertEqual([p for p in placed.cell.pins if p.net == "y"], [])
                    (column,) = [
                        Rect.of(s.rect)
                        for s in placed.cell.shapes
                        if (s.layer, s.net) == ("m3", "y") and s.rect.y1 == box.y1
                    ]
                    bottom = min(
                        s.rect.y0
                        for s in placed.cell.shapes
                        if (s.layer, s.net) == ("m3", "y")
                        and (s.rect.x0, s.rect.x1) == (column.x0, column.x1)
                    )
                    # A pin is on one shape of its net: the column's metal is two
                    # wires, joined at the PMOS's drain, so the pin's is drawn too.
                    pin_rect = Rect(column.x0, bottom, column.x1, box.y1 - drop)
                    recorded.append((box, pin_rect))
                    rect_msg = cell_pb2.Rect(
                        x0=pin_rect.x0,
                        y0=pin_rect.y0,
                        x1=pin_rect.x1,
                        y1=pin_rect.y1,
                    )
                    added = placed.cell.shapes.add(
                        layer="m3", net="y", source=cell_pb2.Shape.BLOCK
                    )
                    added.rect.CopyFrom(rect_msg)
                    pinned = placed.cell.pins.add(net="y", layer="m3")
                    pinned.rect.CopyFrom(rect_msg)

                if not short:
                    _lower_and_finish_edited(
                        block, pdk, "pinning_stage_unexported.stk.star", add_pin
                    )
                    continue
                with self.assertRaises(LayoutError) as raised:
                    _lower_and_finish_edited(
                        block, pdk, "pinning_stage_unexported.stk.star", add_pin
                    )
                ((box, pin_rect),) = recorded
                self.assertRegex(
                    str(raised.exception),
                    re.escape(
                        f"port y's pins don't reach the cell's top edge, at y = "
                        f"{box.y1 / 1000:g} um, where the schematic says that a "
                        f"parent joins it: they reach y = {pin_rect.y1 / 1000:g} um at "
                        "most"
                    ),
                )


if __name__ == "__main__":
    unittest.main()
