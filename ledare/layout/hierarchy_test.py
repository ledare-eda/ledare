"""Tests of layouts of blocks of blocks: placing the blocks side by side and
joining their pins by net."""

from __future__ import annotations

import re
import unittest
from typing import Any
from unittest import mock

from google.protobuf.message import Message

from ledare import units, units_pb2
from ledare.layout import child_cells, geometry
from ledare.layout import layout as layout_library
from ledare.layout.cell import Shape
from ledare.layout.child_cells import ChildCell, ChildCells
from ledare.layout.devices import primitives
from ledare.layout.inverter_case import draw_inverter, draw_stage
from ledare.layout.layout import (
    Cell,
    Instance,
    Layout,
    LayoutError,
    LayoutGenerator,
    Rect,
    Trunk,
    layout,
)
from ledare.layout.taps.tap_distance_testing import fixture_pdk
from ledare.layout.tech import Tech, TechError
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.schematic import (
    Block,
    Netlist,
    generator,
    ground,
    inout,
    inp,
    out,
    supply,
)

_PDKS = ("gf180mcuD", "sky130A")

# The tests that place inverter_case's inverter 3 um wide draw sky130A at
# Magic's 15 um, from `fixture_pdk`: its PMOS, 6 um wide, is 6.275 um from
# its tap, which sky130A's 6 um refuses (decisions/rows.md, "A fixture of
# Ledare's whose subject isn't the tap distance draws sky130A at Magic's
# 15 um, ...").
_PORTS = [inp("a"), out("y"), supply("vdd"), ground("vss")]


