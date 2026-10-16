"""Tests of layouts of blocks of blocks: placing the blocks side by side and
joining their pins by net."""

from __future__ import annotations

import unittest

from ic.ledare import units, units_pb2
from ic.ledare.layout.layout import (
    Cell,
    Instance,
    Layout,
    LayoutError,
    Rect,
    layout,
    tap,
)
from ic.ledare.layout.tech import Tech, TechError
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic.schematic import (
    Netlist,
    generator,
    ground,
    inout,
    inp,
    out,
    supply,
)

_PDKS = ("gf180mcuD", "sky130A")
_PORTS = [inp("a"), out("y"), supply("vdd"), ground("vss")]


@generator(params=units_pb2.Length, ports=_PORTS)
def inverter(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """An inverter whose NMOS is `p` wide and its PMOS twice as wide."""
    core = pdk.device_class("core")
    width, length = units.length_nm(p), core.min_length_nm
    netlist.add("MP", core.pmos(w=2 * width, l=length), d="y", g="a", s="vdd", b="vdd")
    netlist.add("MN", core.nmos(w=width, l=length), d="y", g="a", s="vss", b="vss")


@layout(schematic=inverter)
def inverter_layout(p: units_pb2.Length, layout: Layout) -> None:
    layout.rows(tap("vdd"), "MP", "MN", tap("vss"))


@generator(params=units_pb2.Length, ports=_PORTS)
def chain(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """Two inverters in a chain, the first 1 um wide and the second `p`."""
    first = inverter(units.um(1), pdk)
    netlist.add("X1", first, a="a", y="mid", vdd="vdd", vss="vss")
    netlist.add("X2", inverter(p, pdk), a="mid", y="y", vdd="vdd", vss="vss")


def _place(layout: Layout) -> tuple[Instance, Instance]:
    first = layout.instance("X1", inverter_layout)
    second = layout.instance("X2", inverter_layout)
    layout.side_by_side(first, second)
    return first, second


@layout(schematic=chain)
def chain_layout(p: units_pb2.Length, layout: Layout) -> None:
    _place(layout)
    for net in ("vss", "a", "mid", "y"):
        layout.connect(net)
    layout.connect("vdd", width=1000)


@generator(params=units_pb2.Length, ports=[*_PORTS, inout("top"), inout("bottom")])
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
    first = layout.instance("X1", inverter_layout)
    second = layout.instance("X2", inverter_layout)
    c = layout.capacitor("C")
    c.place(left=first.bbox.x1 + c.clearance, bottom=first.bbox.y0)
    second.place(left=c.bbox.x1 + c.clearance, bottom=first.bbox.y0)
    for net in ("vss", "a", "mid", "y", "vdd"):
        layout.connect(net)
    for terminal in ("a", "b"):
        shape = c.terminal("C", terminal)
        layout.pin(shape.net, shape.layer, shape.rect)


@generator(params=units_pb2.Length, ports=[inout("top"), inout("bottom")])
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


@generator(params=units_pb2.Length, ports=[inout("top"), inout("b1"), inout("b2")])
def capacitors(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """Two capacitors `p` wide and long, with their top plates joined."""
    for name, bottom in (("X1", "b1"), ("X2", "b2")):
        netlist.add(name, capacitor(p, pdk), top="top", bottom=bottom)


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
                pdk = pdk_lib.load(name)
                tech = Tech(pdk)
                first, second = chain_layout(units.um(3), pdk).instances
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
                layout = Layout(capacitors(units.um(5), pdk), pdk)
                instances = [layout.instance(x, capacitor_layout) for x in ("X1", "X2")]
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
                cell = chain_layout(units.um(3), pdk_lib.load(name))
                box = cell.bbox
                spans = {
                    pin.net: (pin.layer, pin.rect.x0, pin.rect.x1) for pin in cell.pins
                }
                across = ("m4", box.x0, box.x1)
                self.assertEqual(
                    spans, {"a": across, "y": across, "vdd": across, "vss": across}
                )

    def test_wires_keep_apart(self) -> None:
        cell = chain_layout(units.um(3), self.pdk)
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

    def test_keeps_clear_of_other_nets(self) -> None:
        layout = Layout(chain(units.um(3), self.pdk), self.pdk)
        first, _ = _place(layout)
        box = first.bbox
        layout.add("m4", Rect(box.x0, box.y0, box.x1, box.y0 + 2000), "vdd")
        y = layout.connect("vss")
        wire = next(rect for net, rect in _m4(layout.cell) if net == "vss")
        self.assertGreaterEqual(wire.y0, box.y0 + 2000 + self.tech.space("m4"))
        self.assertEqual(wire.cy, y)

    def test_keeps_clear_of_devices_drawn_with_the_blocks(self) -> None:
        """Resistors and capacitors join the cell only when it is finished,
        but connect's wires keep clear of them all the same, and a port's
        wire spans them."""
        for name in _PDKS:
            with self.subTest(pdk=name):
                pdk = pdk_lib.load(name)
                tech = Tech(pdk)
                cell = beside_layout(units.um(5), pdk)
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
        pdk = pdk_lib.load("sky130A")
        layout = Layout(chain(units.um(3), pdk), pdk)
        first, _ = _place(layout)
        box = first.bbox
        layout.add("m4", Rect(box.x0, box.y0, box.x0 + 4000, box.y0 + 4000), "vdd")
        layout.connect("vss")
        wire = next(rect for net, rect in _m4(layout.cell) if net == "vss")
        self.assertGreaterEqual(wire.y0, box.y0 + 4000 + 400)

    def test_keeps_clear_of_its_own_net_where_it_doesnt_join_it(self) -> None:
        """Shapes of one net that don't touch keep the rules' space too."""
        free = Layout(chain(units.um(3), self.pdk), self.pdk)
        _place(free)
        free.connect("vss")
        (wire,) = [rect for net, rect in _m4(free.cell) if rect.width > 2000]
        layout = Layout(chain(units.um(3), self.pdk), self.pdk)
        _place(layout)
        below = Rect(wire.x0, wire.y0 - 1100, wire.x1, wire.y0 - 100)
        layout.add("m4", below, "vss")
        layout.connect("vss")
        (moved,) = [r for n, r in _m4(layout.cell) if r.width > 2000 and r != below]
        self.assertGreaterEqual(moved.y0, below.y1 + self.tech.space("m4"))

    def test_refuses_a_wire_off_the_pins(self) -> None:
        layout = Layout(chain(units.um(3), self.pdk), self.pdk)
        first, _ = _place(layout)
        with self.assertRaisesRegex(LayoutError, "would leave its pins"):
            layout.connect("mid", y=first.bbox.y1 + 1000)

    def test_needs_the_pins_side_by_side(self) -> None:
        layout = Layout(chain(units.um(3), self.pdk), self.pdk)
        first, second = _place(layout)
        second.place(bottom=first.bbox.y1 + 1000)
        with self.assertRaisesRegex(LayoutError, "don't overlap vertically"):
            layout.connect("mid")


if __name__ == "__main__":
    unittest.main()
