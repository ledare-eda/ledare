# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""voltage_divider_procedural's procedural layout
(voltage_divider.stk.star), drawn in the test's process
from its script as a tool draws it (`ScriptLayout`), at the sizes of its
targets: voltage_divider_procedural's, the parameter files' chain of
three units, and voltage_divider_units2_2_procedural's, an even chain,
which turns the first unit over: where it puts its pins, at 1 + 2 and 3 + 1
too, the default layout's m3 straps and column, beside the row and over the
joint between the legs, out to the cell's edges; that a diagram parent
(voltage_divider_parent.stk) reaches every pin from outside the
cell and finishes, on both PDKs; and that a leg without units is refused,
naming its field, before the script draws it. Their whole suites check it, its DRC and LVS among them
(:voltage_divider_procedural_<pdk>_drc, ...).

    voltage_divider_procedural_layout_test --script=<rlocation>
        --descriptors=<rlocation> --host=<rlocation> --parent=<rlocation>
        --stick-declarations=<rlocation> --stick-expand=<rlocation>
        --pdk-descriptors=<rlocation>
"""

import argparse
import re
import sys
import unittest
from pathlib import Path

from python.runfiles import runfiles

from blocks.voltage_divider.voltage_divider_pb2 import VoltageDividerParameters
from ledare import block as block_lib
from ledare import parameters
from ledare.layout import child_cells
from ledare.layout.drawers import diagram_drawer
from ledare.layout.drawers.script_drawer import ScriptLayout
from ledare.layout.geometry import Rect
from ledare.layout.stick import diagram
from ledare.layout.stick.diagram import Diagram
from ledare.pdk import testing as pdk_testing
from ledare.schematic.procedural.testing import schematic_script
from ledare.schematic.schematic import SchematicError

VOLTAGE_DIVIDER = block_lib.load("//blocks/voltage_divider:voltage_divider")
VOLTAGE_DIVIDER_PROCEDURAL = block_lib.load(
    "//blocks/voltage_divider:voltage_divider_procedural"
)
VOLTAGE_DIVIDER_UNITS2_2_PROCEDURAL = block_lib.load(
    "//blocks/voltage_divider:voltage_divider_units2_2_procedural"
)
voltage_divider = VOLTAGE_DIVIDER.generator

_PDKS = VOLTAGE_DIVIDER.processes

# The targets whose parameters the test reads, from their descriptions.
_TARGETS = {
    "voltage_divider_procedural": VOLTAGE_DIVIDER_PROCEDURAL,
    "voltage_divider_units2_2_procedural": (VOLTAGE_DIVIDER_UNITS2_2_PROCEDURAL),
}


_ARGUMENTS: argparse.Namespace


def params(target: str, pdk: str) -> VoltageDividerParameters:
    return _TARGETS[target].parameters(pdk, VoltageDividerParameters)


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def script_layout() -> ScriptLayout:
    """The block's layout, drawn from its script by the build's two steps
    in the test's process, as `ScriptLayout.of` reads the block's
    reference."""
    return ScriptLayout(
        voltage_divider,
        Diagram(
            _runfile(_ARGUMENTS.script),
            _runfile(_ARGUMENTS.descriptors),
            tuple(_PDKS),
            "//blocks/voltage_divider:voltage_divider_procedural",
            script=True,
        ),
        _runfile(_ARGUMENTS.host),
        draw_program=_runfile(_ARGUMENTS.draw),
    )


def parent_layout() -> diagram_drawer.DiagramLayout:
    """What draws the test's parent of the divider from its diagram
    (voltage_divider_parent.stk), from the cells that the
    divider's script drew."""
    return diagram_drawer.DiagramLayout(
        parent,
        Diagram(
            _runfile(_ARGUMENTS.parent),
            _runfile(_ARGUMENTS.descriptors),
            tuple(_PDKS),
            "//blocks/voltage_divider:voltage_divider_procedural's parent",
        ),
        diagram.Programs(
            _runfile(_ARGUMENTS.stick_declarations),
            _runfile(_ARGUMENTS.stick_expand),
            _runfile(_ARGUMENTS.pdk_descriptors),
            _runfile(_ARGUMENTS.draw),
        ),
    )


