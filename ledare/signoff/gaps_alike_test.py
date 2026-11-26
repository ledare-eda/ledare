"""Tests the gaps held equal through the sign-off (decisions/verification.md,
"A layout's gaps held equal have a line of the sign-off table, ..."): the
sign-off report reads each statement that a cell of the block records,
a placed child's with its instance path (`measuring.measure`), and the table's
line is OK where each statement's gaps are drawn equal and Not OK where a
cell records them apart (`table.gaps_alike_line`)."""

from __future__ import annotations

import unittest
from dataclasses import dataclass

from drc import report_pb2 as package_report_pb2
from ledare import units, units_pb2
from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2, subcells
from ledare.layout.cell import (
    Cell,
    RelaxationStatement,
    Shape,
    SubcellScope,
)
from ledare.layout.devices import primitives
from ledare.layout.geometry import Rect, Transform
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.schematic import (
    Block,
    Netlist,
    generator,
    ground,
    inp,
    out,
    supply,
)
from ledare.signoff import diagrams, measuring, report_pb2, table
from ledare.signoff.guidelines import guidelines

# Why the gaps are alike, as Stick's expansion states it of a diagram's
# symmetry statements (ledare/layout/stick/expansion/symmetry.rs).
WHY = "the diagram's symmetry statements keep the gaps each other's images"
PORTS = [inp("a"), out("y"), supply("vdd"), ground("vss")]


# What the sign-off program records of a layout's cells, the fields of its
# report that records.py recorded until step 15j deleted it.
_RECORDS = (
    "stated_least_rows",
    "stated_gaps_alike",
    "g13_lines",
    "stated_least_widths",
    "unstated_least_widths",
    "stated_no_end_pads",
    "end_pad_landings",
    "end_pads",
)


def _record(
    found: report_pb2.SignoffReport, pdk: pdk_lib.Pdk, library: cell_pb2.Library
) -> None:
    """Records in `found` what the sign-off program records of the cells of
    `library` on `pdk`'s rules: its report's records alone, the program run
    on the cells (`measuring.measure`) with a circuit of their modules
    alone, each placing the others as the cells do."""
    package = circuit_pb2.Package(top=library.top)
    for cell in library.cells:
        netlist = package.modules.add(name=cell.name).netlist
        netlist.SetInParent()
        for placement in cell.geometry.placements:
            netlist.instances.add(name=placement.name, module=placement.cell)
    measured = measuring.measure(library, package, pdk)
    for field in _RECORDS:
        getattr(found, field).extend(getattr(measured, field))


