"""A layout draws a row of cells (Stick's `cells`, rows/native.py's
`instances`), its rows a stick diagram of rows alone placed as the drawing
step places them (testdata/cell_rows_*.stk, `case_drawing.rows`): each
instance that it names placed as the cell that its
block's own layout drew, found among the layout's children by its module's
name (`ChildCells.of_module`), where the rows' placement puts it, mirrored
and turned as the row says; the cells moved with the rows that a lowering
places again, in the layout and in its snapshot; what `finish` checks of
them; and what placing them refuses. The children are an inverter's cells,
drawn as `inverter_case.draw_inverter` drew them, its rows a diagram of rows
alone (testdata/inverter_rows.stk) under its graph kept as text, given by
their module alone, as a diagram parent's draw step is given them. That a
row written in
Python places as its message does is `Layout.place_rows`' own, and goes
with it."""

from __future__ import annotations

import sys
import unittest
from collections.abc import Sequence
from typing import Any, cast

from ledare import units, units_pb2
from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2, inverter_case, layout_state
from ledare.layout.cell import Cell, Shape, from_library
from ledare.layout.child_cells import ChildCell, ChildCells
from ledare.layout.devices import primitives
from ledare.layout.geometry import Rect, Transform
from ledare.layout.layout import (
    Layout,
    LayoutError,
    NativeRows,
    Routed,
    Snapshot,
    single_cuts,
)
from ledare.layout.routing import graph as g
from ledare.layout.routing import graph_texts
from ledare.layout.routing.lowered import apply_lowering, objects_of, rows_of
from ledare.layout.routing.lowering.rows_messages import message_of, rows_of_message
from ledare.layout.routing.orders import bottom_to_top
from ledare.layout.rows import native
from ledare.layout.stick.cases import case_drawing, fixture_goldens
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
from ledare.schematic.testing import fragment
from ledare.tests.chain_fixture import testing

_PORTS = [inp("a"), out("y"), supply("vdd"), ground("vss")]