parent = schematic_script(
    "parent",
    """
    ports([inp("vin"), out("out"), ground("vss")])
    instance("X", child("divider"), vin = net("vin"), out = net("out"), vss = net("vss"))
    """,
    parameters=VoltageDividerParameters,
    children={"divider": voltage_divider},
    module=__name__,
)


# The construction's pins, by port, on both PDKs: each on m3, the default
# layout's, which reach the cell's edges, where a parent continues them from
# outside the cell, which fills every layer on sky130A.
_LAYERS = {("vin", "m3"), ("out", "m3"), ("vss", "m3")}


# The chains that the pin test draws, each a target's parameters with its
# legs, where given, (top, bottom), in place of the target's: the targets'
# own, whose top legs are two units, and two whose top leg's parity differs
# from the chain's, at the parameter files' units.
_CHAINS: list[tuple[str, tuple[int, int] | None]] = [
    ("voltage_divider_procedural", None),
    ("voltage_divider_units2_2_procedural", None),
    ("voltage_divider_procedural", (1, 2)),
    ("voltage_divider_procedural", (3, 1)),
]


class DividerProceduralLayoutTest(unittest.TestCase):
    def test_every_unit_drawn_with_its_pins(self) -> None:
        for pdk_name in _PDKS:
            pdk = pdk_testing.load(pdk_name)
            for target in _TARGETS:
                with self.subTest(pdk=pdk_name, target=target):
                    p = params(target, pdk_name)
                    drawn = script_layout().draw(p, pdk)
                    units = p.top_units + p.bottom_units
                    self.assertEqual(drawn.drawn, {f"R{i}": 1 for i in range(units)})
                    self.assertEqual(
                        {(pin.net, pin.layer) for pin in drawn.cell.pins}, _LAYERS
                    )

    def test_pins_are_where_the_script_puts_them(self) -> None:
        """vin's strap left of the row and vss's right of it, each from the
        cell's bottom edge to its top; out's column from the joint between
        the legs, between the units that it joins, to the edge on that
        joint's side: the top where the last top unit is turned over, as
        for an odd bottom leg; and the last unit upright, the first turned
        over, its input at the bottom, if the chain is even. At the targets'
        chains, whose top legs are two units, and at 1 + 2 and 3 + 1, whose
        top legs' parity differs from the whole chain's, so that out's edge
        follows the bottom leg's, not the chain's."""
        for pdk_name in _PDKS:
            pdk = pdk_testing.load(pdk_name)
            for target, legs in _CHAINS:
                with self.subTest(pdk=pdk_name, target=target, legs=legs):
                    p = params(target, pdk_name)
                    if legs is not None:
                        p.top_units, p.bottom_units = legs
                    layout = script_layout().draw(p, pdk)
                    rows = layout.lowered_rows
                    assert rows is not None
                    box = layout.cell.bbox
                    pins = {pin.net: pin.rect for pin in layout.cell.pins}
                    # The row's terminals, by the row's names of them.
                    placed = {pin.name: Rect.of(pin.shape.rect) for pin in rows.pins}
                    units = p.top_units + p.bottom_units
                    heads = [
                        placed[f"chain.R{k}.{end}"]
                        for k in range(units)
                        for end in "ab"
                    ]
                    row_x0 = min(r.x0 for r in heads)
                    row_x1 = max(r.x1 for r in heads)
                    for net in ("vin", "vss"):
                        pin = pins[net]
                        self.assertEqual((pin.y0, pin.y1), (box.y0, box.y1), net)
                    self.assertLess(pins["vin"].x1, row_x0)
                    self.assertGreater(pins["vss"].x0, row_x1)
                    above = placed[f"chain.R{p.top_units - 1}.b"]
                    below = placed[f"chain.R{p.top_units}.a"]
                    out = pins["out"]
                    self.assertTrue(above.x0 < out.x0 < out.x1 < below.x1)
                    if p.bottom_units % 2:
                        self.assertEqual(out.y1, box.y1)
                        self.assertLessEqual(out.y0, above.y1)
                    else:
                        self.assertEqual(out.y0, box.y0)
                        self.assertGreaterEqual(out.y1, above.y0)
                    first = placed["chain.R0.a"]
                    end = placed[f"chain.R{units - 1}.b"]
                    head = placed[f"chain.R{units - 1}.a"]
                    rail = placed["chain.rail"]
                    self.assertTrue(rail.cy < end.cy < head.cy)
                    other = placed["chain.R0.b"]
                    self.assertEqual(first.cy < other.cy, units % 2 == 0)

    def test_a_diagram_parent_reaches_every_pin(self) -> None:
        # A diagram parent, voltage_divider_parent.stk, places
        # the divider as a row of one cell, as its script draws it, which
        # leaves no layer open: it reaches each m3 pin from outside the
        # cell, a strap on m3 from the pin's end at the edge to a column
        # beyond it, vin's and vss's at the top and out's at its own edge,
        # up to an m4 track, the parent's port, and finishes.
        for pdk_name in _PDKS:
            pdk = pdk_testing.load(pdk_name)
            for target in _TARGETS:
                with self.subTest(pdk=pdk_name, target=target):
                    p = params(target, pdk_name)
                    children = child_cells.drawn(parent(p, pdk), pdk, [script_layout()])
                    drawn = parent_layout().draw(p, pdk, children)
                    own = {s.net for s in drawn.cell.shapes if s.layer == "m4"}
                    self.assertEqual(own, {"vin", "out", "vss"})
                    self.assertEqual(
                        sorted(pin.net for pin in drawn.cell.pins),
                        ["out", "vin", "vss"],
                    )

    def test_empty_leg_has_named_error(self) -> None:
        # Refused before the script runs, by the leg's field's range
        # (`(ledare.at_least) = 1`), naming it: the generator holds the
        # parameters that it is called with to their ranges, as a file's
        # are, so the script's own `fail` stays a guard that a drawing
        # never reaches.
        for pdk_name in _PDKS:
            pdk = pdk_testing.load(pdk_name)
            for target in _TARGETS:
                for leg in ("top_units", "bottom_units"):
                    with self.subTest(pdk=pdk_name, target=target, leg=leg):
                        p = params(target, pdk_name)
                        setattr(p, leg, 0)
                        with self.assertRaisesRegex(
                            SchematicError,
                            re.escape(
                                f"voltage_divider: {leg} is 0, but must be at least 1"
                            ),
                        ):
                            script_layout().draw(p, pdk)

    def test_a_variant_with_an_empty_leg_is_refused(self) -> None:
        # Before the schematic, which would read 0 units as one: a sweep's
        # variant, or a file, that empties a leg is refused by its field's
        # range (`(ledare.at_least) = 1`).
        for pdk_name in _PDKS:
            for leg in ("top_units", "bottom_units"):
                with self.subTest(pdk=pdk_name, leg=leg):
                    base = VOLTAGE_DIVIDER.parameters(
                        pdk_name, VoltageDividerParameters
                    )
                    with self.assertRaisesRegex(
                        parameters.ParameterError,
                        re.escape(f"variant: {leg} is 0, but must be at least 1"),
                    ):
                        parameters.overridden(base, f"{leg}: 0", "variant")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--script", required=True)
    parser.add_argument("--descriptors", required=True)
    parser.add_argument("--host", required=True)
    parser.add_argument("--parent", required=True)
    parser.add_argument("--stick-declarations", required=True)
    parser.add_argument("--stick-expand", required=True)
    parser.add_argument("--pdk-descriptors", required=True)
    parser.add_argument("--draw", required=True)
    _ARGUMENTS, rest = parser.parse_known_args()
    unittest.main(argv=[sys.argv[0], *rest])
