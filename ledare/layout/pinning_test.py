# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests the edges where a schematic says that a parent joins its ports: that
the pins of layouts drawn from procedural scripts through `script_layout`,
`draw` and `finish_placed` reach them, and that `finish` checks them on every
cell, whoever drew its pins, on pins drawn to break them. The checks' own
words are the crate `pinning`'s tests' (finish/pinning_tests.rs)."""

from __future__ import annotations

import re
import tempfile
import unittest
from collections.abc import Callable
from pathlib import Path

from google.protobuf import text_format

from ledare import parameters_pb2, units, units_pb2
from ledare.layout import cell_pb2, layout_test_pb2, placed_rows_testing
from ledare.layout.cell import Cell, from_library
from ledare.layout.draw import placed_pb2 as draw_placed_pb2
from ledare.layout.errors import LayoutError
from ledare.layout.geometry import Rect
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.runfiles import own_path
from ledare.schematic.procedural.testing import schematic_script
from ledare.schematic.schematic import (
    Block,
    Edge,
)

_PDKS = ("gf180mcuD", "sky130A")
_SCRIPT_LAYOUT = own_path("ledare/layout/procedural/script_layout")
_DRAW = own_path("ledare/layout/draw/draw")
_FINISH_PLACED = own_path("ledare/layout/draw/finish_placed")
_LAYOUT_TEST_DESCRIPTORS = own_path("ledare/layout/layout_test_descriptors.binpb")
_TESTDATA = own_path("ledare/layout/testdata")
_SINGLE_CUTS_WHY = (
    "the supply's landing and the output's access on the PMOS "
    "stand too near for the lowering to prove two cuts' pads "
    "apart on both: with vdd's one cut, y's vias hold two"
)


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


class EdgesTest(unittest.TestCase):
    """Each port reaches the edge where its schematic says that a parent
    joins it."""

    def test_the_schematic_declares_edges_on_ports(self) -> None:
        pdk = pdk_testing.load("gf180mcuD")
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
                pdk = pdk_testing.load(name)
                cell, _ = _draw_script(
                    anywhere(units.um(1), pdk), pdk, "pinning_inverter.stk.star"
                )
                box = cell.bbox

                def reaching(net: str, edge: Edge) -> bool:
                    """Whether some pin of `net` reaches the cell's `edge`."""
                    rects = [pin.rect for pin in cell.pins if pin.net == net]
                    if edge == "top":
                        return any(r.y1 >= box.y1 for r in rects)
                    return any(r.y0 <= box.y0 for r in rects)

                for net in ("a", "y", "vdd", "vss"):
                    self.assertTrue(reaching(net, "top"), net)
                for net in ("vdd", "vss"):
                    self.assertTrue(reaching(net, "bottom"), net)
                (a,) = [pin.rect for pin in cell.pins if pin.net == "a"]
                self.assertGreater(a.y0, box.y0)

    def test_a_stages_output_is_its_whole_column(self) -> None:
        """The stage's output's pin, which its graph exports as the whole
        of its column, from the NMOS's drain, below the gates, through the
        PMOS's drain to the top edge, so that it reaches below its input's,
        which rises from the bottom edge to the gates."""
        for name in _PDKS:
            with self.subTest(name):
                pdk = pdk_testing.load(name)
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

    def test_finish_checks_the_edges_of_a_graphs_pins(self) -> None:
        """The stage's pins reach the edges where its schematic says that a
        parent joins them: a's the bottom, and y's, its whole column, the
        top. Metal drawn above them makes the cell taller than y's pin
        reaches."""
        pdk = pdk_testing.load("gf180mcuD")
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
        pdk = pdk_testing.load("gf180mcuD")
        block = inverter(units.um(1), pdk)
        for short in (0, 500):
            with self.subTest(short=short):
                recorded: list[tuple[Rect, Rect]] = []

                def add_pin(placed: draw_placed_pb2.Placed, drop: int = short) -> None:
                    box = _bbox_of(placed.cell)
                    kept = [p for p in placed.cell.pins if p.net != "y"]
                    del placed.cell.pins[:]
                    placed.cell.pins.extend(kept)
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