@generator(parameters=units_pb2.Length, ports=_PORTS)
def inverter(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """An inverter whose NMOS is `p` wide and its PMOS twice as wide."""
    core = pdk.device_class("core")
    width, length = units.length_nm(p), core.min_length_nm
    netlist.add("MP", core.pmos(w=2 * width, l=length), d="y", g="a", s="vdd", b="vdd")
    netlist.add("MN", core.nmos(w=width, l=length), d="y", g="a", s="vss", b="vss")


def inverter_cell(p: units_pb2.Length, pdk: pdk_lib.Pdk) -> Cell:
    """The inverter at `p` on `pdk`, finished, drawn as
    `inverter_case.draw_inverter` drew it: its rows, from the top vdd's
    tap, MP, MN and vss's tap, a stick diagram of rows alone
    (testdata/inverter_rows.stk), on gf180mcuD with vdd's single cuts, and
    routed from the inverter's graph kept as text (`inverter_case.ROUTING`),
    m3 and m4 left open."""
    layout = Layout(inverter(p, pdk), pdk)
    if pdk.name == "gf180mcuD":
        layout.state(
            single_cuts(
                "vdd",
                why=(
                    "the supply's landing and the output's access on the PMOS "
                    "stand too near for the lowering to prove two cuts' pads "
                    "apart on both: with vdd's one cut, y's vias hold two"
                ),
            )
        )
    case_drawing.rows(layout, "inverter_rows.stk")
    layout.leave_open(
        "m3", "m4", why="a parent routes over it on m4 and lands on its pins on m3"
    )
    graph_texts.drawn(layout, inverter_case.ROUTING)
    return layout.finish()


@generator(parameters=units_pb2.Length, ports=_PORTS)
def chain(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """Two inverters in a chain, the first 1 um wide and the second `p`."""
    netlist.add("X1", inverter(units.um(1), pdk), a="a", y="mid", vdd="vdd", vss="vss")
    netlist.add("X2", inverter(p, pdk), a="mid", y="y", vdd="vdd", vss="vss")


@generator(parameters=units_pb2.Length, ports=_PORTS)
def loaded(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """The chain, its output loaded by a resistor R1 to vss."""
    netlist.add("X1", inverter(units.um(1), pdk), a="a", y="mid", vdd="vdd", vss="vss")
    netlist.add("X2", inverter(p, pdk), a="mid", y="y", vdd="vdd", vss="vss")
    unit = pdk.resistor_class("poly_high").resistor(l=units.um(2))
    netlist.add("R1", unit, a="y", b="vss", body="vss")


def _children(pdk: pdk_lib.Pdk, *widths: int) -> ChildCells:
    """The inverter's cells at each of `widths`, in um, on `pdk`, given by
    their module alone (`ChildCell.of_library`)."""
    return ChildCells(
        ChildCell.of_library(
            inverter_cell(units.um(w), pdk).library(pdk.name),
            f"//test:inverter_{w}um's layout",
        )
        for w in widths
    )


def _layout(pdk: pdk_lib.Pdk) -> Layout:
    """A layout of the chain at 2 um, given its inverters' cells."""
    return Layout(chain(units.um(2), pdk), pdk, _children(pdk, 1, 2))


def _loaded(pdk: pdk_lib.Pdk) -> Layout:
    """A layout of the loaded chain at 2 um, given its inverters' cells."""
    return Layout(loaded(units.um(2), pdk), pdk, _children(pdk, 1, 2))


def _pads(tech: Tech) -> list[Shape]:
    """An m2-m3 via's cut and pads at the origin, landed on both."""
    return primitives.via(tech, "m2", "m3", 0, 0, "y", landed={"m2", "m3"})


def _cell(
    pdk: pdk_lib.Pdk,
    name: str,
    ports: dict[str, list[tuple[str, Rect]]],
    open_layers: Sequence[str] = ("m1", "m2", "m3", "m4"),
) -> tuple[Block, cell_pb2.Library]:
    """A block `name` of one NMOS joining its `ports`, and its cell, drawn
    by hand: each port's shapes, each a pin, the metals `open_layers` left
    open."""
    core = pdk.device_class("core")
    nets = list(ports)
    netlist = Netlist()
    netlist.add(
        "MN",
        core.nmos(w=units.um(1), l=core.min_length_nm),
        d=nets[0],
        g=nets[0],
        s=nets[-1],
        b=nets[-1],
    )
    block = fragment(netlist, name, out)
    cell = cell_pb2.Cell(name=block.name)
    for net, shapes in ports.items():
        for layer, r in shapes:
            rect = cell_pb2.Rect(x0=r.x0, y0=r.y0, x1=r.x1, y1=r.y1)
            cell.geometry.shapes.add(layer=layer, net=net, rect=rect)
            cell.geometry.pins.add(net=net, layer=layer, rect=rect)
    cell.geometry.open_layers.add(layers=list(open_layers), why="test")
    return block, cell_pb2.Library(pdk=pdk.name, top=block.name, cells=[cell])


def _row_shapes(layout: Layout) -> list[Shape]:
    """What a snapshot of `layout` reads of it."""
    return list(layout.snapshot().shapes)


def _drawn_on(snapshot: Snapshot, terminal: str) -> Routed:
    """What a lowering drew on `snapshot`, its rows placed again: an m1
    pad over the top of contact `terminal` where the rows stand, as a via
    on it would draw one."""
    assert snapshot.native_rows is not None
    rect = snapshot.native_rows.pins[terminal].rect
    pad = Shape("m1", Rect(rect.x0, rect.y1 - 300, rect.x1, rect.y1), "y")
    return Routed(snapshot, (pad,))


class CellRowsTest(unittest.TestCase):
    def test_the_cells_stand_where_the_rows_put_them(self) -> None:
        """X1 mirrored and X2 turned by a quarter, each an instance whose
        placement is the rows', its pins the row's contacts."""
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=name):
                pdk = pdk_lib.load(name)
                layout = _layout(pdk)
                placed = case_drawing.rows(layout, "cell_rows_turned.stk").row("stages")
                instances = {i.name: i for i in layout.cell.instances}
                self.assertEqual(
                    {n: i.transform for n, i in instances.items()},
                    {p.name: p.transform for p in placed.placements},
                )
                # Mirrored left to right is cell.proto's mirror, about the x
                # axis, turned by 180.
                self.assertEqual(
                    [
                        (i.transform.rotation, i.transform.mirror)
                        for i in instances.values()
                    ],
                    [(180, True), (90, False)],
                )
                # Each placed pin is the row's contact of its port, which
                # the routing lands on.
                for contact in placed.contacts:
                    _, instance, port = contact.name.split(".")[:3]
                    self.assertIn(
                        contact.shape.rect,
                        [p.rect for p in instances[instance].pins(port)],
                        contact.name,
                    )
                self.assertEqual(
                    placed.active, Rect.bounding(i.bbox for i in instances.values())
                )
                # The rows draw none of the cells' shapes: they are the
                # instances'.
                self.assertEqual(layout.cell.shapes, [])
                self.assertEqual(
                    {i.cell.name for i in instances.values()},
                    {b.name for b in layout.schematic.blocks.values()},
                )

    def test_the_cells_move_with_the_rows_placed_again(self) -> None:
        """A lowering that widens the gap below the row of cells moves its
        cells up with it, in the layout and in a snapshot of it alike."""
        pdk = pdk_lib.load("sky130A")
        stages = "stages"

        def placed() -> tuple[Layout, NativeRows]:
            layout = _loaded(pdk)
            return layout, case_drawing.rows(layout, "cell_rows_loaded.stk")

        layout, rows = placed()
        before = {i.name: i.transform for i in layout.cell.instances}
        (gap,) = (
            rows.rows[i].envelope.y0 - rows.rows[j].envelope.y1
            for i, j in rows.adjacent
        )
        snapshot = layout.snapshot()
        self.assertEqual(snapshot.shapes, tuple(_row_shapes(layout)))
        widened = snapshot.widened([gap + 500])
        moved = layout._widened([gap + 500])
        after = {i.name: i.transform for i in layout.cell.instances}
        self.assertEqual(
            after,
            {p.name: p.transform for p in moved.row(stages).placements},
        )
        for name, transform in before.items():
            self.assertEqual(
                (after[name].x, after[name].y, after[name].mirror),
                (transform.x, transform.y + 500, transform.mirror),
            )
        # The snapshot placed again reads what the layout placed again
        # holds, the cells' shapes where they now stand, and its extent.
        self.assertEqual(widened.shapes, tuple(_row_shapes(layout)))
        self.assertEqual(widened.extent, layout.snapshot().extent)
        # A layout placed so from the start draws the same.
        again, _ = placed()
        again._widened([gap + 500])
        self.assertEqual(
            [(i.name, i.transform) for i in again.cell.instances],
            [(i.name, i.transform) for i in layout.cell.instances],
        )
        # Anything else drawn after the rows would stay, so they can't move.
        layout.cell.add("m1", Rect(0, -1000, 500, -500), "vss", cell_pb2.Shape.BLOCK)
        with self.assertRaisesRegex(LayoutError, "would no longer stand"):
            layout._widened([gap + 1000])

    def test_rows_placed_again_in_a_transaction(self) -> None:
        """A transaction's copy shares the rows as placed and the messages
        that placed them, and holds its own cell's instances, which it
        moves as it places the rows again: a step that fails leaves the
        layout as it was, its rows the same object; one that commits
        leaves the layout the copy's rows, and the instances that it holds
        its cell's, where they were moved."""
        pdk = pdk_lib.load("sky130A")
        layout = _loaded(pdk)
        rows = case_drawing.rows(layout, "cell_rows_loaded.stk")
        (gap,) = (
            rows.rows[i].envelope.y0 - rows.rows[j].envelope.y1
            for i, j in rows.adjacent
        )
        libraries = layout._row_libraries
        modules = layout._row_modules
        # A dummy, which these rows draw none of, for the copy's order.
        layout._rows.add_dummies([circuit_pb2.Mosfet(fingers=1)])
        # The copy copies the instances, the cells placed and the dummies
        # where it copied the fields that held them, before the fill
        # exclusions, which find them copied (Sol's review of !1266).
        found: list[tuple[bool, bool, bool]] = []

        class Order:
            def __deepcopy__(self, memo: dict[int, object]) -> Order:
                found.append(
                    (
                        all(id(i) in memo for i in layout._row_instances.values()),
                        all(id(c) in memo for c in layout._row_cells),
                        all(id(d) in memo for d in layout._dummies),
                    )
                )
                return Order()

        # A field that holds the rows, beside the state: the copy holds
        # the rows themselves, as `Layout._shared` gives them to the memo
        # first (the re-check of !1266, where copying them raised).
        class Alias:
            def __init__(self, held: NativeRows) -> None:
                self.rows = held

        layout._fill_exclusions.append(cast(Any, Order()))
        layout._fill_exclusions.append(cast(Any, Alias(rows)))
        self.assertTrue(layout._row_instances and layout._row_cells)
        before = layout_state.state(layout)
        moved: list[NativeRows] = []
        with (
            self.assertRaisesRegex(LayoutError, "refused"),
            layout.transaction() as drawing,
        ):
            self.assertIs(drawing._native_rows, rows)
            self.assertTrue(
                all(a is b for a, b in zip(drawing._row_libraries, libraries))
            )
            self.assertTrue(all(a is b for a, b in zip(drawing._row_modules, modules)))
            for name, instance in drawing._row_instances.items():
                self.assertIsNot(instance, layout._row_instances[name])
                self.assertTrue(any(i is instance for i in drawing.cell.instances))
            self.assertIs(cast(Any, drawing._fill_exclusions[-1]).rows, rows)
            moved.append(drawing._widened([gap + 500]))
            self.assertIs(drawing._native_rows, moved[0])
            raise LayoutError("refused")
        self.assertEqual(found, [(True, True, True)])
        self.assertEqual(layout_state.state(layout), before)
        self.assertIs(layout._native_rows, rows)
        self.assertEqual(len(layout._descriptions), 1)
        with layout.transaction() as drawing:
            widened = drawing._widened([gap + 500])
        self.assertIs(layout._native_rows, widened)
        self.assertEqual(layout._descriptions, [widened.description])
        at = {p.name: p.transform for p in widened.row("stages").placements}
        for name, instance in layout._row_instances.items():
            self.assertTrue(any(i is instance for i in layout.cell.instances))
            self.assertEqual(instance.transform, at[name])

    def test_a_lowering_that_widens_the_gap_moves_the_cells(self) -> None:
        """What a lowering does where its solve widens a gap
        (`routing.lower`): it places the rows again on its snapshot, draws
        there and applies the snapshot to the layout, which takes the rows
        as the snapshot placed them, the cells moved up with their row; a
        via drawn on the snapshot, on the resistor's upper terminal, stays
        where it was drawn."""
        pdk = pdk_lib.load("sky130A")
        layout = _loaded(pdk)
        stages = "stages"
        rows = case_drawing.rows(layout, "cell_rows_loaded_turned.stk")
        placed, load = rows.row(stages), rows.row("load")
        (gap,) = (
            rows.rows[i].envelope.y0 - rows.rows[j].envelope.y1
            for i, j in rows.adjacent
        )
        before = {i.name: i.transform for i in layout.cell.instances}
        widened = layout.snapshot().widened([gap + 700])
        upper = max(load.contacts, key=lambda c: c.shape.rect.y1)
        drawn = _drawn_on(widened, upper.name)
        layout.apply(drawn)
        assert widened.native_rows is not None
        self.assertIs(layout.native_rows, widened.native_rows)
        by = widened.native_rows.row(stages).offset - placed.offset
        self.assertEqual(by, 700)
        self.assertEqual(
            {i.name: i.transform for i in layout.cell.instances},
            {
                n: Transform(t.x, t.y + by, t.rotation, t.mirror)
                for n, t in before.items()
            },
        )
        # The snapshot that it drew on held the cells' shapes where the
        # layout now has them, and the layout holds what it drew.
        self.assertEqual(
            widened.shapes,
            tuple(s for s in layout.snapshot().shapes if s not in drawn.shapes),
        )
        for shape in drawn.shapes:
            self.assertIn(shape, layout.cell.shapes)

    def test_a_solve_that_widens_the_gap_moves_the_cells_pins_and_metal(
        self,
    ) -> None:
        """A row of cells above another, fixed at the bottom: the upper
        cell's y pin a narrow m3 column at its bottom edge, an m3 bar of
        another net above it across the same lane, with room between them
        for an m2-m3 via, which a native access up from the pin lands on;
        the lower cell's m2 bar, a wire on which the via stands above by five
        times m2's least space (a `Spacing` of their nets, which an order
        keeps between routing items, not objects). The room
        stands the via too low for that space:
        the lowering's solve widens the gap, and draws the via between the
        pin and the bar where the row moved them both. Where its rows held
        the upper cell's shapes unowned, the bar stood where it was placed,
        a ceiling below the via's floor, and its single-cut pass failed."""
        pdk = pdk_lib.load("gf180mcuD")
        tech = Tech(pdk)
        (pad3,) = (s.rect for s in _pads(tech) if s.layer == "m3")
        # The pin, as narrow as an m3 wire, so that the access's lane is
        # fixed, and as tall as m3's least area asks; and the bar a pad of
        # the via and m3's space above it, and a grid step: room for the via
        # over the pin alone.
        wide = tech.width("m3")
        pin = Rect(1100 - wide // 2, 0, 1100 - wide // 2 + wide, 800)
        bottom = pin.y1 + pad3.height + tech.drawn_space("m3") + tech.grid
        bar = Rect(0, bottom, 2200, bottom + 300)
        upper, upper_cells = _cell(
            pdk, "upper", {"y": [("m3", pin)], "w": [("m3", bar)]}
        )
        # The lower cell fills m1, and leaves m2 open, its bar, its z pin, an
        # object of its own; the bar as wide as an m2 wire, so that the wire
        # on it is the bar, whose own metal the proof holds to the spacing
        # too, which no order keeps, as an object's footprint has no net.
        floor, floor_cells = _cell(
            pdk,
            "floor",
            {
                "z": [
                    ("m1", Rect(0, 0, 2200, 300)),
                    ("m2", Rect(100, 600 - tech.width("m2"), 2100, 600)),
                ]
            },
            open_layers=["m2", "m3", "m4"],
        )
        netlist = Netlist()
        netlist.add("X1", upper, y="out", w="w")
        netlist.add("X2", floor, z="z")
        parent = netlist.build("stacked", [out("out"), out("w"), out("z")])
        layout = Layout(
            parent,
            pdk,
            ChildCells(
                ChildCell.of_library(c, f"//test:{c.top}")
                for c in (upper_cells, floor_cells)
            ),
        )
        uppers, floors = "uppers", "floors"
        rows = case_drawing.rows(layout, "cell_rows_stacked.stk")
        before = rows.row(uppers).offset
        # The z pin on m2 (z has two, `.0` on m1 and `.1` on m2).
        (shelf,) = (c for c in rows.row(floors).contacts if c.shape.layer == "m2")
        # The lowering's rows hold the upper cell's shapes as the snapshot's,
        # each owned by its row.
        snapshot = layout.snapshot()
        assert snapshot.native_rows is not None
        cells = snapshot.cell_shapes()
        owned = rows_of(snapshot.native_rows, cells)
        self.assertEqual(
            sorted((s.rect.y0, r) for s, r in cells),
            sorted(
                [(before, "uppers"), (before + bar.y0, "uppers")]
                + [
                    (rows.row(floors).offset, "floors"),
                    (rows.row(floors).offset + 600 - tech.width("m2"), "floors"),
                ]
            ),
        )
        for shape, name in cells:
            self.assertIn(shape, snapshot.shapes)
            self.assertIn(shape, owned.shapes)
            self.assertEqual(owned.owners[shape], name)
        apply_lowering(
            layout,
            g.Graph(
                (
                    g.Pin("native", "uppers.X1.y", native_area=True),
                    g.Via("landing", "m2", "m3"),
                    g.Pin("shelf", shelf.name),
                    g.Junction("end", "m2"),
                ),
                (
                    g.Segment("escape", "m3", "native", "landing", "up"),
                    g.Segment("ledge", "m2", "shelf", "end", "right"),
                ),
                orders=(bottom_to_top(["ledge", "landing"]),),
                accesses=(g.NativeAccess("access", "native", "landing", "up"),),
                spacings=(g.Spacing("apart", ("out",), ("z",), 5),),
            ),
            rows.pins,
            objects_of(rows),
        )
        widened = layout.native_rows
        assert widened is not None
        by = widened.row(uppers).offset - before
        self.assertGreater(by, 0)
        self.assertEqual(widened.row(floors).offset, rows.row(floors).offset)
        x1 = next(i for i in layout.cell.instances if i.name == "X1")
        (moved,) = x1.pins("w")
        # The via's cuts stand below the bar where it moved, and reach above
        # where it was placed: a bar that stayed would have been a ceiling
        # below the via's floor.
        cuts = [s.rect for s in layout.cell.shapes if s.layer == "via2"]
        self.assertTrue(cuts)
        for cut in cuts:
            self.assertLessEqual(cut.y1, moved.rect.y0)
        self.assertGreater(max(c.y1 for c in cuts), before + bar.y0)

    def test_a_row_of_mim_cells_gives_the_lowering_its_spaces_between_layers(
        self,
    ) -> None:
        # sky130A: a child that draws a MIM top plate, capm, over its bottom
        # plate's m3, filling every layer, placed as a row of cells through
        # its rows' placement: the row's bound gives the seam's spaces
        # between a layer that its cells draw and one of the routing, past the
        # rules' (placed.proto's `Object.crosses`), the plate's 0.4 um of
        # via3 and 0.5 um of m3 (capm.11) among them, in the placement's rows
        # (`NativeRows.object_crosses`), in the lowering's copy of them
        # (`objects_of`, `rows_of`, which the drawing step reads), and
        # through the lowering's message of its rows, which the lowering's
        # crates read.
        pdk = pdk_lib.load("sky130A")
        plate, plate_cells = _cell(
            pdk,
            "plate",
            {
                "t": [("capm", Rect(0, 0, 2000, 2000))],
                "b": [("m3", Rect(-140, -140, 2140, 2140))],
            },
            open_layers=(),
        )
        netlist = Netlist()
        netlist.add("X1", plate, t="t", b="b")
        parent = netlist.build("capped", [out("t"), out("b")])
        layout = Layout(
            parent,
            pdk,
            ChildCells([ChildCell.of_library(plate_cells, "//test:plate")]),
        )
        rows = case_drawing.rows(layout, "cell_rows_plates.stk")
        placed = dict(rows.object_crosses)["row.plates"]
        self.assertIn(("capm", "via3", 400), placed)
        self.assertIn(("capm", "m3", 500), placed)
        self.assertEqual(objects_of(rows)["row.plates"].crosses, placed)
        lowered = rows_of(rows, layout.snapshot().cell_shapes())
        self.assertEqual(lowered.objects["row.plates"].crosses, placed)
        back = rows_of_message(message_of(lowered))
        self.assertEqual(back.objects["row.plates"].crosses, placed)

    def test_a_layout_of_a_row_of_cells_finishes(self) -> None:
        """Ledare's shared chain, its stages a row of cells, the second
        mirrored, joined by its stick diagram's tracks over them: `finish`
        checks the placed instances as it checks those that Python
        placed."""
        for name in testing.PDKS:
            with self.subTest(pdk=name):
                cell = testing.draw(pdk_lib.load(name)).cell
                self.assertEqual(
                    sorted(
                        (i.name, i.transform.rotation, i.transform.mirror)
                        for i in cell.instances
                    ),
                    [("X1", 0, False), ("X2", 180, True)],
                )
                # Of each module, the cells given of it are one cell.
                self.assertEqual(len(cell.cells()), 3)

    def test_a_track_lands_where_two_pins_overlap(self) -> None:
        """In the shared chain, as its build drew it, X1's output's pin
        runs from its drain up to its top edge and X2's input's from its
        bottom edge up to its gate, so they overlap over less than either:
        mid's track over the row stands within the overlap, and its vias'
        cuts within the pins, a via on each. Its DRC and LVS are the chain's
        own tests."""
        for name in testing.PDKS:
            with self.subTest(pdk=name):
                cell = from_library(
                    cell_pb2.Library.FromString(
                        testing.built("chain", name).cells.read_bytes()
                    )
                )
                placed = {i.name: i for i in cell.instances}
                output = placed["X1"].pin("y").rect
                into = placed["X2"].pin("a").rect
                low, high = max(output.y0, into.y0), min(output.y1, into.y1)
                self.assertLess(high - low, min(output.height, into.height))
                # Beyond the overlap, each pin runs to its own edge alone.
                self.assertGreater(output.y1, high)
                self.assertLess(into.y0, low)
                cut = Tech(pdk_lib.load(name)).cut_between("m3", "m4").name
                track = [
                    s.rect for s in cell.shapes if s.net == "mid" and s.layer == "m4"
                ]
                cuts = [
                    s.rect for s in cell.shapes if s.net == "mid" and s.layer == cut
                ]
                self.assertTrue(track and cuts)
                for rect in track:
                    self.assertTrue(
                        low <= rect.y0 and rect.y1 <= high, (rect, low, high)
                    )
                # A via on each pin, its cuts within it.
                for pin in (output, into):
                    self.assertTrue([c for c in cuts if pin.contains(c)], (pin, cuts))
                for rect in cuts:
                    self.assertTrue(any(pin.contains(rect) for pin in (output, into)))

    def test_an_instance_left_out_is_unplaced(self) -> None:
        pdk = pdk_lib.load("sky130A")
        layout = _layout(pdk)
        case_drawing.rows(layout, "cell_rows_one.stk")
        with self.assertRaisesRegex(LayoutError, "instance X2 is not placed"):
            layout.finish()

    def test_an_instance_is_placed_once(self) -> None:
        # Given with what drew them, as a test's fixture is, the cells are
        # found both ways: by `ChildCells.cell`, which a fixture places by
        # `Cell.place`, and by a row of cells, which refuses an instance
        # placed before it.
        pdk = pdk_lib.load("sky130A")
        children = ChildCells(
            ChildCell(
                inverter,
                units.um(w),
                inverter_cell(units.um(w), pdk).library(pdk.name),
                f"//test:inverter_{w}um's layout",
            )
            for w in (1, 2)
        )
        layout = Layout(chain(units.um(2), pdk), pdk, children)
        layout.cell.place(
            "X1", layout.children.cell("X1", layout.schematic.instance("X1"), pdk)
        )
        with self.assertRaisesRegex(
            LayoutError,
            r"cell_rows_two\.stk:\d+: instances\('X1 X2', name='stages'\): X1 is "
            "placed more than once",
        ):
            case_drawing.rows(layout, "cell_rows_two.stk")

    def test_a_cell_not_given_is_refused_after_the_rows_source(self) -> None:
        """Where no cells of an instance's module are given, or two
        different ones, or another PDK's, the row is refused after its
        source and its code, naming the instance, its module and the fix,
        before anything is placed."""
        pdk = pdk_lib.load("sky130A")
        block = chain(units.um(2), pdk)
        module = block.instance("X2").name
        # X2's cells with a shape fewer: another Library of its module.
        other = inverter_cell(units.um(2), pdk).library(pdk.name)
        (top,) = (c for c in other.cells if c.name == module)
        top.geometry.shapes.pop()
        gf180 = pdk_lib.load("gf180mcuD")
        elsewhere = inverter_cell(units.um(2), gf180).library(gf180.name)
        elsewhere.top = module
        for children, message in (
            (
                _children(pdk, 1),
                f"no cells of its module, {module}, are given.*`children`",
            ),
            (
                ChildCells(
                    [*_children(pdk, 1, 2), ChildCell.of_library(other, "elsewhere")]
                ),
                f"two different cells are named {module}",
            ),
            (
                ChildCells(
                    [*_children(pdk, 1), ChildCell.of_library(elsewhere, "gf180")]
                ),
                "drawn on gf180mcuD, not on sky130A",
            ),
        ):
            with self.subTest(message=message):
                layout = Layout(block, pdk, children)
                # The diagram's refusal holds the rows' on a line of its own.
                with self.assertRaisesRegex(
                    LayoutError,
                    f"(?m)^{block.name}: cell_rows_two\\.stk:\\d+: "
                    r"instances\('X1 X2', name='stages'\): X2\b.*" + message,
                ):
                    case_drawing.rows(layout, "cell_rows_two.stk")
                self.assertEqual(layout.cell.instances, [])

    def test_a_row_from_its_message_places_the_cells_alike(self) -> None:
        """A stick diagram's row of cells, as its declarations' message
        holds it, places the cells as the row written in Python does."""
        pdk = pdk_lib.load("gf180mcuD")
        python = _layout(pdk)
        rows = python.place_rows(
            native.instances("X1 X2", name="stages", turned={"X1": 180})
        )
        message = native.declared(rows=[r.declaration for r in rows.rows])
        again = _layout(pdk)
        again.place_declarations(message.declarations)
        self.assertEqual(
            [(i.name, i.cell.name, i.transform) for i in again.cell.instances],
            [(i.name, i.cell.name, i.transform) for i in python.cell.instances],
        )


if __name__ == "__main__":
    rest = fixture_goldens.configured(sys.argv[1:])
    unittest.main(argv=[sys.argv[0], *rest])
