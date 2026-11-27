"""The divider's own rules for its layout, drawn from its stick diagram
(voltage_divider.stk) at the sizes that its targets declare: the parameter
files' chain of three units, and `voltage_divider_units2_2`'s even chain,
which turns the first unit over: its m3 pins, where the diagram exports
them, which a diagram parent reaches from outside the cell
(voltage_divider_parent.stk); the widths that its parameters state; and
the chains that its diagram refuses. Each is drawn in the test's process as a tool draws
the block (ledare/layout/stick/diagram.py, `DiagramLayout`), in a fraction
of a second. What its layout actions draw is pinned by the block's layout
golden; the tests of Ledare on its diagram are
//framework_tests:voltage_divider_stick_test.

    voltage_divider_layout_test --diagram=<rlocation> --parent=<rlocation>
        --cells=<target>|<pdk>|<rlocation> ...
        --descriptors=<rlocation> --stick-declarations=<rlocation>
        --stick-expand=<rlocation> --pdk-descriptors=<rlocation>
"""

from __future__ import annotations

import argparse
import re
import sys
import unittest
from pathlib import Path

from python.runfiles import runfiles

from blocks.voltage_divider import (
    voltage_divider_parameters,
    voltage_divider_units2_2_parameters,
)
from blocks.voltage_divider.voltage_divider import voltage_divider
from blocks.voltage_divider.voltage_divider_pb2 import VoltageDividerParameters
from ledare.layout import cell_pb2
from ledare.layout.child_cells import ChildCell, ChildCells
from ledare.layout.geometry import Rect
from ledare.layout.layout import NativeRow
from ledare.layout.stick import diagram
from ledare.pdk import pdk as pdks
from ledare.schematic.schematic import Netlist, generator, ground, inp, out

_PDKS = voltage_divider_parameters.PROCESSES
_BLOCK = "//blocks/voltage_divider:voltage_divider"

# The targets whose parameters the test reads, from their parameters
# libraries.
_TARGETS = {
    "voltage_divider": voltage_divider_parameters.parameters,
    "voltage_divider_units2_2": voltage_divider_units2_2_parameters.parameters,
}


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


class _Files:
    """The test's files, from its arguments."""

    diagram: Path
    parent: Path
    descriptors: Path
    # The cells that each target's layout action drew on each PDK.
    cells: dict[tuple[str, str], Path]
    programs: diagram.Programs


def params(target: str, pdk: str) -> VoltageDividerParameters:
    return _TARGETS[target](pdk)


def _layout() -> diagram.DiagramLayout:
    """What draws the block from its diagram, afresh: a `DiagramLayout`
    keeps each cell that it draws."""
    return diagram.DiagramLayout(
        voltage_divider,
        diagram.Diagram(_Files.diagram, _Files.descriptors, tuple(_PDKS), _BLOCK),
        _Files.programs,
    )


def _parent() -> diagram.DiagramLayout:
    """What draws the test's parent of the divider from its diagram
    (voltage_divider_parent.stk)."""
    return diagram.DiagramLayout(
        parent,
        diagram.Diagram(
            _Files.parent, _Files.descriptors, tuple(_PDKS), f"{_BLOCK}'s parent"
        ),
        _Files.programs,
    )


def _drawn(target: str, pdk_name: str) -> diagram.DrawnLayout:
    """The block drawn from its diagram at `target`'s parameters."""
    return _layout().draw(params(target, pdk_name), pdks.load(pdk_name))


@generator(
    parameters=VoltageDividerParameters,
    ports=[inp("vin"), out("out"), ground("vss")],
)
def parent(p: VoltageDividerParameters, pdk: pdks.Pdk, netlist: Netlist) -> None:
    """A block that places one divider, its ports the divider's."""
    child = voltage_divider(p, pdk)
    netlist.add("X", child, **{port: port for port in child.pins})


def at(row: NativeRow, unit: str, end: str) -> Rect:
    """The m1 of terminal ``end`` of ``unit`` in ``row``."""
    contact = row.terminal(unit, end)
    assert contact is not None
    return contact.shape.rect