@generator(parameters=units_pb2.Length, ports=PORTS)
def held(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """An inverter whose NMOS and PMOS are each `p` wide, so that their rows
    can stand as mirror images up and down."""
    core = pdk.device_class("core")
    width, length = units.length_nm(p), core.min_length_nm
    netlist.add("MP", core.pmos(w=width, l=length), d="y", g="a", s="vdd", b="vdd")
    netlist.add("MN", core.nmos(w=width, l=length), d="y", g="a", s="vss", b="vss")


# The gaps that the inverter holds alike, by its rows' names.
GAPS = (("vdd", "pmos"), ("nmos", "vss"))


@dataclass(frozen=True)
class Drawn:
    """A cell, and its schematic."""

    cell: Cell
    schematic: Block


def held_cell(p: units_pb2.Length, pdk: pdk_lib.Pdk) -> Drawn:
    """The inverter drawn from its diagram (testdata/held.stk), MP's row
    and its tap above MN's and theirs, mirror images up and down
    (`mirror_y`), so that Stick's expansion states their taps' gaps alike
    and the drawing records it in the cell, as a block's drawing does."""
    drawn = diagrams.layout(held, "held.stk").draw(p, pdk)
    return Drawn(drawn.cell, drawn.schematic)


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


def held_pair_cell(p: units_pb2.Length, pdk: pdk_lib.Pdk) -> Drawn:
    """X2 2 um to the right of X1, each the inverter's cell placed
    (`held_cell`), their pins the parent's, and vss, the one net of both,
    joined by the parent's own m4 wire over them, with a via down to each
    of its pins: written into the parent's message, as no diagram of the
    tests' own places cells, and checked as `finish` checks a cell's
    connectivity (`diagrams.connected`)."""
    block = held_pair(p, pdk)
    child = held_cell(p, pdk).cell
    tech = Tech(pdk)
    first = child.bbox
    placed = {1: 0, 2: first.x1 + 2000 - first.x0}
    shapes: list[Shape] = []
    pins: list[Shape] = []
    for k, dx in placed.items():
        for pin in child.pins:
            net = pin.net if pin.net == "vss" else f"{pin.net}{k}"
            rect = pin.rect.moved(dx, 0)
            shapes.append(Shape(pin.layer, rect, net, cell_pb2.Shape.BLOCK))
            pins.append(Shape(pin.layer, rect, net))
    y = tech.snap_down(first.cy)
    xs = [
        tech.snap_down(pin.rect.cx) + dx
        for dx in placed.values()
        for pin in child.pins
        if pin.net == "vss"
    ]
    for x in xs:
        shapes += [
            Shape(s.layer, s.rect, s.net, cell_pb2.Shape.GENERATED)
            for s in primitives.via(tech, "m3", "m4", x, y, "vss")
        ]
    # m4's least width, rounded up to an even number of grid steps, through
    # the outermost vias and half of it past them.
    half = -(-tech.width("m4") // (2 * tech.grid)) * tech.grid
    wire = Rect(min(xs) - half, y - half, max(xs) + half, y + half)
    shapes.append(Shape("m4", wire, "vss", cell_pb2.Shape.GENERATED))
    empty = Cell(block.name)
    empty.freeze()
    cell = diagrams.with_shapes(
        empty,
        pdk.name,
        shapes,
        pins,
        [diagrams.Placed(f"X{k}", child, dx, 0) for k, dx in placed.items()],
    )
    return Drawn(diagrams.connected(cell, block, pdk), block)


class GapsAlikeTest(unittest.TestCase):
    def test_the_report_reads_each_cells_statement_by_its_path(self) -> None:
        pdk = pdk_lib.load("gf180mcuD")
        drawn = held_pair_cell(units.um(1), pdk)
        library = drawn.cell.library(pdk.name)
        package = drawn.schematic.package
        found = measuring.measure(library, package, pdk)
        stated = [
            (s.path, [(g.upper, g.lower) for g in s.gaps], s.why)
            for s in found.stated_gaps_alike
        ]
        gaps = list(GAPS)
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
        apart = measuring.measure(library, package, pdk)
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
        drawn = held_cell(units.um(1), pdk)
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
        found = measuring.measure(top.library(pdk.name), drawn.schematic.package, pdk)
        gaps = list(GAPS)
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


def _dfm2(r: Rect) -> guidelines.Finding:
    """A DFM.2 marker on m1 in the cell `top` over `r`."""
    violation = package_report_pb2.Violation()
    violation.places.add(
        cell="top",
        bounds_nm=package_report_pb2.Rect(x0=r.x0, y0=r.y0, x1=r.x1, y1=r.y1),
    )
    return guidelines.Finding("DFM.2_Metal1", (), violation, cell_pb2.Shape.BLOCK)


class EachDrawingTest(unittest.TestCase):
    def test_a_marker_is_waived_where_each_drawing_states_its_lines(self) -> None:
        """A subcell `first` that states its m1 least widths draws a line of
        n; the cell continues it with a line of n of its own, and draws a
        line of m beside it, neither of which it states. The sign-off
        gives each line with its drawing (the program's records): the
        subcell's stated, the cell's unstated. A DFM.2 marker on the
        subcell's line alone is waived by its statement; one that meets
        the cell's continuation, or its line beside, isn't, as the cell
        states neither; where the cell states its lines too, both are."""
        tech = Tech(pdk_lib.load("gf180mcuD"))
        w = tech.width("m1")
        theirs = Rect(0, 0, w, 3000)
        continued = Rect(0, 3000, w, 6000)
        beside = Rect(w + 230, 0, 2 * w + 230, 3000)
        for cells_own, waived in (
            ((), (True, False, False)),
            ((RelaxationStatement((), ("m1",), "the cell's"),), (True, True, True)),
        ):
            with self.subTest(cells_own=bool(cells_own)):
                top = Cell("top")
                top.add("m1", theirs, "n", scope="first")
                top.add("m1", continued, "n")
                top.add("m1", beside, "m")
                top.least_widths = list(cells_own)
                top.subcells = [
                    SubcellScope(
                        "first",
                        Transform(),
                        theirs,
                        least_widths=(
                            RelaxationStatement((), ("m1",), "the subcell's"),
                        ),
                    )
                ]
                top.freeze()
                found = report_pb2.SignoffReport(cell="top", pdk="gf180mcuD")
                _record(found, tech.pdk, top.library("gf180mcuD"))
                self.assertEqual(
                    [
                        (Rect.of(x.line), x.why)
                        for x in found.stated_least_widths
                        if x.scope == "first"
                    ],
                    [(theirs, "the subcell's")],
                )
                if not cells_own:
                    self.assertEqual(
                        sorted(
                            (Rect.of(x.line).x0, Rect.of(x.line).y0, x.scope)
                            for x in found.unstated_least_widths
                        ),
                        [(0, 3000, ""), (beside.x0, 0, "")],
                    )
                markers = (
                    Rect(0, 1000, w, 2000),
                    Rect(0, 2500, w, 3500),
                    Rect(0, 1000, beside.x1, 2000),
                )
                self.assertEqual(
                    tuple(
                        bool(guidelines.stated_width_why(_dfm2(m), found))
                        for m in markers
                    ),
                    waived,
                )

    def test_a_placed_blocks_line_is_its_parents_to_read(self) -> None:
        """A cell states its m1 least widths and draws a line of n, which
        a placed block X1 continues by a line of its own that it doesn't
        state: under the cell, X1's line stands in the cell's frame by X1's
        path, unstated, so a DFM.2 marker along the wire that the two make,
        which the deck reads as one, isn't waived; one on the cell's line
        alone is."""
        tech = Tech(pdk_lib.load("gf180mcuD"))
        w = tech.width("m1")
        block = Cell("block")
        block.add("m1", Rect(0, 0, w, 3000), "n")
        block.freeze()
        top = Cell("top")
        top.add("m1", Rect(0, 0, w, 3000), "n")
        top.least_widths = [RelaxationStatement((), ("m1",), "the cell's")]
        top.place("X1", block).transform = Transform(0, 3000)
        top.freeze()
        found = report_pb2.SignoffReport(cell="top", pdk="gf180mcuD")
        _record(found, tech.pdk, top.library("gf180mcuD"))
        self.assertEqual(
            [(x.cell, Rect.of(x.line), x.scope) for x in found.unstated_least_widths],
            [("block", Rect(0, 0, w, 3000), ""), ("top", Rect(0, 3000, w, 6000), "X1")],
        )
        self.assertEqual(
            bool(guidelines.stated_width_why(_dfm2(Rect(0, 2500, w, 3500)), found)),
            False,
        )
        self.assertEqual(
            bool(guidelines.stated_width_why(_dfm2(Rect(0, 1000, w, 2000)), found)),
            True,
        )


if __name__ == "__main__":
    unittest.main()
