"""Tests of layouts of blocks of blocks: what a parent's checks find
between the cells that it places, which neither child's own check sees.
Its fixtures place their children by the cells' own `Cell.place`."""

from __future__ import annotations

import unittest

from ledare import units, units_pb2
from ledare.layout import child_cells
from ledare.layout.layout import Layout, Rect, layout
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.schematic import Netlist, generator, inout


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
