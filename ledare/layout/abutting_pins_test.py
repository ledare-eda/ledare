"""Tests the boundary rules (`abutment`) of a cell drawn to abut its
neighbours, and that a stick diagram drawn through the Rust pipeline
(`stick_declarations`, `place_rows`, `stick_expand`, `draw`) places stated pins
where the block's parameters state them (`testdata/abutting_stated.stk`).
The lowering and `finish` checks on the kept graphs live in
`//ledare/layout/draw:draw_abutting_pins_test`."""

from __future__ import annotations

import re
import tempfile
import unittest
from collections.abc import Mapping, Sequence
from pathlib import Path
from typing import cast

from google.protobuf.message import Message

from ledare import units
from ledare.layout import abutment, cell_pb2, placed_rows_testing
from ledare.layout.cell import Cell, Pin, Shape, from_library
from ledare.layout.errors import LayoutError
from ledare.layout.geometry import Rect
from ledare.layout.layout import Layout
from ledare.layout.stated_pins_test_pb2 import Parameters, TwoPins
from ledare.layout.tech import Tech
from ledare.parameters_pb2 import EdgePin
from ledare.pdk import pdk as pdks
from ledare.schematic.intents import Symmetric
from ledare.schematic.procedural.testing import schematic_script
from ledare.schematic.schematic import (
    Block,
    Edge,
    Netlist,
    PortSpec,
    ground,
    inp,
    out,
)
from ledare.units_pb2 import Length

_STICK_EXPAND = "_main/ledare/layout/stick/expansion/stick_expand"
_DRAW = "_main/ledare/layout/draw/draw"
_DESCRIPTORS = "_main/ledare/layout/abutting_pins_descriptors.binpb"
_STATED_DIAGRAM = "_main/ledare/layout/testdata/abutting_stated.stk"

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


def _stated(**positions: int) -> list[EdgePin]:
    return [EdgePin(port=port, at=Length(nm=nm)) for port, nm in positions.items()]


_STATED_SCRIPT = """
ports([
    inp("ina", edge = "top"),
    inp("inb", edge = "top"),
    out("outa", edge = "bottom"),
    out("outb", edge = "bottom"),
    ground("vss"),
])
nmos("M1", "core", d = "outa", g = "ina", s = "vss", b = "vss", w = 4000, l = 1000, fingers = 2)
nmos("M2", "core", d = "outb", g = "inb", s = "vss", b = "vss", w = 4000, l = 1000, fingers = 2)
intents([symmetric("M1", "M2")])
"""

# The block, from parameters that state where its pins stand.
supplies = schematic_script(
    "supplies", _STATED_SCRIPT, parameters=Parameters, module=__name__
)

# The block, from parameters with two fields of stated pins.
two_pinned = schematic_script(
    "two_pinned", _STATED_SCRIPT, parameters=TwoPins, module=__name__
)


def _draw_stated(block: Block, parameters: Message, pdk: pdks.Pdk) -> Cell:
    """Draws `block` on `pdk` with `testdata/abutting_stated.stk` through
    `stick_declarations`, `place_rows`, `stick_expand`, and `draw`."""
    expand_bin = placed_rows_testing.runfile(_STICK_EXPAND)
    draw_bin = placed_rows_testing.runfile(_DRAW)
    descriptors = placed_rows_testing.runfile(_DESCRIPTORS)
    diagram = placed_rows_testing.runfile(_STATED_DIAGRAM)

    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        prep = placed_rows_testing.prepare_stick(
            work,
            block,
            pdk,
            label="//ledare/layout:abutting_stated",
            descriptors=descriptors,
            path=diagram,
            name="abutting_stated.stk",
            parameters=parameters,
        )
        expanded_path = work / "expanded.binpb"
        cells_path = work / "cells.binpb"
        placed_rows_testing.run(
            [
                str(expand_bin),
                f"--diagram={prep.diagram}",
                f"--descriptors={prep.descriptors}",
                f"--message={prep.message}",
                f"--pdks={prep.pdks_arg}",
                f"--pdk-descriptors={prep.pdk_descriptors}",
                prep.variant_flag,
                f"--rows={prep.rows}",
                f"--output={expanded_path}",
            ],
            "stick_expand on abutting_stated.stk",
        )
        placed_rows_testing.run(
            [
                str(draw_bin),
                "draw",
                f"--block={prep.label}",
                f"--variant={prep.variant}",
                f"--pdk={pdk.name}",
                f"--diagram={prep.diagram}",
                f"--descriptors={prep.descriptors}",
                f"--pdks={prep.pdks_arg}",
                f"--pdk-descriptors={prep.pdk_descriptors}",
                f"--parameters-text={prep.parameters_text}",
                f"--parameters={prep.parameters}",
                f"--circuit-in={prep.circuit}",
                f"--images={prep.images}",
                f"--pdk-descriptor={prep.descriptor}",
                f"--declarations={prep.declared}",
                f"--statements={prep.statements}",
                f"--rows={prep.rows}",
                f"--expanded={expanded_path}",
                f"--gds={work / 'drawn.gds'}",
                f"--cells={cells_path}",
                f"--drawing={work / 'drawing.binpb'}",
                f"--drawn-circuit={work / 'drawn_circuit.binpb'}",
                f"--circuit={work / 'circuit.binpb'}",
            ],
            "draw on abutting_stated.stk",
        )
        return from_library(cell_pb2.Library.FromString(cells_path.read_bytes()))


def _pins(cell: Cell, net: str) -> Sequence[Pin]:
    return [p for p in cell.pins if p.net == net]


class AbutmentTest(unittest.TestCase):
    def test_only_an_edges_own_wires_may_reach_it(self) -> None:
        tech = Tech(pdks.load("gf180mcuD"))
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
                tech = Tech(pdks.load(name))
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
        tech = Tech(pdks.load("sky130A"))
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
        # Python `Layout.abut()`'s empty-call refusal stays until Python
        # `Layout` is deleted (the Starlark host has its own explicit `abut()`
        # test, and `'middle'` is also held in `draw_abutting_pins_test`).
        pdk = pdks.load("gf180mcuD")
        netlist = Netlist()
        _devices(pdk, netlist)
        layout = Layout(netlist.build("supplies", _ports(_EDGES)), pdk)
        with self.assertRaisesRegex(LayoutError, "'middle' is no edge"):
            layout.abut(cast(Edge, "middle"))
        with self.assertRaisesRegex(LayoutError, "name the sides"):
            layout.abut()


class StatedPinsTest(unittest.TestCase):
    def test_a_layout_takes_the_places_that_the_parameters_state(self) -> None:
        pdk = pdks.load("gf180mcuD")
        unstated = _draw_stated(supplies(Parameters(), pdk), Parameters(), pdk)
        (ina,) = _pins(unstated, "ina")
        # A micron further out than the diagram draws it unstated.
        x = (ina.rect.x0 + ina.rect.x1) // 2 - 1000
        params = Parameters(pins=_stated(ina=x, inb=-x))
        stated = _draw_stated(supplies(params, pdk), params, pdk)
        self.assertEqual(
            [(p.rect.x0 + p.rect.x1) // 2 for p in _pins(stated, "ina")], [x]
        )
        # A block states its pins in one field, which the framework finds by
        # its type.
        with self.assertRaisesRegex(
            LayoutError,
            re.escape("the parameters have 2 fields of stated pins (pins, others)"),
        ):
            _draw_stated(two_pinned(TwoPins(), pdk), TwoPins(), pdk)


if __name__ == "__main__":
    unittest.main()
