"""Tests the gaps held equal through the sign-off (decisions/verification.md,
"A layout's gaps held equal have a line of the sign-off table, ..."): the
sign-off report reads each statement that a cell of the block records,
a placed child's with its instance path (`main.measure`), and the table's
line is OK where each statement's gaps are drawn equal and Not OK where a
cell records them apart (`table.gaps_alike_line`)."""

from __future__ import annotations

import unittest

from ledare import units, units_pb2
from ledare.layout import child_cells, inverter_case, subcells
from ledare.layout.cell import Cell, RelaxationStatement
from ledare.layout.geometry import Rect, Transform
from ledare.layout.layout import Layout, alike, layout
from ledare.layout.routing import graph_texts
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.schematic import (
    Netlist,
    generator,
    ground,
    inp,
    out,
    supply,
)
from ledare.signoff import main, table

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
    inverter_case.place_inverter(layout)
    layout.state(alike(("vdd", "pmos"), ("nmos", "vss"), why=WHY))
    layout.leave_open("m4", why="its parent joins its ground's pins on m4, over it")
    graph_texts.drawn(layout, inverter_case.ROUTING)


@generator(
    parameters=units_pb2.Length,
    ports=[
        *(
            port
            for k in (1, 2)
            for port in (inp(f"a{k}"), out(f"y{k}"), supply(f"vdd{k}"))
        ),
        ground("vss"),
    ],
)
def held_pair(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """Two of the inverters, each on nets of its own but the substrate's,
    vss, which their taps tie to: one cell placed twice."""
    for k in (1, 2):
        netlist.add(
            f"X{k}", held(p, pdk), a=f"a{k}", y=f"y{k}", vdd=f"vdd{k}", vss="vss"
        )


@layout(schematic=held_pair)
def held_pair_layout(p: units_pb2.Length, layout: Layout) -> None:
    """X2 2 um to the right of X1, each placed by `Cell.place` as its own
    layout drew it, their pins the parent's, and vss, the one net of both,
    joined by the parent's own m4 wire over them, with a via down to each
    of its pins."""
    x1, x2 = (
        layout.cell.place(
            name,
            layout.children.cell(name, layout.schematic.instance(name), layout.pdk),
        )
        for name in ("X1", "X2")
    )
    x2.place(left=x1.bbox.x1 + 2000, bottom=x1.bbox.y0)
    for k, placed in ((1, x1), (2, x2)):
        for pin in placed.pins():
            net = pin.net if pin.net == "vss" else f"{pin.net}{k}"
            layout.add(pin.layer, pin.rect, net)
            layout.pin(net, pin.layer, pin.rect)
    tech = layout.tech
    y = tech.snap_down(x1.bbox.cy)
    xs = [tech.snap_down(pin.rect.cx) for c in (x1, x2) for pin in c.pins("vss")]
    for x in xs:
        layout.via("vss", x, y, "m3", "m4")
    layout.wire("vss", "m4", (min(xs), y), (max(xs), y))


class GapsAlikeTest(unittest.TestCase):
    def test_the_report_reads_each_cells_statement_by_its_path(self) -> None:
        pdk = pdk_lib.load("gf180mcuD")
        drawn = child_cells.draw(held_pair_layout, units.um(1), pdk, [held_layout])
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


class SubcellTest(unittest.TestCase):
    def test_a_flattened_subcells_statements_are_read_by_its_path(self) -> None:
        """The inverter's cell, as a subcell `first` that a cell of its
        block flattened, turned 180: its gaps held equal are read by its
        path; a least-width line that it drew is explained by its own
        statement of least widths, a line of the cell's own by the cell's,
        one wholly within the subcell's box among them; and a line that
        both drew, which the cell's statements don't explain, is no stated
        line, by the subcell's reason or another."""
        pdk = pdk_lib.load("gf180mcuD")
        tech = Tech(pdk)
        drawn = held_layout.draw(units.um(1), pdk)
        cell = drawn.cell
        cell.least_widths = [RelaxationStatement((), ("m1",), "the subcell's")]
        cell.subcell = True
        top = Cell(cell.name)
        width = tech.width("m1")
        line = Rect(-20000, 0, -20000 + width, 4000)
        top.add("m1", line, "own")
        turn = Transform(0, 0, 180, False)
        box = turn.rect(cell.bbox)
        x = tech.snap_down(box.cx)
        strap = Rect(x, box.y0 + 200, x + width, box.y1 - 200)
        top.add("m1", strap, "own")
        top.least_widths = [RelaxationStatement(("own",), ("m1",), "the cell's")]
        top.place("first", cell).transform = turn
        subcells.flatten(top, drawn.schematic.module)
        theirs = [
            s
            for s in top.shapes
            if s.scope == "first"
            and s.layer == "m1"
            and min(s.rect.width, s.rect.height) == width
        ]
        self.assertTrue(theirs)
        both = theirs[0]
        top.add("m1", both.rect, both.net)
        top.freeze()
        found = main.measure(top.library(pdk.name), drawn.schematic.package, pdk)
        gaps = [("vdd", "pmos"), ("nmos", "vss")]
        self.assertEqual(
            [
                (s.path, [(g.upper, g.lower) for g in s.gaps], s.why)
                for s in found.stated_gaps_alike
            ],
            [("first", gaps, WHY)],
        )
        widths = [(Rect.of(s.line), s.why) for s in found.stated_least_widths]
        self.assertEqual(
            {r for r, why in widths if why == "the subcell's"},
            {s.rect for s in theirs[1:]} - {both.rect},
        )
        self.assertTrue(box.contains(strap))
        for own in (line, strap):
            self.assertEqual([why for r, why in widths if r == own], ["the cell's"])
        self.assertNotIn(both.rect, [r for r, _ in widths])


if __name__ == "__main__":
    unittest.main()
