"""The divider's own rules for its layout, its pictures on each PDK, at
the sizes that its targets declare: the parameter files' chain of three
units (UNITS2_1_*), and `voltage_divider_units2_2`'s even chain
(UNITS2_2_*), which turns the first unit over: its m3 pins, which a
parent's connect joins from m4 where the block leaves m3 and m4 open to
it; and the chains that it refuses. The tests of
Ledare on the pictures are
//framework_tests:voltage_divider_picture_test."""

import itertools
import unittest

from blocks.voltage_divider import (
    voltage_divider_parameters,
    voltage_divider_units2_2_parameters,
)
from blocks.voltage_divider.voltage_divider import voltage_divider
from blocks.voltage_divider.voltage_divider_layout import (
    draw_divider,
    routing,
    techniques,
    voltage_divider_layout,
)
from blocks.voltage_divider.voltage_divider_pb2 import VoltageDividerParameters
from ledare.layout import child_cells
from ledare.layout.geometry import Rect
from ledare.layout.layout import Layout, LayoutError, NativeRow, layout
from ledare.layout.routing.pictures import width
from ledare.pdk import pdk as pdks
from ledare.schematic.schematic import Netlist, generator, ground, inp, out

_PDKS = voltage_divider_parameters.PROCESSES

# The targets whose parameters the test reads, from their parameters
# libraries.
_TARGETS = {
    "voltage_divider": voltage_divider_parameters.parameters,
    "voltage_divider_units2_2": voltage_divider_units2_2_parameters.parameters,
}


def params(target: str, pdk: str) -> VoltageDividerParameters:
    return _TARGETS[target](pdk)


@generator(
    parameters=VoltageDividerParameters,
    ports=[inp("vin"), out("out"), ground("vss")],
)
def parent(p: VoltageDividerParameters, pdk: pdks.Pdk, netlist: Netlist) -> None:
    """A block that places one divider, its ports the divider's."""
    child = voltage_divider(p, pdk)
    netlist.add("X", child, **{port: port for port in child.pins})


@layout(schematic=voltage_divider)
def under_parent(p: VoltageDividerParameters, layout: Layout) -> None:
    """The divider's pictures, leaving m3 and m4 open, as a block that a
    parent's connect routes over does: its wires on m4, their vias' pads
    on m3 (Layout.leave_open)."""
    draw_divider(p, layout)
    layout.leave_open("m3", "m4", why="the test's parent joins its pins from m4")


def at(row: NativeRow, unit: str, end: str) -> Rect:
    """The m1 of terminal ``end`` of ``unit`` in ``row``."""
    contact = row.terminal(unit, end)
    assert contact is not None
    return contact.shape.rect


