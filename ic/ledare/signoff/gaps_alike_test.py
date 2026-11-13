"""Tests the gaps held equal through the sign-off (decisions/verification.md,
"A layout's gaps held equal have a line of the sign-off table, ..."): the
sign-off report reads each statement that a cell of the block records,
a placed child's with its instance path (`main.measure`), and the table's
line is OK where each statement's gaps are drawn equal and Not OK where a
cell records them apart (`table.gaps_alike_line`)."""

from __future__ import annotations

import unittest

from ic.ledare import units, units_pb2
from ic.ledare.layout import inverter_case
from ic.ledare.layout.layout import Layout, alike, layout
from ic.ledare.layout.routing.pictures import draw, expand, parse
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic.schematic import (
    Netlist,
    generator,
    ground,
    inp,
    out,
    supply,
)
from ic.ledare.signoff import main, table

WHY = "the test's subject"
PORTS = [inp("a"), out("y"), supply("vdd"), ground("vss")]


@generator(parameters=units_pb2.Length, ports=PORTS)
def held(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """An inverter whose NMOS is `p` wide and its PMOS twice as wide."""
    core = pdk.device_class("core")
    width, length = units.length_nm(p), core.min_length_nm
    netlist.add("MP", core.pmos(w=2 * width, l=length), d="y", g="a", s="vdd", b="vdd")
    netlist.add("MN", core.nmos(w=width, l=length), d="y", g="a", s="vss", b="vss")


@layout(schematic=held)
def held_layout(p: units_pb2.Length, layout: Layout) -> None:
    """The inverter of inverter_case.py, its taps' gaps to its transistor
    rows held equal."""
    native = inverter_case.place_inverter(layout)
    layout.state(alike(("vdd", "pmos"), ("nmos", "vss"), why=WHY))
    layout.leave_open("m3", "m4", why="a parent's connect joins its pins from m4")
    draw(layout, expand(parse(inverter_case.ROUTING), native, name="held"), native)


@generator(parameters=units_pb2.Length, ports=PORTS)
def held_pair(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """Two of the inverters, X1 driving X2 through mid."""
    netlist.add("X1", held(p, pdk), a="a", y="mid", vdd="vdd", vss="vss")
    netlist.add("X2", held(p, pdk), a="mid", y="y", vdd="vdd", vss="vss")


@layout(schematic=held_pair)
def held_pair_layout(p: units_pb2.Length, layout: Layout) -> None:
    """X2 2 um to the right of X1, their pins joined by net."""
    x1 = layout.instance("X1", held_layout)
    x2 = layout.instance("X2", held_layout)
    x2.place(left=x1.bbox.x1 + 2000, bottom=x1.bbox.y0)
    for net in ("vss", "a", "mid", "y", "vdd"):
        layout.connect(net)


class GapsAlikeTest(unittest.TestCase):
    def test_the_report_reads_each_cells_statement_by_its_path(self) -> None:
        pdk = pdk_lib.load("gf180mcuD")
        drawn = held_pair_layout.draw(units.um(1), pdk)
        library = drawn.cell.library(pdk.name)
        package = drawn.schematic.package
        found = main.measure(library, package, pdk)
        stated = [
            (s.path, [(g.upper, g.lower) for g in s.gaps], s.why)
            for s in found.stated_gaps_alike
        ]
        gaps = [("vdd", "pmos"), ("nmos", "vss")]
        self.assertEqual(stated, [("X1", gaps, WHY), ("X2", gaps, WHY)])
        (width,) = {g.width for s in found.stated_gaps_alike for g in s.gaps}
        line = table.gaps_alike_line(found)
        self.assertEqual(line.status, table.OK)
        self.assertEqual(
            line.result,
            f"X1's vdd to pmos and nmos to vss, {width / 1000:g} um: {WHY}. "
            f"X2's vdd to pmos and nmos to vss, {width / 1000:g} um: {WHY}",
        )
        # The child's cell with its gaps recorded apart, as a layout that
        # no lowering held them equal in could draw them: Not OK.
        (child,) = (
            c
            for c in library.cells
            if c.WhichOneof("body") == "geometry" and c.geometry.gaps_alike
        )
        child.geometry.gaps_alike[0].gaps[1].width = width + 5
        apart = main.measure(library, package, pdk)
        line = table.gaps_alike_line(apart)
        self.assertEqual(line.status, table.NOT_OK)
        self.assertTrue(
            line.result.startswith(
                f"X1's vdd to pmos {width / 1000:g} um and nmos to vss "
                f"{(width + 5) / 1000:g} um stand apart: {WHY}"
            ),
            line.result,
        )


if __name__ == "__main__":
    unittest.main()