@generator(parameters=units_pb2.Length, ports=_PORTS)
def inverter(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """An inverter whose NMOS is `p` wide and its PMOS twice as wide."""
    core = pdk.device_class("core")
    width, length = units.length_nm(p), core.min_length_nm
    netlist.add("MP", core.pmos(w=2 * width, l=length), d="y", g="a", s="vdd", b="vdd")
    netlist.add("MN", core.nmos(w=width, l=length), d="y", g="a", s="vss", b="vss")


@layout(schematic=inverter)
def inverter_layout(p: units_pb2.Length, layout: Layout) -> None:
    """The inverter routed from its graph kept as text (`inverter_case`):
    each signal's pin an m3 wire of m3's least width, the output's from
    the via on the PMOS's drain, whose m3 pad is wider than the wire, up
    to the top edge, and each supply's a strap from the bottom edge to the
    top."""
    draw_inverter(layout)


@layout(schematic=inverter)
def stub_layout(p: units_pb2.Length, layout: Layout) -> None:
    """The inverter, with a second pin of its input: the foot of its
    column, as tall as the column's layer's least width."""
    draw_inverter(layout)
    (column,) = [pin for pin in layout.cell.pins if pin.net == "a"]
    rect = column.rect
    least = layout.tech.width(column.layer)
    layout.pin("a", column.layer, Rect(rect.x0, rect.y0, rect.x1, rect.y0 + least))


@generator(parameters=units_pb2.Length, ports=_PORTS)
def chain(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """Two inverters in a chain, the first 1 um wide and the second `p`."""
    first = inverter(units.um(1), pdk)
    netlist.add("X1", first, a="a", y="mid", vdd="vdd", vss="vss")
    netlist.add("X2", inverter(p, pdk), a="mid", y="y", vdd="vdd", vss="vss")


def _child(
    drawing: LayoutGenerator[Any], params: Message, pdk: pdk_lib.Pdk
) -> ChildCell:
    """The cells that `drawing` draws from `params` on `pdk`, as a parent
    is given them."""
    return ChildCell(
        drawing.schematic,
        params,
        drawing(params, pdk).library(pdk.name),
        drawing.name,
    )


def _given(block: Block, pdk: pdk_lib.Pdk, *layouts: LayoutGenerator[Any]) -> Layout:
    """A layout of `block`, given the cells of the blocks that it places,
    drawn by `layouts`, `inverter_layout` without them."""
    drawing = layouts or (inverter_layout,)
    return Layout(block, pdk, child_cells.drawn(block, pdk, drawing))


def _chain(p: units_pb2.Length, pdk: pdk_lib.Pdk) -> Cell:
    """The chain's cell at `p`, its inverters drawn first by their own
    layout."""
    return child_cells.draw(chain_layout, p, pdk, [inverter_layout]).cell


def _place(layout: Layout) -> tuple[Instance, Instance]:
    first = layout.instance("X1")
    second = layout.instance("X2")
    layout.side_by_side(first, second)
    return first, second


@layout(schematic=chain)
def chain_layout(p: units_pb2.Length, layout: Layout) -> None:
    """The inverters side by side, their pins joined: the supplies' first,
    vdd's 1 um wide, low across the blocks, where only their straps reach,
    below the signals' pins, which rise from the gates and the drains to
    the top edge."""
    _place(layout)
    layout.connect("vss")
    layout.connect("vdd", width=1000)
    for net in ("a", "mid", "y"):
        layout.connect(net)


@generator(
    parameters=units_pb2.Length,
    ports=[inp("a", edge="bottom"), out("y", edge="top"), supply("vdd"), ground("vss")],
)
def stage(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """The inverter, whose parent joins its input at its bottom edge and
    its output at its top."""
    core = pdk.device_class("core")
    width, length = units.length_nm(p), core.min_length_nm
    netlist.add("MP", core.pmos(w=2 * width, l=length), d="y", g="a", s="vdd", b="vdd")
    netlist.add("MN", core.nmos(w=width, l=length), d="y", g="a", s="vss", b="vss")


@layout(schematic=stage)
def stage_layout(p: units_pb2.Length, layout: Layout) -> None:
    """The input's pin from the bottom edge up to the gates, and the
    output's from the NMOS drain down below them up to the top edge
    (`draw_stage`)."""
    draw_stage(layout)


@generator(parameters=units_pb2.Length, ports=_PORTS)
def stages(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """Two stages in a chain, the first 1 um wide and the second `p`."""
    netlist.add("X1", stage(units.um(1), pdk), a="a", y="mid", vdd="vdd", vss="vss")
    netlist.add("X2", stage(p, pdk), a="mid", y="y", vdd="vdd", vss="vss")


@generator(
    parameters=units_pb2.Length,
    ports=[out("q"), out("qb"), supply("vdd"), ground("vss")],
)
def loop(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """Two stages in a loop, the first 1 um wide and the second `p`: q is
    the first's input, whose pin reaches the bottom, and the second's
    output, whose pin reaches the top."""
    netlist.add("X1", stage(units.um(1), pdk), a="q", y="qb", vdd="vdd", vss="vss")
    netlist.add("X2", stage(p, pdk), a="qb", y="q", vdd="vdd", vss="vss")


@layout(schematic=stages)
def stages_layout(p: units_pb2.Length, layout: Layout) -> None:
    layout.side_by_side(layout.instance("X1"), layout.instance("X2"))
    for net in ("vss", "a", "mid", "y", "vdd"):
        layout.connect(net)


@generator(parameters=units_pb2.Length, ports=[*_PORTS, inout("top"), inout("bottom")])
def beside(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """Two inverters 3 um wide in a chain, and a MIM capacitor `p` wide and
    long, on nets of its own."""
    first = inverter(units.um(3), pdk)
    netlist.add("X1", first, a="a", y="mid", vdd="vdd", vss="vss")
    netlist.add("X2", first, a="mid", y="y", vdd="vdd", vss="vss")
    capacitor = pdk.capacitor_class("mim").capacitor(w=p, l=p)
    netlist.add("C", capacitor, a="top", b="bottom")


@layout(schematic=beside)
def beside_layout(p: units_pb2.Length, layout: Layout) -> None:
    """The capacitor between the inverters, its bottom level with theirs,
    lower than they are, and their pins joined over it."""
    first = layout.instance("X1")
    second = layout.instance("X2")
    c = layout.capacitor("C")
    c.place(left=first.bbox.x1 + c.clearance, bottom=first.bbox.y0)
    second.place(left=c.bbox.x1 + c.clearance, bottom=first.bbox.y0)
    for net in ("vss", "a", "mid", "y", "vdd"):
        layout.connect(net)
    for terminal in ("a", "b"):
        shape = c.terminal("C", terminal)
        layout.pin(shape.net, shape.layer, shape.rect)


@generator(parameters=units_pb2.Length, ports=[inout("top"), inout("bottom")])
def capacitor(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """A MIM capacitor `p` wide and long."""
    part = pdk.capacitor_class("mim").capacitor(w=p, l=p)
    netlist.add("C", part, a="top", b="bottom")


@layout(schematic=capacitor)
def capacitor_layout(p: units_pb2.Length, layout: Layout) -> None:
    c = layout.capacitor("C")
    for terminal in ("a", "b"):
        shape = c.terminal("C", terminal)
        layout.pin(shape.net, shape.layer, shape.rect)


@generator(parameters=units_pb2.Length, ports=[inout("top"), inout("b1"), inout("b2")])
def capacitors(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """Two capacitors `p` wide and long, with their top plates joined."""
    for name, bottom in (("X1", "b1"), ("X2", "b2")):
        netlist.add(name, capacitor(p, pdk), top="top", bottom=bottom)


@generator(parameters=units_pb2.Length, ports=[inout("p", no_connect=True)])
def strip(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """A port and nothing else, whose layout is one m3 wire."""


@layout(schematic=strip)
def strip_layout(p: units_pb2.Length, layout: Layout) -> None:
    """An m3 wire 400 nm wide, wider than G13 widens a wire of the least
    width to, 3 um long, its pin, and a marker, which no rule of these
    holds, to give the cell its box, leaving every layer that the PDK
    fills open, so that its box may overlap another's."""
    layout.leave_open(
        *(f.layer for f in layout.pdk.descriptor.verification.fill.layers),
        why="a test's strips, whose boxes overlap",
    )
    layout.add("res_mk", Rect(-1000, -1000, 1400, 4000))
    layout.add("m3", Rect(0, 0, 400, 3000), "p")
    layout.pin("p", "m3", Rect(0, 0, 400, 500))


@generator(parameters=units_pb2.Length, ports=[inout("a"), inout("b")])
def strips(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """Two strips on nets of their own."""
    netlist.add("X1", strip(units.um(1), pdk), p="a")
    netlist.add("X2", strip(units.um(1), pdk), p="b")


@layout(schematic=strips)
def strips_layout(p: units_pb2.Length, layout: Layout) -> None:
    """The strips' wires `p` apart, their boxes overlapping, the second's
    2 um higher, so that the wires run side by side for 1 um, and the
    parent's pins on wires of its own over the strips' far ends."""
    first, second = (
        layout.cell.place(
            name,
            layout.children.cell(name, layout.schematic.instance(name), layout.pdk),
        )
        for name in ("X1", "X2")
    )
    second.place(
        left=first.bbox.x0 + 400 + units.length_nm(p), bottom=first.bbox.y0 + 2000
    )
    for net, instance, y in (("a", first, 0), ("b", second, 2500)):
        # The wire stands 1 um inside the strip's marker.
        x0, y0 = instance.bbox.x0 + 1000, instance.bbox.y0 + 1000 + y
        rect = Rect(x0, y0, x0 + 400, y0 + 500)
        layout.add("m3", rect, net)
        layout.pin(net, "m3", rect)


def _pad(tech: Tech) -> tuple[int, int]:
    """The bottom and the top, about its y, of the m3 pad of the via up
    to m4 that connect lands on an m3 pin."""
    stack = primitives.via(tech, "m3", "m4", 0, 0, "a", landed=("m3", "m4"))
    rects = [s.rect for s in stack if s.layer == "m3"]
    return min(r.y0 for r in rects), max(r.y1 for r in rects)


def _crowd(layout: Layout, vdd_up_to_the_top: bool) -> None:
    """The inverter, with second pins of its input and its supply, on
    their columns, from 1 um above the foot of a's: a's 100 nm taller than
    the pad of the via that connect lands on it, so that a parent's wire
    of a stands only within 100 nm of the lowest height that the pin
    holds it at; vdd's up to the top edge, or as tall as a's."""
    draw_inverter(layout)
    (a,) = [pin.rect for pin in layout.cell.pins if pin.net == "a"]
    (vdd,) = [pin.rect for pin in layout.cell.pins if pin.net == "vdd"]
    bottom, top = _pad(layout.tech)
    y0 = a.y0 + 1000
    y1 = y0 + top - bottom + 100
    layout.pin("a", "m3", Rect(a.x0, y0, a.x1, y1))
    layout.pin(
        "vdd", "m3", Rect(vdd.x0, y0, vdd.x1, vdd.y1 if vdd_up_to_the_top else y1)
    )


@layout(schematic=inverter)
def crowded_layout(p: units_pb2.Length, layout: Layout) -> None:
    """The inverter, a's second pin short and vdd's up to the top edge
    from the same height: vdd's wire, at the lowest height that its pins
    hold it at, takes a's only room."""
    _crowd(layout, vdd_up_to_the_top=True)


@layout(schematic=inverter)
def jammed_layout(p: units_pb2.Length, layout: Layout) -> None:
    """The inverter, a's second pin and vdd's both short, side by side:
    no heights fit the two nets' wires."""
    _crowd(layout, vdd_up_to_the_top=False)


def _pitch(tech: Tech) -> int:
    """The least distance between the heights of two wires of connect's
    across the blocks, of the least width: a wire as tall as the pad of
    its vias to m4, and m4's drawn space between two nets
    (`Tech.drawn_space`)."""
    cut = tech.cut_between("m3", "m4")
    pad = primitives.via_pad(tech, "m4", cut.name, horizontal=True)
    wide = max(tech.width("m4"), pad.height)
    return -(-wide // (2 * tech.grid)) * 2 * tech.grid + tech.drawn_space("m4")


def _bare(layout: Layout, net: str, low: int, high: int) -> Trunk:
    """A wire of connect's of `net`, an m4 wire of the least width from x = 0
    to 10 um without vias, that its pins hold from `low` to `high`."""
    step = _pitch(layout.tech) - layout.tech.drawn_space("m4")

    def shapes_at(y: int) -> list[Shape]:
        return [Shape("m4", Rect(0, y - step // 2, 10000, y + step // 2), net)]

    return Trunk(layout, net, shapes_at, shapes_at(0), low, high, [])


@layout(schematic=inverter)
def stacked_layout(p: units_pb2.Length, layout: Layout) -> None:
    """`crowded_layout`, and a second pin of vss, on its strap, as short as
    a's and a wire's pitch above it: where vdd's wire moves for a's, vss's
    finds no room, so that it moves vdd's again."""
    _crowd(layout, vdd_up_to_the_top=True)
    (a,) = [p.rect for p in layout.cell.pins if p.net == "a" and p.rect.height < 1000]
    (vss,) = [pin.rect for pin in layout.cell.pins if pin.net == "vss"]
    step = _pitch(layout.tech)
    layout.pin("vss", "m3", Rect(vss.x0, a.y0 + step, vss.x1, a.y1 + step))


@generator(parameters=units_pb2.Length, ports=_PORTS)
def one(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """An inverter `p` wide, its ports this block's."""
    netlist.add("X", inverter(p, pdk), a="a", y="y", vdd="vdd", vss="vss")


def _space(tech: Tech, a: str, b: str) -> int:
    """The rules' space between shapes on layers `a` and `b`, or 0."""
    if a == b:
        return tech.cut(a).space_nm if tech.is_cut(a) else tech.layer(a).min_space_nm
    spaces = [0]
    for layer, other in ((a, b), (b, a)):
        try:
            spaces.append(tech.space(layer, other))
        except TechError:
            pass
    return max(spaces)


def _m4(cell: Cell) -> list[tuple[str, Rect]]:
    return [(s.net, s.rect) for s in cell.shapes if s.layer == "m4"]


class SideBySideTest(unittest.TestCase):
    def test_blocks_keep_the_rules_between_them(self) -> None:
        for name in _PDKS:
            with self.subTest(pdk=name):
                pdk = fixture_pdk(name)
                tech = Tech(pdk)
                first, second = _chain(units.um(3), pdk).instances
                self.assertEqual(first.bbox.y0, second.bbox.y0)
                self.assertGreaterEqual(second.bbox.x0, first.bbox.x1)
                left = [s.transformed(first.transform) for _, s in first.cell.flat()]
                right = [s.transformed(second.transform) for _, s in second.cell.flat()]
                too_close = [
                    f"{a.layer} {a.rect} and {b.layer} {b.rect}"
                    for a in left
                    for b in right
                    if a.rect.distance(b.rect) < _space(tech, a.layer, b.layer)
                ]
                self.assertEqual(too_close, [])
                # No further apart than the widest space between the cells'
                # layers needs.
                widest = max(
                    _space(tech, a, b)
                    for a in {s.layer for s in left}
                    for b in {s.layer for s in right}
                )
                self.assertLessEqual(second.bbox.x0 - first.bbox.x1, widest)

    def test_capacitors_keep_their_bottom_plates_apart(self) -> None:
        """MIMTM.1 and capm.2b: 1.2 um between bottom plates, more than
        their metal's space; or, where the fill exclusion over the plates
        must keep a larger space (GF180MCU's DE.4: 20 um between NDMY
        shapes), that."""
        for name in _PDKS:
            with self.subTest(pdk=name):
                pdk = pdk_lib.load(name)
                tech = Tech(pdk)
                (rules,) = tech.rules.capacitors
                space = rules.space_nm
                if tech.rules.fill_exclusion:
                    space = max(space, tech.space(tech.rules.fill_exclusion))
                layout = _given(capacitors(units.um(5), pdk), pdk, capacitor_layout)
                instances = [layout.instance(x) for x in ("X1", "X2")]
                layout.side_by_side(*instances)
                left, right = [
                    s.rect.moved(i.transform.x, i.transform.y)
                    for i in instances
                    for _, s in i.cell.flat()
                    if s.layer == rules.bottom
                ]
                self.assertEqual(right.x0 - left.x1, space)


class ConnectTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_lib.load("gf180mcuD")
        self.tech = Tech(self.pdk)

    def test_ports_are_wires_across_the_cell(self) -> None:
        for name in _PDKS:
            with self.subTest(pdk=name):
                # Finishing checks that the wires join the blocks by net,
                # without shorts.
                cell = _chain(units.um(3), fixture_pdk(name))
                box = cell.bbox
                spans = {
                    pin.net: (pin.layer, pin.rect.x0, pin.rect.x1) for pin in cell.pins
                }
                across = ("m4", box.x0, box.x1)
                self.assertEqual(
                    spans, {"a": across, "y": across, "vdd": across, "vss": across}
                )

    def test_wires_keep_apart(self) -> None:
        cell = _chain(units.um(3), self.pdk)
        wires = _m4(cell)
        space = self.tech.space("m4")
        too_close = [
            f"{net} {rect} and {other} {other_rect}"
            for i, (net, rect) in enumerate(wires)
            for other, other_rect in wires[i + 1 :]
            if net != other and rect.distance(other_rect) < space
        ]
        self.assertEqual(too_close, [])
        vdd = [rect for net, rect in wires if net == "vdd"]
        self.assertEqual(max(rect.height for rect in vdd), 1000)

    def test_leaves_no_notch_in_a_pins_polygon(self) -> None:
        # The via that joins the chain's middle node to the first
        # inverter's output pin has an m3 pad wider than the pin, as has the
        # via that the pin starts at. Joining the pin, it may come as close
        # as it likes to that via's pad only where the pin's metal fills
        # the gap between them: else the gap is a notch, which the space
        # rule covers. With the second inverter 2.4 um wide, they stood
        # 0.015 um apart on sky130A, as 0.195 um apart in the buffer.
        for name in _PDKS:
            with self.subTest(pdk=name):
                pdk = pdk_lib.load(name)
                cell = _chain(units.um(2.4), pdk)
                first, second = cell.instances
                # mid's m3: the parent's, the first's output's and the
                # second's input's.
                mid = [
                    s.rect for s in cell.shapes if s.layer == "m3" and s.net == "mid"
                ]
                for instance, net in ((first, "y"), (second, "a")):
                    mid += [
                        s.transformed(instance.transform).rect
                        for _, s in instance.cell.flat()
                        if s.layer == "m3" and s.net == net
                    ]
                space = Tech(pdk).space("m3")
                notches = [
                    (a, b)
                    for i, a in enumerate(mid)
                    for b in mid[i + 1 :]
                    if a.distance(b) < space and not geometry.joined(a, b, mid)
                ]
                self.assertEqual(notches, [])

    def test_a_landing_can_meet_its_existing_vias_pad(self) -> None:
        """The lowest clear landing meets a wider same-net pad, rather
        than leaving a notch beside the narrow pin below it."""
        layout = _given(chain(units.um(3), self.pdk), self.pdk)
        layout.add("m3", Rect(100, 0, 300, 1000), "mid")
        layout.add("m3", Rect(0, 1000, 600, 1600), "mid")
        landing = [Shape("m3", Rect(0, -200, 400, 200), "mid")]
        drawn = layout._drawn_shapes()
        self.assertEqual(layout._free_y("mid", landing, 600, 900, drawn), 800)
        # The added joining candidate still obeys other nets' clearance.
        layout.add("m3", Rect(0, 900, 400, 1100), "vdd")
        drawn = layout._drawn_shapes()
        self.assertIsNone(layout._free_y("mid", landing, 600, 900, drawn))

    def test_keeps_clear_of_other_nets(self) -> None:
        layout = _given(chain(units.um(3), self.pdk), self.pdk)
        first, _ = _place(layout)
        box = first.bbox
        layout.add("m4", Rect(box.x0, box.y0, box.x1, box.y0 + 2000), "vdd")
        y = layout.connect("vss").y
        wire = next(rect for net, rect in _m4(layout.cell) if net == "vss")
        self.assertGreaterEqual(wire.y0, box.y0 + 2000 + self.tech.space("m4"))
        self.assertEqual(wire.cy, y)

    def test_keeps_clear_of_devices_drawn_with_the_blocks(self) -> None:
        """Resistors and capacitors join the cell only when it is finished,
        but connect's wires keep clear of them all the same, and a port's
        wire spans them."""
        for name in _PDKS:
            with self.subTest(pdk=name):
                pdk = fixture_pdk(name)
                tech = Tech(pdk)
                cell = child_cells.draw(
                    beside_layout, units.um(5), pdk, [inverter_layout]
                ).cell
                (capacitor,) = [s.rect for s in cell.shapes if s.layer == "capm"]
                # The bottom plate on GF180MCU, which keeps 1.2 um from other
                # metal (MIMTM.1); the top plate's metal on SKY130, wide
                # metal, which keeps 0.4 um (met4.5b).
                (plate,) = [r for _, r in _m4(cell) if r.overlaps(capacitor)]
                need = {"gf180mcuD": 1200, "sky130A": 400}[name]
                box = cell.bbox
                for net, wire in _m4(cell):
                    if net not in ("top", "bottom"):
                        self.assertGreater(wire.y0, capacitor.y1, net)
                        self.assertGreaterEqual(wire.distance(plate), need, net)
                for pin in cell.pins:
                    if pin.layer == "m4" and pin.net not in ("top", "bottom"):
                        self.assertEqual((pin.rect.x0, pin.rect.x1), (box.x0, box.x1))
                too_close = [
                    f"{net} {wire} and {other} {rect}"
                    for net, wire in _m4(cell)
                    for other, rect in _m4(cell)
                    if net != other and wire.distance(rect) < tech.space("m4")
                ]
                self.assertEqual(too_close, [])

    def test_keeps_more_space_from_wide_metal(self) -> None:
        """met4.5b: 0.4 um from met4 wider than 3 um, rather than 0.3."""
        pdk = fixture_pdk("sky130A")
        layout = _given(chain(units.um(3), pdk), pdk)
        first, _ = _place(layout)
        box = first.bbox
        layout.add("m4", Rect(box.x0, box.y0, box.x0 + 4000, box.y0 + 4000), "vdd")
        layout.connect("vss")
        wire = next(rect for net, rect in _m4(layout.cell) if net == "vss")
        self.assertGreaterEqual(wire.y0, box.y0 + 4000 + 400)

    def test_keeps_clear_of_its_own_net_where_it_doesnt_join_it(self) -> None:
        """Shapes of one net that don't touch keep the rules' space too."""
        free = _given(chain(units.um(3), self.pdk), self.pdk)
        _place(free)
        free.connect("vss")
        (wire,) = [rect for net, rect in _m4(free.cell) if rect.width > 2000]
        layout = _given(chain(units.um(3), self.pdk), self.pdk)
        _place(layout)
        below = Rect(wire.x0, wire.y0 - 1100, wire.x1, wire.y0 - 100)
        layout.add("m4", below, "vss")
        layout.connect("vss")
        (moved,) = [r for n, r in _m4(layout.cell) if r.width > 2000 and r != below]
        self.assertGreaterEqual(moved.y0, below.y1 + self.tech.space("m4"))

    def test_refuses_a_wire_off_the_pins(self) -> None:
        layout = _given(chain(units.um(3), self.pdk), self.pdk)
        first, _ = _place(layout)
        with self.assertRaisesRegex(LayoutError, "would leave its pins"):
            layout.connect("mid", y=first.bbox.y1 + 1000)

    def test_joins_pins_that_reach_an_edge_where_they_overlap(self) -> None:
        """The stages' inputs' pins reach their bottom edge and their
        outputs' their top, so mid joins X1's output and X2's input where
        both reach, between X1's NMOS drain and X2's gates; a and y, which
        their pins reach from one edge each, at heights that those reach."""
        for name in _PDKS:
            with self.subTest(pdk=name):
                pdk = fixture_pdk(name)
                layout = _given(stages(units.um(3), pdk), pdk, stage_layout)
                first = layout.instance("X1")
                second = layout.instance("X2")
                layout.side_by_side(first, second)
                box = first.bbox.union(second.bbox)
                pins = {
                    (instance.name, pin.net): pin.rect
                    for instance in (first, second)
                    for pin in instance.pins()
                }
                y1, a2 = pins[("X1", "y")], pins[("X2", "a")]
                self.assertGreater(y1.y0, box.y0)
                self.assertLess(a2.y1, box.y1)
                for net, joined in (
                    ("mid", (y1, a2)),
                    ("a", (pins[("X1", "a")],)),
                    ("y", (pins[("X2", "y")],)),
                ):
                    y = layout.connect(net).y
                    for rect in joined:
                        self.assertTrue(rect.y0 < y < rect.y1, (net, rect, y))
                layout.connect("vdd")
                layout.connect("vss")
                layout.finish()

    def test_needs_the_pins_side_by_side(self) -> None:
        layout = _given(chain(units.um(3), self.pdk), self.pdk)
        first, second = _place(layout)
        second.place(bottom=first.bbox.y1 + 1000)
        with self.assertRaisesRegex(LayoutError, "don't overlap vertically"):
            layout.connect("mid")

    def test_names_a_pin_shorter_than_its_vias_pad(self) -> None:
        """A pin as tall as its layer's least width holds no via's pad to
        m4, at any height: connect names it, not the pins' overlap. On
        gf180mcuD, m3's least width is 0.28 um, and via3's pad on it
        0.38 um."""
        cells = ChildCells(
            [
                _child(stub_layout, units.um(1), self.pdk),
                _child(inverter_layout, units.um(3), self.pdk),
            ]
        )
        layout = Layout(chain(units.um(3), self.pdk), self.pdk, cells)
        first = layout.instance("X1")
        second = layout.instance("X2")
        layout.side_by_side(first, second)
        column, stub = first.pins("a")
        tall = layout.tech.width(stub.layer)
        with self.assertRaisesRegex(
            LayoutError,
            re.escape(
                f"X1's pin of a on {stub.layer}, y = {stub.rect.y0 / 1000:g} to "
                f"{stub.rect.y1 / 1000:g} um, is {tall / 1000:g} um tall, shorter "
                "than the "
            )
            + r"0\.38 um pad of the via that connect lands on it",
        ):
            layout.connect("a")
        self.assertGreater(column.rect.height, tall)

    def test_says_where_pins_that_dont_overlap_run(self) -> None:
        """The second stage raised beside the first, so that its output's
        pin, reaching the top, starts above the first's input's, reaching
        the bottom: pins that reach the same edge would overlap."""
        layout = _given(loop(units.um(3), self.pdk), self.pdk, stage_layout)
        first = layout.instance("X1")
        second = layout.instance("X2")
        layout.side_by_side(first, second)
        a, y = first.pin("a").rect, second.pin("y").rect
        second.move(0, a.y1 - y.y0 + 1000)
        y = second.pin("y").rect
        with self.assertRaisesRegex(
            LayoutError,
            re.escape(
                "the pins of q don't overlap vertically, so one wire across can't "
                f"join them (y = {a.y0 / 1000:g} to {a.y1 / 1000:g} um, y = "
                f"{y.y0 / 1000:g} to {y.y1 / 1000:g} um); place the blocks side by "
                "side, with pins that reach the same edge"
            ),
        ):
            layout.connect("q")


class RunTest(unittest.TestCase):
    """A run of connect calls, with nothing else drawn between them, takes
    its wires' heights together: in `crowded_layout`, vdd's wire, joined
    first at the lowest height that its pins hold it at, takes a's only
    room."""

    def _one(self, name: str, child: LayoutGenerator[units_pb2.Length]) -> Layout:
        """A parent of one inverter 1 um wide, drawn by `child`, placed."""
        pdk = fixture_pdk(name)
        layout = _given(one(units.um(1), pdk), pdk, child)
        layout.instance("X")
        return layout

    def _room(self, layout: Layout) -> tuple[int, int]:
        """The heights at which a's short pin holds its wire."""
        (pin,) = [
            pin for pin in layout.cell.instances[0].pins("a") if pin.rect.height < 1000
        ]
        bottom, top = _pad(layout.tech)
        return pin.rect.y0 - bottom, pin.rect.y1 - top

    def test_joins_its_nets_in_either_order(self) -> None:
        """Joined after a, vdd stands above a's wire; joined first, it
        moves there when a would find no room, and the cells are the
        same."""
        for name in _PDKS:
            fingerprints = set()
            for order in (("a", "vdd"), ("vdd", "a")):
                with self.subTest(pdk=name, order=order):
                    layout = self._one(name, crowded_layout)
                    low, _ = self._room(layout)
                    trunks = {}
                    for net in order:
                        trunks[net] = layout.connect(net)
                        if net == order[0]:
                            # Joined first, either stands where a's pin
                            # holds a's wire lowest.
                            first = trunks[net]._y
                            self.assertEqual(first, layout.tech.snap_up(low))
                    for net in ("y", "vss"):
                        layout.connect(net)
                    cell = layout.finish()
                    self.assertEqual(trunks["a"].y, layout.tech.snap_up(low))
                    self.assertGreater(trunks["vdd"].y, trunks["a"].y)
                    fingerprints.add(cell.fingerprint())
            self.assertEqual(len(fingerprints), 1, name)

    def test_a_height_read_or_anything_drawn_ends_the_run(self) -> None:
        """After either, vdd's wire stays where it stands, and a finds no
        room."""
        for name in _PDKS:
            for ended in ("read", "drawn"):
                with self.subTest(pdk=name, ended=ended):
                    layout = self._one(name, crowded_layout)
                    low, high = self._room(layout)
                    vdd = layout.connect("vdd")
                    if ended == "read":
                        self.assertEqual(vdd.y, layout.tech.snap_up(low))
                    else:
                        layout.add("m4", Rect(0, -3000, 300, -2700), "y")
                    with self.assertRaisesRegex(
                        LayoutError,
                        re.escape(
                            "no room for a wire of a across the blocks: X's pin of "
                            f"a holds it at y = {self._span(layout, 'a')} and X's "
                            f"pin of a at {low / 1000:g} to {high / 1000:g} um, "
                            f"where vdd's wire stands at y = {vdd._y / 1000:g} um, "
                            "fixed there"
                        )
                        + "$",
                    ):
                        layout.connect("a")

    def _span(self, layout: Layout, net: str) -> str:
        """The heights at which the first pin of `net` holds its wire."""
        pin = layout.cell.instances[0].pins(net)[0]
        bottom, top = _pad(layout.tech)
        return f"{(pin.rect.y0 - bottom) / 1000:g} to {(pin.rect.y1 - top) / 1000:g} um"

    def test_names_the_room_where_no_heights_fit(self) -> None:
        """a's and vdd's short pins hold their wires within 100 nm, side
        by side, so that no heights fit the two: the refusal names the
        heights that each of a's pins allows, the wire that stands there
        and the heights that its pins allow, and leaves it where it was."""
        for name in _PDKS:
            with self.subTest(pdk=name):
                layout = self._one(name, jammed_layout)
                low, high = self._room(layout)
                vdd = layout.connect("vdd")
                drawn, pins = list(layout.cell.shapes), list(layout.cell.pins)
                with self.assertRaisesRegex(
                    LayoutError,
                    re.escape(
                        "no room for a wire of a across the blocks: X's pin of a "
                        f"holds it at y = {self._span(layout, 'a')} and X's pin "
                        f"of a at {low / 1000:g} to {high / 1000:g} um, where "
                        f"vdd's wire stands at y = {vdd._y / 1000:g} um, which its "
                        f"pins hold at {low / 1000:g} to {high / 1000:g} um; "
                        "connect found no heights at which the wires of vdd and a "
                        "fit together"
                    )
                    + "$",
                ):
                    layout.connect("a")
                self.assertEqual(layout.cell.shapes, drawn)
                self.assertEqual(layout.cell.pins, pins)

    def test_names_the_shapes_where_they_leave_no_room(self) -> None:
        for name in _PDKS:
            with self.subTest(pdk=name):
                layout = self._one(name, crowded_layout)
                low, high = self._room(layout)
                box = layout.cell.instances[0].bbox
                layout.add("m4", Rect(box.x0, low - 500, box.x1, high + 500), "y")
                with self.assertRaisesRegex(
                    LayoutError,
                    re.escape(
                        "no room for a wire of a across the blocks: X's pin of a "
                        f"holds it at y = {self._span(layout, 'a')} and X's pin "
                        f"of a at {low / 1000:g} to {high / 1000:g} um, where the "
                        "cell's shapes other than connect's wires leave it none"
                    )
                    + "$",
                ):
                    layout.connect("a")

    def test_a_second_wire_of_a_net_starts_a_run_of_its_own(self) -> None:
        """Two wires of one net may join, so a second call for vdd fixes
        the first, and a, whose only room it takes, finds none."""
        for name in _PDKS:
            with self.subTest(pdk=name):
                layout = self._one(name, crowded_layout)
                low, high = self._room(layout)
                first, second = layout.connect("vdd"), layout.connect("vdd")
                with self.assertRaisesRegex(
                    LayoutError,
                    re.escape(
                        f"of a at {low / 1000:g} to {high / 1000:g} um, where "
                        f"vdd's wire stands at y = {first._y / 1000:g} um, fixed "
                        f"there, and vdd's at {second._y / 1000:g} um, which its "
                        "pins hold at "
                    ),
                ):
                    layout.connect("a")

    def test_a_run_goes_on_after_it_moves(self) -> None:
        """vdd's wire moves above a's for a, and again above vss's for vss,
        whose only room it took the first time."""
        for name in _PDKS:
            with self.subTest(pdk=name):
                layout = self._one(name, stacked_layout)
                low, _ = self._room(layout)
                vdd, a, vss = (layout.connect(net) for net in ("vdd", "a", "vss"))
                layout.connect("y")
                layout.finish()
                step = _pitch(layout.tech)
                self.assertEqual(a.y, layout.tech.snap_up(low))
                self.assertEqual((vss.y, vdd.y), (a.y + step, a.y + 2 * step))

    def test_the_search_takes_the_first_heights_in_the_calls_order(self) -> None:
        """Four wires across one span, a pitch p apart, which their pins
        hold at 0, from p to 10p, from 2p to 10p and at p, in that order:
        drawn one by one, the last finds no room. The first heights that
        fit in the calls' order are 0, 2p, 3p and p, where drawing them in
        the order of the first, the third, the fourth and the second gives
        0, 3p, 2p and p."""
        for name in _PDKS:
            with self.subTest(pdk=name):
                layout = self._one(name, crowded_layout)
                step = _pitch(layout.tech)
                trunks = [
                    _bare(layout, net, step * low, step * high)
                    for net, low, high in (
                        ("a", 0, 0),
                        ("y", 1, 10),
                        ("vdd", 2, 10),
                        ("vss", 1, 1),
                    )
                ]
                self.assertEqual(
                    layout._heights(trunks, [], 2000),
                    ([0, 2 * step, 3 * step, step], True),
                )

    def test_a_search_stops_at_its_bound(self) -> None:
        """Eight wires that their pins hold within seven pitches, which no
        heights fit, but whose orders a search would try for long: it stops
        at its bound, having computed as many lowest heights."""
        for name in _PDKS:
            with self.subTest(pdk=name):
                layout = self._one(name, crowded_layout)
                step = _pitch(layout.tech)
                trunks = [_bare(layout, f"w{k}", 0, 6 * step) for k in range(8)]
                computed: list[tuple[Any, ...]] = []
                free_y = layout._free_y

                def counted(*args: Any) -> int | None:
                    computed.append(args)
                    return free_y(*args)

                with mock.patch.object(layout, "_free_y", counted):
                    found = layout._heights(trunks, [], layout_library._SEARCH_BOUND)
                self.assertEqual(found, (None, False))
                self.assertEqual(len(computed), layout_library._SEARCH_BOUND)

    def test_a_refusal_says_where_its_search_stopped(self) -> None:
        for name in _PDKS:
            with self.subTest(pdk=name):
                layout = self._one(name, jammed_layout)
                layout.connect("vdd")
                with (
                    mock.patch.object(layout_library, "_SEARCH_BOUND", 1),
                    self.assertRaisesRegex(
                        LayoutError,
                        re.escape(
                            "; connect stopped looking for heights at which the "
                            "wires of vdd and a fit together at its bound, 1 "
                            "lowest heights"
                        )
                        + "$",
                    ),
                ):
                    layout.connect("a")


class SpaceAcrossChildrenTest(unittest.TestCase):
    def test_two_childrens_metal_nearer_than_the_relaxed_space(self) -> None:
        """G13's space check of a parent finds two children's wires of
        different nets nearer than m3's relaxed space, 310 nm on gf180mcuD,
        that neither child's own check sees: at 290 nm a finding that
        nothing explains, at 310 none."""
        pdk = pdk_lib.load("gf180mcuD")
        for gap, found in ((290, 1), (310, 0)):
            with self.subTest(gap=gap):
                cell = child_cells.draw(
                    strips_layout, units.nm(gap), pdk, [strip_layout]
                ).cell
                spaces = [line for line in cell.g13_lines if line.kind == "space"]
                self.assertEqual(len(spaces), found)
                for line in spaces:
                    self.assertEqual(
                        (line.target_width_nm, line.drawn_width_nm, line.statement),
                        (310, gap, ""),
                    )
                for instance in cell.instances:
                    self.assertEqual(
                        [l for l in instance.cell.g13_lines if l.kind == "space"], []
                    )


if __name__ == "__main__":
    unittest.main()