class DividerLayoutTest(unittest.TestCase):
    def test_every_unit_drawn_with_m3_pins(self) -> None:
        for pdk_name in _PDKS:
            pdk = pdks.load(pdk_name)
            for target in _TARGETS:
                with self.subTest(pdk=pdk_name, target=target):
                    p = params(target, pdk_name)
                    drawn = voltage_divider_layout.draw(p, pdk)
                    units = p.top_units + p.bottom_units
                    self.assertEqual(drawn.drawn, {f"R{i}": 1 for i in range(units)})
                    self.assertEqual(
                        {(pin.net, pin.layer) for pin in drawn.cell.pins},
                        {("vin", "m3"), ("out", "m3"), ("vss", "m3")},
                    )

    def test_pins_are_where_the_pictures_export_them(self) -> None:
        """vin's and vss's straps beside the row, from the bottom edge to
        the top, vin's left of the first unit and vss's right of the last;
        out's column from the joint where the legs meet, over the two
        terminals that it joins, to the nearer edge.
        The last unit is upright, and the first is turned over, its input
        at the bottom, if the chain is even."""
        for pdk_name in _PDKS:
            pdk = pdks.load(pdk_name)
            for target in _TARGETS:
                with self.subTest(pdk=pdk_name, target=target):
                    p = params(target, pdk_name)
                    layout = Layout(voltage_divider_layout.schematic(p, pdk), pdk)
                    draw_divider(p, layout)
                    cell = layout.finish()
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

    def test_a_parent_joins_every_pin(self) -> None:
        # A parent's connect lands a via stack on each pin, whose pad fits
        # the m3 pins: the straps anywhere along the cell, out's column
        # within its reach of the edge. Every order of the calls joins
        # them: on sky130A, at voltage_divider_units2_2, vin's wire, joined
        # before out's, stands where out's short column holds out's wire,
        # until out's call moves it.
        for pdk_name in _PDKS:
            pdk = pdks.load(pdk_name)
            for target in _TARGETS:
                for order in itertools.permutations(("vin", "out", "vss")):
                    with self.subTest(pdk=pdk_name, target=target, order=order):
                        p = params(target, pdk_name)
                        block = parent(p, pdk)
                        enclosing = Layout(
                            block, pdk, child_cells.drawn(block, pdk, [under_parent])
                        )
                        enclosing.instance("X")
                        for net in order:
                            enclosing.connect(net)
                        enclosing.finish()

    def test_other_chains_are_refused_by_name(self) -> None:
        # A picture names each unit, so it draws one chain; the error names
        # the parameter that chooses the authored construction instead.
        for pdk_name in _PDKS:
            pdk = pdks.load(pdk_name)
            for top, bottom in ((1, 1), (1, 2), (3, 1), (4, 3), (0, 2), (2, 0)):
                with self.subTest(pdk=pdk_name, chain=(top, bottom)):
                    p = params("voltage_divider", pdk_name)
                    p.top_units, p.bottom_units = top, bottom
                    layout = Layout(voltage_divider_layout.schematic(p, pdk), pdk)
                    with self.assertRaisesRegex(
                        LayoutError,
                        rf"draw the chains of its targets, 2 \+ 1 units .* and "
                        rf"2 \+ 2 .*, but the parameters' is {top} \+ {bottom}.* or "
                        r"choose the authored construction \(routing: AUTHORED\), "
                        r"which draws any chain$",
                    ):
                        draw_divider(p, layout)

    def test_a_width_sizes_the_nets_that_each_pdks_pictures_draw_above_m1(
        self,
    ) -> None:
        # gf180mcuD's pictures draw every net of the chain on m2 and m3;
        # sky130A's draw its joints on m1, which a width doesn't size, so
        # there it sizes the straps, out's column and the rail's feed, and
        # the straps' pins are as wide. On gf180mcuD the width is 570 nm, the
        # widest whose pads in the joints' row keep G13's relaxed space on
        # m2 between the units' pins (600 nm at the least space).
        widths = {"gf180mcuD": 570, "sky130A": 600}
        for target in _TARGETS:
            for pdk_name in _PDKS:
                with self.subTest(pdk=pdk_name, target=target):
                    p = params(target, pdk_name)
                    w = widths[pdk_name]
                    p.wire_width.nm = w
                    nets = ["out", "vin", "vss"]
                    if pdk_name == "gf180mcuD":
                        nets += [f"top{k}" for k in range(1, p.top_units)]
                        nets += [f"bottom{k}" for k in range(1, p.bottom_units)]
                    chain = voltage_divider(p, pdks.load(pdk_name)).module.netlist.nets
                    self.assertEqual(
                        techniques(p, pdk_name, chain), (width(tuple(sorted(nets)), w),)
                    )
                    drawn = voltage_divider_layout.draw(p, pdks.load(pdk_name))
                    pins = {pin.net: pin.rect for pin in drawn.cell.pins}
                    self.assertEqual((pins["vin"].width, pins["vss"].width), (w, w))
        p = params("voltage_divider", "sky130A")
        self.assertEqual(techniques(p, "sky130A", ["out", "top1", "vin", "vss"]), ())

    def test_a_width_that_isnt_positive_is_refused(self) -> None:
        p = params("voltage_divider", "gf180mcuD")
        p.wire_width.nm = 0
        with self.assertRaisesRegex(
            LayoutError, "^wire_width is 0 nm; unset, it is the least$"
        ):
            techniques(p, "gf180mcuD", ["out", "top1", "vin", "vss"])

    def test_another_pdk_is_refused_by_name(self) -> None:
        p = params("voltage_divider", "gf180mcuD")
        with self.assertRaisesRegex(
            LayoutError,
            "^the divider's pictures are drawn for gf180mcuD and sky130A, not "
            "ihp-sg13g2$",
        ):
            routing(p, "ihp-sg13g2")


if __name__ == "__main__":
    unittest.main()
