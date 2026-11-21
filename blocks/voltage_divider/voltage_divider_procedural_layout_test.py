"""voltage_divider_procedural's procedural layout
(voltage_divider.stk.star), drawn in the test's process
from its script as a tool draws it (`ScriptLayout`), at the sizes of its
targets: voltage_divider_procedural's, the parameter files' chain of
three units, and voltage_divider_units2_2_procedural's, an even chain,
which turns the first unit over: where it puts its pins, on m1 on sky130A
and on m2 but for the input's on gf180mcuD, which of them a parent's
connect can join, and that a leg without units is refused at the script's
line. Their whole suites check it, its DRC and LVS among them
(:voltage_divider_procedural_<pdk>_drc, ...).

    voltage_divider_procedural_layout_test --script=<rlocation>
        --descriptors=<rlocation> --host=<rlocation>
"""

import argparse
import re
import sys
import unittest
from collections.abc import Mapping
from pathlib import Path
from typing import Any
from unittest import mock

from python.runfiles import runfiles

from blocks.voltage_divider import (
    voltage_divider_parameters,
    voltage_divider_procedural_parameters,
    voltage_divider_units2_2_procedural_parameters,
)
from blocks.voltage_divider.voltage_divider import voltage_divider
from blocks.voltage_divider.voltage_divider_pb2 import VoltageDividerParameters
from ledare import parameters
from ledare.layout import child_cells
from ledare.layout.cell import Shape
from ledare.layout.layout import Layout, LayoutError
from ledare.layout.procedural.script_layout import ScriptError, ScriptLayout
from ledare.layout.routing import DrawnGraph
from ledare.layout.stick import diagram
from ledare.layout.stick.diagram import Diagram
from ledare.pdk import pdk as pdks
from ledare.schematic.schematic import (
    Netlist,
    generator,
    ground,
    inp,
    out,
)

_PDKS = voltage_divider_parameters.PROCESSES

# The targets whose parameters the test reads, from their parameters
# libraries.
_TARGETS = {
    "voltage_divider_procedural": voltage_divider_procedural_parameters.parameters,
    "voltage_divider_units2_2_procedural": (
        voltage_divider_units2_2_procedural_parameters.parameters
    ),
}


_ARGUMENTS: argparse.Namespace


def params(target: str, pdk: str) -> VoltageDividerParameters:
    return _TARGETS[target](pdk)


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
    )


def drawn_with_shapes(
    p: VoltageDividerParameters, pdk: pdks.Pdk
) -> tuple[Layout, Mapping[str, Shape]]:
    """The block's layout drawn from its script at `p` on `pdk`, and the
    shapes that its lowering drew, by the names of the script's things
    (`DrawnGraph.shapes`), which the drawing step's `apply_lowering`
    returns and keeps no record of: the test wraps it to keep them."""
    kept: list[DrawnGraph] = []
    lowering = diagram.apply_lowering

    def keeping(*arguments: Any, **options: Any) -> DrawnGraph:
        drawn = lowering(*arguments, **options)
        kept.append(drawn)
        return drawn

    with mock.patch.object(diagram, "apply_lowering", keeping):
        layout = script_layout().draw(p, pdk)
    (drawn,) = kept
    return layout, dict(drawn.shapes)


@generator(
    parameters=VoltageDividerParameters,
    ports=[inp("vin"), out("out"), ground("vss")],
)
def parent(p: VoltageDividerParameters, pdk: pdks.Pdk, netlist: Netlist) -> None:
    """A block that places one divider, its ports the divider's."""
    child = voltage_divider(p, pdk)
    netlist.add("X", child, **{port: port for port in child.pins})


# The layers of the construction's pins, by PDK: the input's is the first
# unit's head on m1 on both; on sky130A the chain runs on m1, as its
# pictures run it, so the output's is the m1 joint and the ground's the m1
# wire down to the rail; on gf180mcuD it runs on m2, each head left by two
# landings, as its pictures run it, so the output's is the m2 joint and the
# ground's the last head's landings' m2.
_LAYERS = {
    "gf180mcuD": {("vin", "m1"), ("out", "m2"), ("vss", "m2")},
    "sky130A": {("vin", "m1"), ("out", "m1"), ("vss", "m1")},
}

# The pins of the construction's that a parent's connect joins, by PDK: its
# via's pad on the pin's layer must fit within a pin's height, which vss's
# wire down to the rail gives on sky130A, its m2 on gf180mcuD, vin's unit's
# head on both, 2.09 um tall on sky130A and 0.46 um on gf180mcuD, where the
# m1 that encloses a matched resistor's contacts by 0.12 um (step 8c) made
# it taller than the pad (0.23 um before), and out's m2 joint on gf180mcuD,
# 0.46 um wide, but not its m1 joint on sky130A, a wire of the least width
# (the pictures' pins are m3, which it joins). connect names a pin that it
# doesn't join, against its via's pad on m1, by PDK.
_JOINED = {"gf180mcuD": {"vin", "out", "vss"}, "sky130A": {"vin", "vss"}}
_PADS = {"gf180mcuD": "0.38", "sky130A": "0.32"}


