# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests the gaps held equal through the sign-off (decisions/signoff.md,
"A layout's gaps held equal have a line of the sign-off table, ..."): the
sign-off report reads each statement that a cell of the block records,
a placed child's with its instance path (`measuring.measure`), with each
gap's width as its cell records it, equal where the cell draws them so and
apart where it records them apart, which the table's line rates OK and Not
OK (its words are held by the crate signoff_table's
`gaps_held_equal_are_listed_with_their_widths_and_reason`,
ledare/signoff/table/relaxed_tests.rs); and each drawing's least-width lines,
stated or not, which the DFM.2 markers that they waive are read by, on these
records (the crate guidelines's `a_dfm2_marker_s_waiver_by_each_drawing_s_records`,
ledare/signoff/guidelines/guidelines_tests.rs)."""

from __future__ import annotations

import unittest
from collections.abc import Iterable
from dataclasses import dataclass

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
from ledare.pdk import testing as pdk_testing
from ledare.schematic.procedural.testing import schematic_script
from ledare.schematic.schematic import Block
from ledare.signoff import finish_placed, placed_rows, report_pb2
from ledare.toolbox.signoff.program import measuring

# Why the gaps are alike, as Stick's expansion states it of a diagram's
# symmetry statements
# (ledare/layout/stick/expansion/symmetry/image_gaps.rs).
WHY = "the diagram's symmetry statements keep the gaps each other's images"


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


@schematic_script(parameters=units_pb2.Length)
def held(p: units_pb2.Length, pdk: pdk_lib.Pdk) -> str:
    """An inverter whose NMOS and PMOS are each `p` wide, so that their rows
    can stand as mirror images up and down."""
    width = units.length_nm(p)
    length = pdk.device_class("core").min_length_nm
    return f"""
        ports([inp("a"), out("y"), supply("vdd"), ground("vss")])
        pmos("MP", "core", d = net("y"), g = net("a"), s = net("vdd"), b = net("vdd"), w = {width}, l = {length})
        nmos("MN", "core", d = net("y"), g = net("a"), s = net("vss"), b = net("vss"), w = {width}, l = {length})
    """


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
    block = held(p, pdk)
    return Drawn(placed_rows.of_block(block, "held.stk", pdk, parameters=p), block)


# Two of the inverters, each on nets of its own but the substrate's, vss,
# which their taps tie to: one cell placed twice.
held_pair = schematic_script(
    "held_pair",
    """
    ports(
        [
            port
            for k in ("1", "2")
            for port in (inp("a" + k), out("y" + k), supply("vdd" + k))
        ] + [ground("vss")],
    )
    for k in ("1", "2"):
        instance("X" + k, child("held"), a = net("a" + k), y = net("y" + k), vdd = net("vdd" + k), vss = net("vss"))
    """,
    parameters=units_pb2.Length,
    children={"held": held},
    module=__name__,
)


def held_pair_cell(p: units_pb2.Length, pdk: pdk_lib.Pdk) -> Drawn:
    """X2 2 um to the right of X1, each the inverter's cell placed
    (`held_cell`), their pins the parent's, and vss, the one net of both,
    joined by the parent's own m4 wire over them, with a via down to each
    of its pins: written directly into the parent's cell, as no diagram of
    the tests' own places cells, and checked for connectivity alone via
    `finish_placed.connected` (`//ledare/layout/draw:finish_placed --connectivity`)."""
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
    cell = Cell(block.name)
    for k, dx in placed.items():
        cell.place(f"X{k}", child).move(dx, 0)
    for shape in shapes:
        cell.add(shape.layer, shape.rect, shape.net, shape.source)
    for pin in pins:
        cell.pin(pin.net, pin.layer, pin.rect)
    cell.freeze()
    return Drawn(finish_placed.connected(cell, block, pdk), block)


class GapsAlikeTest(unittest.TestCase):
    def test_the_report_reads_each_cells_statement_by_its_path(self) -> None:
        pdk = pdk_testing.load("gf180mcuD")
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
        # Every gap of each statement equal, as the line rates OK.
        (width,) = {g.width for s in found.stated_gaps_alike for g in s.gaps}
        # The child's cell with its gaps recorded apart, as a layout that
        # no lowering held them equal in could draw them, which the report
        # carries to each placement, as the line rates Not OK.
        (child,) = (
            c
            for c in library.cells
            if c.WhichOneof("body") == "geometry" and c.geometry.gaps_alike
        )
        child.geometry.gaps_alike[0].gaps[1].width = width + 5
        apart = measuring.measure(library, package, pdk)
        self.assertEqual(
            [(s.path, [g.width for g in s.gaps]) for s in apart.stated_gaps_alike],
            [("X1", [width, width + 5]), ("X2", [width, width + 5])],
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
        pdk = pdk_testing.load("gf180mcuD")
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


Record = tuple[str, str, tuple[int, int, int, int], str, str]


def _whole(lines: Iterable[report_pb2.StatedLeastWidth]) -> list[Record]:
    """Each least-width line's record whole, in the report's order: its
    cell, layer, line, reason and scope, all that the guidelines crate's
    waiver reads of it, so that the Rust test's records are these."""
    return [
        (x.cell, x.layer, (x.line.x0, x.line.y0, x.line.x1, x.line.y1), x.why, x.scope)
        for x in lines
    ]