class DividerLayoutTest(unittest.TestCase):
    def test_every_unit_drawn_with_m3_pins(self) -> None:
        for pdk_name in _PDKS:
            for target in _TARGETS:
                with self.subTest(pdk=pdk_name, target=target):
                    p = params(target, pdk_name)
                    layout = _drawn(target, pdk_name)
                    native = layout.native_rows
                    assert native is not None
                    units = p.top_units + p.bottom_units
                    self.assertEqual(native.strips, {f"R{i}": 1 for i in range(units)})
                    self.assertEqual(
                        {(pin.net, pin.layer) for pin in layout.cell.pins},
                        {("vin", "m3"), ("out", "m3"), ("vss", "m3")},
                    )

    def test_pins_are_where_the_diagram_exports_them(self) -> None:
        """vin's and vss's columns beside the row, from the bottom edge to
        the top, vin's left of the first unit and vss's right of the last;
        out's column over the joint where the legs meet, to the nearer
        edge. The last unit is upright, and the first is turned over, its
        input at the bottom, if the chain is even."""
        for pdk_name in _PDKS:
            for target in _TARGETS:
                with self.subTest(pdk=pdk_name, target=target):
                    p = params(target, pdk_name)
                    layout = _drawn(target, pdk_name)
                    cell = layout.cell
                    native = layout.native_rows
                    assert native is not None
                    (row,) = native.rows
                    box = cell.bbox
                    pins = {pin.net: pin.rect for pin in cell.pins}
                    last = f"R{p.top_units + p.bottom_units - 1}"
                    for net in ("vin", "vss"):
                        self.assertEqual(
                            (pins[net].y0, pins[net].y1), (box.y0, box.y1), net
                        )
                    self.assertLess(pins["vin"].x1, at(row, "R0", "a").x0)
                    self.assertGreater(pins["vss"].x0, at(row, last, "b").x1)
                    left = at(row, f"R{p.top_units - 1}", "b")
                    right = at(row, f"R{p.top_units}", "a")
                    self.assertTrue(
                        left.x0 <= pins["out"].x0 < pins["out"].x1 <= right.x1
                    )
                    joint_on_top = left.cy > row.active.cy
                    if joint_on_top:
                        self.assertEqual(pins["out"].y1, box.y1)
                    else:
                        self.assertEqual(pins["out"].y0, box.y0)
                    end, head = at(row, last, "b"), at(row, last, "a")
                    assert row.rail is not None
                    self.assertTrue(row.rail.shape.rect.cy < end.cy < head.cy)
                    even = (p.top_units + p.bottom_units) % 2 == 0
                    first = at(row, "R0", "a")
                    self.assertEqual(first.cy < at(row, "R0", "b").cy, even)
                    self.assertEqual(joint_on_top, not even)

    def test_a_diagram_parent_reaches_every_pin(self) -> None:
        # A diagram parent, voltage_divider_parent.stk, places the divider
        # as a row of one cell, the cell that its build drew, which leaves no
        # layer open: it reaches each m3 pin from outside the cell, a column
        # on m3 standing on the pin, out of the edge that it reaches, vin's
        # and vss's either and out's its own, to an m4 track beyond it, the
        # parent's port.
        for pdk_name in _PDKS:
            pdk = pdks.load(pdk_name)
            for target in _TARGETS:
                with self.subTest(pdk=pdk_name, target=target):
                    built = cell_pb2.Library.FromString(
                        _Files.cells[target, pdk_name].read_bytes()
                    )
                    children = ChildCells(
                        [ChildCell.of_library(built, f"{target}'s build")]
                    )
                    drawn = _parent().draw(params(target, pdk_name), pdk, children)
                    own = {s.net for s in drawn.cell.shapes if s.layer == "m4"}
                    self.assertEqual(own, {"vin", "out", "vss"})
                    self.assertEqual(
                        sorted(pin.net for pin in drawn.cell.pins),
                        ["out", "vin", "vss"],
                    )

    def test_other_chains_are_refused_by_name(self) -> None:
        # The diagram writes the targets' chains, 2 + 1 and 2 + 2: its
        # `require`, which its front end checks in the variant before it
        # declares the row, refuses another, and names the block that draws
        # any.
        for pdk_name in _PDKS:
            pdk = pdks.load(pdk_name)
            for top, bottom in ((1, 1), (1, 2), (3, 1), (4, 3)):
                with self.subTest(pdk=pdk_name, chain=(top, bottom)):
                    p = params("voltage_divider", pdk_name)
                    p.top_units, p.bottom_units = top, bottom
                    with self.assertRaises(diagram.DiagramError) as raised:
                        _layout().draw(p, pdk)
                    self.assertEqual(raised.exception.stage, "declarations")
                    self.assertRegex(
                        str(raised.exception),
                        re.escape("the chains are written for 2 + 1 and 2 + 2 units")
                        + r"(.|\n)*voltage_divider_procedural",
                    )

    def test_a_width_sizes_the_nets_that_the_diagram_draws_above_m1(self) -> None:
        # On gf180mcuD the diagram runs every net of the chain on m2 and
        # m3; on sky130A its joints are m1, which a width doesn't size, so
        # there it sizes the straps, out's column and the rail's feed. Its
        # `width` statements give each the parameters' width, and the
        # columns' pins are as wide.
        widths = {"gf180mcuD": 570, "sky130A": 600}
        for target in _TARGETS:
            for pdk_name in _PDKS:
                with self.subTest(pdk=pdk_name, target=target):
                    p = params(target, pdk_name)
                    w = widths[pdk_name]
                    p.wire_width.nm = w
                    layout = _layout().draw(p, pdks.load(pdk_name))
                    pins = {pin.net: pin.rect for pin in layout.cell.pins}
                    self.assertEqual((pins["vin"].width, pins["vss"].width), (w, w))


def main(argv: list[str]) -> None:
    p = argparse.ArgumentParser()
    p.add_argument("--diagram", required=True)
    p.add_argument("--parent", required=True)
    p.add_argument("--cells", action="append", default=[])
    p.add_argument("--descriptors", required=True)
    p.add_argument("--stick-declarations", required=True)
    p.add_argument("--stick-expand", required=True)
    p.add_argument("--pdk-descriptors", required=True)
    p.add_argument("--draw", required=True)
    args, rest = p.parse_known_args(argv[1:])
    _Files.diagram = _runfile(args.diagram)
    _Files.parent = _runfile(args.parent)
    _Files.cells = {}
    for argument in args.cells:
        target, pdk, rlocation = argument.split("|")
        _Files.cells[target, pdk] = _runfile(rlocation)
    _Files.descriptors = _runfile(args.descriptors)
    _Files.programs = diagram.Programs(
        _runfile(args.stick_declarations),
        _runfile(args.stick_expand),
        _runfile(args.pdk_descriptors),
        _runfile(args.draw),
    )
    ran = unittest.main(argv=[argv[0], *rest], exit=False)
    sys.exit(not ran.result.wasSuccessful())


if __name__ == "__main__":
    main(sys.argv)
