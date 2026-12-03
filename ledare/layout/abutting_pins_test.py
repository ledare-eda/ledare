# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests that a stick diagram drawn through the Rust pipeline
(`stick_declarations`, `place_rows`, `stick_expand`, `draw`) places stated pins
where the block's parameters state them (`testdata/abutting_stated.stk`).
The boundary rules of a cell drawn to abut its neighbours, the lowering's and
`finish`'s checks on the kept graphs, live in
`//ledare/layout/draw:draw_abutting_pins_test`."""

from __future__ import annotations

import re
import tempfile
import unittest
from collections.abc import Sequence
from pathlib import Path

from google.protobuf.message import Message

from ledare.layout import cell_pb2, placed_rows_testing
from ledare.layout.cell import Cell, Pin, from_library
from ledare.layout.errors import LayoutError
from ledare.layout.stated_pins_test_pb2 import Parameters, TwoPins
from ledare.parameters_pb2 import EdgePin
from ledare.pdk import pdk as pdks
from ledare.pdk import testing as pdk_testing
from ledare.runfiles import own_path
from ledare.schematic.procedural.testing import schematic_script
from ledare.schematic.schematic import Block
from ledare.units_pb2 import Length

_STICK_EXPAND = own_path("ledare/layout/stick/expansion/stick_expand")
_DRAW = own_path("ledare/layout/draw/draw")
_DESCRIPTORS = own_path("ledare/layout/abutting_pins_descriptors.binpb")
_STATED_DIAGRAM = own_path("ledare/layout/testdata/abutting_stated.stk")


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


class StatedPinsTest(unittest.TestCase):
    def test_a_layout_takes_the_places_that_the_parameters_state(self) -> None:
        pdk = pdk_testing.load("gf180mcuD")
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