class DividerProceduralLayoutTest(unittest.TestCase):
    def test_every_unit_drawn_with_its_pins(self) -> None:
        for pdk_name in _PDKS:
            pdk = pdks.load(pdk_name)
            for target in _TARGETS:
                with self.subTest(pdk=pdk_name, target=target):
                    p = params(target, pdk_name)
                    drawn = script_layout().draw(p, pdk)
                    units = p.top_units + p.bottom_units
                    self.assertEqual(drawn.drawn, {f"R{i}": 1 for i in range(units)})
                    self.assertEqual(
                        {(pin.net, pin.layer) for pin in drawn.cell.pins},
                        _LAYERS[pdk_name],
                    )
                    self.assertNotIn("m3", {s.layer for s in drawn.cell.shapes})

    def test_pins_are_where_the_script_puts_them(self) -> None:
        """The input on the first unit's free head, the output on the joint
        where the legs meet, ground on the last unit's bottom end, which the
        wire to the rail meets on sky130A, and its landings' m2 on
        gf180mcuD: the last unit is upright, and the first is turned over,
        its input at the bottom, if the chain is even."""
        for pdk_name in _PDKS:
            pdk = pdks.load(pdk_name)
            for target in _TARGETS:
                with self.subTest(pdk=pdk_name, target=target):
                    p = params(target, pdk_name)
                    layout, shapes = drawn_with_shapes(p, pdk)
                    native = layout.native_rows
                    assert native is not None
                    pins = {pin.net: pin.rect for pin in layout.cell.pins}
                    # The row's terminals, by the row's names of them.
                    placed = {name: shape.rect for name, shape in native.pins.items()}
                    first = placed["chain.R0.a"]
                    self.assertEqual(pins["vin"], first)
                    last = f"R{p.top_units + p.bottom_units - 1}"
                    end = placed[f"chain.{last}.b"]
                    if pdk_name == "sky130A":
                        # The whole m1 joint between the legs, and the whole
                        # m1 wire from the last unit's end down to the rail,
                        # as the lowering drew the script's segments.
                        joint = shapes[f"join{p.top_units - 1}"].rect
                        self.assertEqual(pins["out"], joint)
                        self.assertEqual(pins["vss"], shapes["body_return"].rect)
                    else:
                        # The joint between the legs' heads, on their line,
                        # and the ground's m2 over the last head.
                        above = placed[f"chain.R{p.top_units - 1}.b"]
                        below = placed[f"chain.R{p.top_units}.a"]
                        out = pins["out"]
                        self.assertTrue(above.x0 < out.x0 < out.x1 < below.x1)
                        self.assertTrue(above.y0 <= out.cy <= above.y1)
                        vss = pins["vss"]
                        self.assertTrue(end.x0 < vss.cx < end.x1)
                        self.assertTrue(end.y0 <= vss.cy <= end.y1)
                    head = placed[f"chain.{last}.a"]
                    rail = placed["chain.rail"]
                    self.assertTrue(rail.cy < end.cy < head.cy)
                    other = placed["chain.R0.b"]
                    even = (p.top_units + p.bottom_units) % 2 == 0
                    self.assertEqual(first.cy < other.cy, even)

    def test_which_pins_a_parent_joins(self) -> None:
        # Still `connect`'s, which checks only a pad's height and stops before
        # `finish`: a defect of the block's composition, not of this test. Its
        # pins stand inside the cell, on m1 and m2, under no open routing
        # layer, so no parent, a diagram's or Python's, finishes over them; and
        # on sky130A out's and vss's pins are 140 nm across one way, less than
        # even via1's 150 nm cut. The block's pins are to move, to edge escapes
        # or pad-sized pins under an open routing layer, with a parent that
        # finishes on both PDKs, before connect goes (stick_hierarchy.md, step
        # 9, P9b-2).
        for pdk_name in _PDKS:
            pdk = pdks.load(pdk_name)
            for target in _TARGETS:
                for net in ("vin", "out", "vss"):
                    with self.subTest(pdk=pdk_name, target=target, net=net):
                        p = params(target, pdk_name)
                        block = parent(p, pdk)
                        enclosing = Layout(
                            block,
                            pdk,
                            child_cells.drawn(block, pdk, [script_layout()]),
                        )
                        enclosing.instance("X")
                        if net in _JOINED[pdk_name]:
                            enclosing.connect(net)
                        else:
                            with self.assertRaisesRegex(
                                LayoutError,
                                f"X's pin of {net} on m1, .* um tall, shorter than "
                                f"the {re.escape(_PADS[pdk_name])} um pad of the via",
                            ):
                                enclosing.connect(net)

    def test_empty_leg_has_named_error(self) -> None:
        # The script's `fail`, at its line, before it declares its rows.
        for pdk_name in _PDKS:
            pdk = pdks.load(pdk_name)
            for target in _TARGETS:
                for leg in ("top_units", "bottom_units"):
                    with self.subTest(pdk=pdk_name, target=target, leg=leg):
                        p = params(target, pdk_name)
                        setattr(p, leg, 0)
                        with self.assertRaisesRegex(
                            ScriptError,
                            r"voltage_divider\.stk\.star:\d+:\d+: .*"
                            "the divider needs at least one unit in each leg",
                        ):
                            script_layout().draw(p, pdk)

    def test_a_variant_with_an_empty_leg_is_refused(self) -> None:
        # Before the schematic, which would read 0 units as one: a sweep's
        # variant, or a file, that empties a leg is refused by its field's
        # range (`(ledare.at_least) = 1`).
        for pdk_name in _PDKS:
            for leg in ("top_units", "bottom_units"):
                with self.subTest(pdk=pdk_name, leg=leg):
                    base = voltage_divider_parameters.parameters(pdk_name)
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
    _ARGUMENTS, rest = parser.parse_known_args()
    unittest.main(argv=[sys.argv[0], *rest])