class EachDrawingTest(unittest.TestCase):
    def test_each_drawing_s_lines_are_recorded_with_its_statement(self) -> None:
        """A subcell `first` that states its m1 least widths draws a line of
        n; the cell continues it with a line of n of its own, and draws a
        line of m beside it, which it states or doesn't. The sign-off gives
        each line with its drawing (the program's records): the subcell's
        stated; the cell's unstated, or stated with its reason where the
        cell states them. The waivers of DFM.2 markers on these records are
        the crate guidelines's test
        (`a_dfm2_marker_s_waiver_by_each_drawing_s_records`), which writes
        them as they are here, gf180mcuD's m1 230 nm wide."""
        tech = Tech(pdk_testing.load("gf180mcuD"))
        w = tech.width("m1")
        self.assertEqual(w, 230)
        theirs = Rect(0, 0, w, 3000)
        continued = Rect(0, 3000, w, 6000)
        beside = Rect(w + 230, 0, 2 * w + 230, 3000)
        for cells_own in ((), (RelaxationStatement((), ("m1",), "the cell's"),)):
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
                subcell: Record = (
                    "top",
                    "m1",
                    (0, 0, 230, 3000),
                    "the subcell's",
                    "first",
                )
                if cells_own:
                    stated = [
                        subcell,
                        ("top", "m1", (0, 3000, 230, 6000), "the cell's", ""),
                        ("top", "m1", (460, 0, 690, 3000), "the cell's", ""),
                    ]
                    unstated = []
                else:
                    stated = [subcell]
                    unstated = [
                        ("top", "m1", (0, 3000, 230, 6000), "", ""),
                        ("top", "m1", (460, 0, 690, 3000), "", ""),
                    ]
                self.assertEqual(_whole(found.stated_least_widths), stated)
                self.assertEqual(_whole(found.unstated_least_widths), unstated)

    def test_a_placed_blocks_line_is_its_parents_to_read(self) -> None:
        """A cell states its m1 least widths and draws a line of n, which
        a placed block X1 continues by a line of its own that it doesn't
        state: under the cell, X1's line stands in the cell's frame by X1's
        path, unstated, beside the cell's stated line, so that a DFM.2
        marker along the wire that the two make, which the deck reads as
        one, isn't waived, and one on the cell's line alone is (the crate
        guidelines's `a_dfm2_marker_s_waiver_by_each_drawing_s_records`)."""
        tech = Tech(pdk_testing.load("gf180mcuD"))
        w = tech.width("m1")
        self.assertEqual(w, 230)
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
            _whole(found.unstated_least_widths),
            [
                ("block", "m1", (0, 0, 230, 3000), "", ""),
                ("top", "m1", (0, 3000, 230, 6000), "", "X1"),
            ],
        )
        self.assertEqual(
            _whole(found.stated_least_widths),
            [("top", "m1", (0, 0, 230, 3000), "the cell's", "")],
        )


if __name__ == "__main__":
    unittest.main()
