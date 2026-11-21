"""A layout holds a subcell of its block's stick diagram through `finish`
(stick_format.md, "Subcells"): a row of cells places the cell that the
subcell's own drawing drew (`Layout(..., part=...)`), transparent, its nets
the block's own and the blocks that it places at their own paths; the rows
placed again place it again; the block's connectivity is strict, where a
subcell's own drawing takes a port's net in pieces each of which reaches a
pin of it; the fill's checks see the blocks that a subcell places; the
dummy switches' check reads across its cut, and the techniques of the
cell's own native rows leave it out; and no file holds it, as its flatten
isn't built yet.

The block is a chain of two units, X1 from a to mid and X2 from mid to b,
each a cell drawn by hand: its port p's pin at its top and q's at its
bottom, on m2. The subcell `first` owns X1, so a and mid cross its cut; its
placer places it above X2, and joins mid by a strip of m2 between the two
facing pins. A unit holds no device, so a piece of metal reaches a
terminal at a pin alone: mid is a port of the chain too, which its placer
pins on X2's pin."""

from __future__ import annotations

import tempfile
import unittest
from collections.abc import Sequence
from pathlib import Path
from unittest import mock

from ledare import units, units_pb2
from ledare.layout import (
    abutment,
    cell_pb2,
    child_cells,
    gds,
    generate,
    golden,
    switch_case,
)
from ledare.layout.cell import Instance
from ledare.layout.child_cells import ChildCell, ChildCells
from ledare.layout.errors import LayoutError
from ledare.layout.geometry import Rect
from ledare.layout.layout import Layout, NativeRows
from ledare.layout.layout import layout as layout_generator
from ledare.layout.routing import lowered
from ledare.layout.routing.graph import Graph
from ledare.layout.rows import native, placement_pb2
from ledare.layout.rows.declarations import row, tap
from ledare.layout.stick.frontend import part_pb2
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.schematic import Block, Netlist, generator, inout, out

# A unit's cell: 2 um square, p's pin over its top, q's over its bottom.
_P = Rect(200, 1400, 1800, 1800)
_Q = Rect(200, 200, 1800, 600)


def _unit(
    pdk: pdk_lib.Pdk, open_layers: Sequence[str], area: bool
) -> tuple[Block, cell_pb2.Library]:
    """The unit, a block of one NMOS from p to q, and its cell, drawn by
    hand, `open_layers` left open, and, where `area`, its whole box stated
    fill-sensitive, as the PDK's first layer of stated areas marks it."""
    core = pdk.device_class("core")
    netlist = Netlist()
    netlist.add(
        "MN", core.nmos(w=units.um(1), l=core.min_length_nm), d="p", g="p", s="q", b="q"
    )
    block = netlist.build("unit", [out("p"), out("q")])
    cell = cell_pb2.Cell(name=block.name)
    for net, r in (("p", _P), ("q", _Q)):
        rect = cell_pb2.Rect(x0=r.x0, y0=r.y0, x1=r.x1, y1=r.y1)
        cell.geometry.shapes.add(layer="m2", net=net, rect=rect)
        cell.geometry.pins.add(net=net, layer="m2", rect=rect)
    if area:
        (layer, *_) = pdk.descriptor.layout.stated_fill_exclusions
        cell.geometry.shapes.add(
            layer=layer, rect=cell_pb2.Rect(x0=0, y0=0, x1=2000, y1=2000)
        )
    cell.geometry.open_layers.add(layers=list(open_layers), why="test")
    return block, cell_pb2.Library(pdk=pdk.name, top=block.name, cells=[cell])


class _Chain:
    """The chain on `pdk`, its units leaving `open_layers` open, each
    stating its box fill-sensitive where `areas`, its port a joined at its
    top edge where `edged`."""

    def __init__(
        self,
        pdk: pdk_lib.Pdk,
        open_layers: Sequence[str] = ("m1", "m2", "m3", "m4"),
        areas: bool = False,
        edged: bool = False,
    ) -> None:
        self.pdk = pdk
        unit, library = _unit(pdk, open_layers, areas)
        netlist = Netlist()
        netlist.add("X1", unit, p="a", q="mid")
        netlist.add("X2", unit, p="mid", q="b")
        a = out("a", edge="top") if edged else out("a")
        self.block = netlist.build("chain", [a, out("mid"), out("b")])
        self.children = ChildCells([ChildCell.of_library(library, "//test:unit")])
        self.part = part_pb2.Part(name="first", instances=["X1"], ports=["a", "mid"])

    def drawing(self, extra: Rect | None = None, pinned: bool = False) -> Layout:
        """The subcell's own drawing, X1 in a row of cells, its pins of a
        and mid copies of X1's, with `extra`, a piece of a on m2 apart
        from them, pinned where `pinned`."""
        layout = Layout(self.block, self.pdk, self.children, part=self.part)
        rows = layout.place_rows(native.instances("X1", name="one"))
        for port, net in (("p", "a"), ("q", "mid")):
            pin = rows.pins[f"one.X1.{port}"]
            layout.add(pin.layer, pin.rect, net)
            layout.pin(net, pin.layer, pin.rect)
        if extra is not None:
            layout.add("m2", extra, "a")
            if pinned:
                layout.pin("a", "m2", extra)
        return layout

    def subcell(self) -> placement_pb2.Subcell:
        """The subcell: its part, and the cells that its drawing drew."""
        cell = self.drawing().finish()
        return placement_pb2.Subcell(part=self.part, cells=cell.library(self.pdk.name))

    def placer(self) -> tuple[Layout, NativeRows]:
        """The block's own layout: the subcell above X2, each in a row of
        cells, and the rows that it placed."""
        layout = Layout(self.block, self.pdk, self.children, subcells=[self.subcell()])
        rows = layout.place_rows(
            native.instances("first", name="sub"),
            native.instances("X2", name="stages"),
        )
        return layout, rows

    def joined(self, layout: Layout, join: bool = True) -> None:
        """The block's own pins of a, mid and b, copies of its rows' pins,
        and, where `join`, mid's two pins joined by a strip of m2."""
        rows = layout.native_rows
        assert rows is not None
        for contact, net in (
            ("sub.first.a", "a"),
            ("stages.X2.p", "mid"),
            ("stages.X2.q", "b"),
        ):
            pin = rows.pins[contact]
            layout.add(pin.layer, pin.rect, net)
            layout.pin(net, pin.layer, pin.rect)
        if join:
            upper, lower = (
                rows.pins["sub.first.mid"].rect,
                rows.pins["stages.X2.p"].rect,
            )
            x0, x1 = max(upper.x0, lower.x0), min(upper.x1, lower.x1)
            layout.add("m2", Rect(x0, lower.y0, x1, upper.y1), "mid")


@generator(parameters=units_pb2.Length, ports=[inout("top"), inout("bottom")])
def capacitor(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """A MIM capacitor `p` wide and long."""
    part = pdk.capacitor_class("mim").capacitor(w=p, l=p)
    netlist.add("C", part, a="top", b="bottom")


@layout_generator(schematic=capacitor)
def capacitor_layout(p: units_pb2.Length, layout: Layout) -> None:
    """The capacitor with its terminals' pins, stated fill-sensitive, its
    cell's edges 4 um left of it and below it, by strips of its bottom
    plate, gf180mcuD's diffusion fill's ring, the least of its rings
    (fill/fill_exclusion_test.py's)."""
    c = layout.capacitor("C")
    for terminal in ("a", "b"):
        shape = c.terminal("C", terminal)
        layout.pin(shape.net, shape.layer, shape.rect)
    box, plate = c.bbox, c.terminal("C", "b")
    x, y = plate.rect.x0 + 300, plate.rect.y0 + 300
    layout.add(plate.layer, Rect(box.x0 - 4000, plate.rect.y0, x, y), plate.net)
    layout.add(plate.layer, Rect(plate.rect.x0, box.y0 - 4000, x, y), plate.net)
    layout.exclude_fill("C", why="its parasitics would change")


@generator(
    parameters=units_pb2.Length,
    ports=[inout("top"), inout("bottom"), inout("ca"), inout("cb")],
)
def beside(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """The capacitor 6 um wide as X2, and a MIM capacitor C1 `p` wide and
    long, of the block's own."""
    netlist.add("X2", capacitor(units.um(6), pdk), top="top", bottom="bottom")
    part = pdk.capacitor_class("mim").capacitor(w=p, l=p)
    netlist.add("C1", part, a="ca", b="cb")


def _pinned(layout: Layout, rows: NativeRows, contacts: dict[str, str]) -> None:
    """`layout`'s pins of the nets that `contacts` give, by its rows'
    contacts, each a copy of the contact's pin."""
    for contact, net in contacts.items():
        pin = rows.pins[contact]
        layout.add(pin.layer, pin.rect, net)
        layout.pin(net, pin.layer, pin.rect)


def _instance(layout: Layout, name: str) -> Instance:
    """`layout`'s instance `name`."""
    (instance,) = (i for i in layout.cell.instances if i.name == name)
    return instance


class SubcellTest(unittest.TestCase):
    def test_a_row_of_cells_holds_a_subcell_through_finish(self) -> None:
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=name):
                chain = _Chain(pdk_lib.load(name), areas=True)
                layout, _ = chain.placer()
                # A subcell is a member of a statement of fill exclusion, as
                # a block is: the areas that the blocks that it places state,
                # where they stand, here X1's box.
                layout.exclude_fill("first", "X2", why="the units' areas")
                # The block leaves m3 open, as X1, which the subcell places,
                # and X2 do: no block of it fills m3.
                layout.leave_open("m3", why="the units leave it open")
                chain.joined(layout)
                # The subcell states X1's area, its box where the subcell
                # stands it, or the statement would be refused for it; on
                # gf180mcuD, whose exclusion keeps 20 um between areas, the
                # box over X1's and X2's is drawn, and on sky130A, which
                # keeps none, neither needs one beside its own.
                x1, x2 = (
                    next(i for i in layout._assembled().instances if i.name == n).bbox
                    for n in ("X1", "X2")
                )
                # X1 is all that the subcell's cell holds but its pins.
                self.assertEqual(x1, _instance(layout, "first").bbox)
                areas, problems = layout._excluded_areas()
                self.assertEqual(problems, [])
                self.assertEqual(
                    [a for _, a in areas],
                    [Rect.bounding([x1, x2])] if name == "gf180mcuD" else [],
                )
                cell = layout.finish()
                # The subcell stays placed, its cell marked a subcell, named
                # after its block and its def.
                placed = _instance(layout, "first").cell
                self.assertTrue(placed.subcell)
                self.assertEqual(placed.name, f"{chain.block.name}/first")
                # Its shapes are on the block's own nets, and X1, which it
                # places, keeps its own path in the block's flat shapes.
                nets = {s.net for s in layout.flat_shapes()}
                self.assertLessEqual({"a", "mid", "b"}, nets)
                self.assertFalse(any(n.startswith("first/") for n in nets))
                # No file holds it yet.
                with tempfile.TemporaryDirectory() as directory:
                    at = Path(directory)
                    outputs = generate.Outputs(
                        *(str(at / n) for n in ("g.gds", "c", "d", "s", "k"))
                    )
                    with self.assertRaisesRegex(LayoutError, "the subcell first"):
                        generate.write(layout, outputs)
                self.assertTrue(cell.frozen)

    def test_the_rows_placed_again_place_the_subcell_again(self) -> None:
        # The gap between the two rows widened by 2 um, as a lowering widens
        # one: the subcell's row moves up with it, the subcell in it.
        chain = _Chain(pdk_lib.load("sky130A"))
        layout, rows = chain.placer()
        upper, lower = rows.rows[0], rows.rows[1]
        gap = upper.envelope.y0 - lower.envelope.y1
        before = _instance(layout, "first").transform
        moved = layout._widened([gap + 2000])
        after = _instance(layout, "first").transform
        self.assertEqual(after.y - before.y, moved.rows[0].offset - upper.offset)
        self.assertGreater(after.y, before.y)
        chain.joined(layout)
        layout.finish()

    def test_a_join_that_the_block_misses_fails_at_the_block(self) -> None:
        # mid's pieces, the subcell's pin and X2's, unjoined, though each
        # holds a pin of the block's: its connectivity is strict.
        chain = _Chain(pdk_lib.load("sky130A"))
        layout, rows = chain.placer()
        chain.joined(layout, join=False)
        pin = rows.pins["sub.first.mid"]
        layout.add(pin.layer, pin.rect, "mid")
        layout.pin("mid", pin.layer, pin.rect)
        with self.assertRaisesRegex(LayoutError, "mid is in 2 unconnected pieces"):
            layout.finish()

    def test_a_piece_of_a_port_that_reaches_no_pin_fails_in_the_subcell(self) -> None:
        # A piece of a apart from X1's, which no pin of the subcell's is on:
        # an open in the subcell's own drawing.
        chain = _Chain(pdk_lib.load("sky130A"))
        drawing = chain.drawing(extra=Rect(3000, 1400, 4000, 1800))
        with self.assertRaisesRegex(LayoutError, "a is in 2 unconnected pieces"):
            drawing.finish()

    def test_pieces_of_a_port_each_pinned_pass_in_the_subcell(self) -> None:
        # The same piece, pinned: each piece of a reaches a pin of it, which
        # the placer joins; the subcell's drawing finishes.
        chain = _Chain(pdk_lib.load("sky130A"))
        drawing = chain.drawing(extra=Rect(3000, 1400, 4000, 1800), pinned=True)
        cell = drawing.finish()
        self.assertEqual(sorted(p.net for p in cell.pins), ["a", "a", "mid"])

    def test_a_subcells_drawing_places_what_its_part_owns_alone(self) -> None:
        # X2 placed by the drawing of `first`, whose part owns X1 alone.
        chain = _Chain(pdk_lib.load("sky130A"))
        drawing = Layout(chain.block, chain.pdk, chain.children, part=chain.part)
        drawing.place_rows(native.instances("X1 X2", name="one"))
        with self.assertRaisesRegex(
            LayoutError,
            r"instance X2 is placed, but the part of the subcell \S+/first doesn't "
            "own it",
        ):
            drawing.finish()

    def test_an_instance_placed_by_the_block_and_by_a_subcell_is_refused(
        self,
    ) -> None:
        # X1, which the subcell places, placed by the block too.
        chain = _Chain(pdk_lib.load("sky130A"))
        layout, _ = chain.placer()
        chain.joined(layout)
        layout.cell.place("X1", _instance(layout, "X2").cell)
        with self.assertRaisesRegex(
            LayoutError,
            "instance X1 is placed both by the cell and by the subcell first",
        ):
            layout.finish()

    def test_no_file_holds_a_subcells_drawing_or_its_cell(self) -> None:
        # The subcell's own drawing, finished, and the block's cell that
        # holds the subcell placed: neither is written.
        pdk = pdk_lib.load("sky130A")
        chain = _Chain(pdk)
        drawing = chain.drawing()
        drawing.finish()
        layout, _ = chain.placer()
        chain.joined(layout)
        cell = layout.finish()
        # The cut is marked as its drawing makes it, and its Library, which
        # its placer reads, is made.
        self.assertTrue(drawing.cell.subcell)
        self.assertEqual(drawing.cell.library(pdk.name).top, drawing.cell.name)
        with tempfile.TemporaryDirectory() as directory:
            at = Path(directory)
            outputs = generate.Outputs(
                *(str(at / n) for n in ("g.gds", "c", "d", "s", "k"))
            )
            with self.assertRaisesRegex(LayoutError, "a subcell's own drawing"):
                generate.write(drawing, outputs)
            for written in (drawing.cell, cell):
                with self.assertRaisesRegex(
                    ValueError, r"the subcell's cell \S+/first"
                ):
                    gds.write(written, Tech(pdk), at / "g.gds")
            self.assertFalse((at / "g.gds").exists())
        # Nor does a golden drawing hold the block's cell while it places
        # the cut, though the cut's own drawing is drawn as any cell is.
        with self.assertRaisesRegex(ValueError, "it places the subcell first"):
            golden.cell_drawing(cell, layout.drawn, "")
        self.assertTrue(golden.cell_drawing(drawing.cell, drawing.drawn, "").cells)

    def test_the_drawing_keeps_the_ports_of_its_part_as_given(self) -> None:
        # The caller's part changed after the drawing took it: the
        # drawing's ports and its lowering's exports are the part's as
        # given.
        chain = _Chain(pdk_lib.load("sky130A"))
        part = part_pb2.Part()
        part.CopyFrom(chain.part)
        drawing = Layout(chain.block, chain.pdk, chain.children, part=part)
        snapshot = drawing.snapshot()
        part.ports.append("b")
        self.assertEqual(snapshot.ports, ("a", "mid"))
        request = lowered.request_of(snapshot, Graph(nodes=(), segments=()), {})
        self.assertEqual([p.name for p in request.circuit.module.ports], ["a", "mid"])
        self.assertEqual(drawing.snapshot().ports, ("a", "mid"))
        with self.assertRaisesRegex(LayoutError, "has no port 'b'"):
            drawing.pin("b", "m2", Rect(0, 0, 400, 400))

    def test_a_subcells_drawing_finishes_by_no_edges(self) -> None:
        # Port a joins the block at its top edge, and the subcell's drawing
        # abuts at its top, where its pin of a stands. Its checks of the
        # abutting edge and G13's finishing read no edges (`Layout.edges`),
        # so that pin is crowded there, as a subcell's pins stand at no edge
        # of the block's.
        chain = _Chain(pdk_lib.load("gf180mcuD"), edged=True)
        drawing = chain.drawing()
        drawing.abut("top")
        with (
            mock.patch.object(
                abutment, "edge_shapes", wraps=abutment.edge_shapes
            ) as edge_shapes,
            self.assertRaisesRegex(
                LayoutError,
                r"um, a is 0 um from the cell's top edge, where the cell abuts",
            ),
        ):
            drawing.finish()
        self.assertEqual(len(edge_shapes.call_args_list), 2)
        for call in edge_shapes.call_args_list:
            self.assertEqual(dict(call.args[2]), {})

    def test_the_fill_checks_see_a_block_inside_a_subcell(self) -> None:
        # The units have fill of their own on m3. The block's strip of m2
        # over X1, which the subcell places, and over X2 is allowed, as
        # both leave m2 open; a shape of m3 over X1 is over its fill, and
        # m3 left open by the block is over it too, each refusal naming
        # X1, though the subcell places it.
        pdk = pdk_lib.load("sky130A")
        chain = _Chain(pdk, open_layers=("m1", "m2", "m4"))
        layout, rows = chain.placer()
        chain.joined(layout)
        layout.leave_open("m3", why="a parent routes over it")
        x1 = _instance(layout, "first").bbox
        layout.add("m3", Rect(x1.x0 + 600, x1.y0 + 600, x1.x0 + 1400, x1.y1 - 600), "a")
        with self.assertRaises(LayoutError) as raised:
            layout.finish()
        text = str(raised.exception)
        self.assertRegex(text, r"is over X1 \(unit_\w+\), whose own fill is on m3")
        self.assertRegex(text, r"but X1 \(unit_\w+\) has its own fill on m3")
        self.assertNotIn("first (", text)


class FillReachTest(unittest.TestCase):
    def test_an_area_reaching_a_blocks_fill_in_a_subcell_names_the_block(
        self,
    ) -> None:
        # X2, 6 um wide, in the subcell `half`, and C1, the block's own, 12
        # um wide, below it, stated together: their area is the box over
        # C1's drawing and X2's area, which reaches X2's corner below and
        # left of its area, beyond its strips, where its own fill may stand.
        # The refusal names X2, though the subcell places it.
        pdk = pdk_lib.load("gf180mcuD")
        block = beside(units.um(12), pdk)
        children = child_cells.drawn(block, pdk, [capacitor_layout])
        part = part_pb2.Part(name="half", instances=["X2"], ports=["top", "bottom"])
        drawing = Layout(block, pdk, children, part=part)
        rows = drawing.place_rows(native.instances("X2", name="row"))
        _pinned(drawing, rows, {"row.X2.top": "top", "row.X2.bottom": "bottom"})
        cells = drawing.finish().library(pdk.name)
        subcell = placement_pb2.Subcell(part=part, cells=cells)
        layout = Layout(block, pdk, children, subcells=[subcell])
        rows = layout.place_rows(native.instances("half", name="upper"))
        _pinned(layout, rows, {"upper.half.top": "top", "upper.half.bottom": "bottom"})
        c1 = layout.capacitor("C1")
        x2 = next(i for i in layout._assembled().instances if i.name == "X2").bbox
        box = c1.bbox
        c1.move(-(box.x0 + box.x1) // 2, x2.y0 - 2000 - box.y1)
        for terminal in ("a", "b"):
            shape = c1.terminal("C1", terminal)
            layout.pin(shape.net, shape.layer, shape.rect)
        layout.exclude_fill("C1", "half", why="their areas are near")
        with self.assertRaises(LayoutError) as raised:
            layout.finish()
        text = str(raised.exception)
        self.assertRegex(text, r"reaches into X2 \(capacitor_\w+\) where its own fill")
        self.assertNotIn("reaches into half", text)


class DummySwitchAcrossACutTest(unittest.TestCase):
    """switch_case.py's switch, M1 from a to y and MD1, its dummy switch on
    y, the dummy drawn by a subcell, `dummy`, in its own row, and the switch
    by the block's own row below it."""

    def layout(self) -> Layout:
        pdk = pdk_lib.load("sky130A")
        block = switch_case.switch(pdk)
        part = part_pb2.Part(name="dummy", devices=["MD1"], ports=["clkb", "vss", "y"])
        drawing = Layout(block, pdk, part=part)
        drawing.place_rows(row("MD1", name="dummy", sd="down"), tap("vss", name="vss"))
        # The subcell's cell as its rows drew it, which this test of its
        # placer's checks needs, and not its own finish.
        drawing.cell.freeze()
        subcell = placement_pb2.Subcell(part=part, cells=drawing.cell.library(pdk.name))
        layout = Layout(block, pdk, subcells=[subcell])
        layout.place_rows(
            native.instances("dummy", name="sub"),
            row("M1", name="switch", sd="up"),
            tap("vss", name="vss"),
        )
        return layout

    def test_the_dummy_switches_check_reads_across_the_cut(self) -> None:
        # MD1's finger stands in the subcell, apart from M1's: the check
        # finds both, so it refuses the dummy for standing apart, and not
        # for being missing from the cell.
        with self.assertRaises(LayoutError) as raised:
            self.layout().finish()
        text = str(raised.exception)
        self.assertRegex(
            text,
            r"MD1, the dummy switch of M1 on y: its finger at .* is beside no "
            r"finger of M1",
        )
        self.assertNotIn("no fingers in the cell", text)

    def test_the_rows_named_are_the_cells_own(self) -> None:
        # A channel in the subcell's row stands in no row of the block's,
        # as the intervening rows' check names it; M1's is in its own.
        layout = self.layout()
        rows = layout.native_rows
        assert rows is not None
        found = {r.declaration.name: r.active for r in rows.rows}
        self.assertEqual(layout._row_of(found["sub"]), "")
        self.assertEqual(layout._row_of(found["switch"]), "switch")

    def test_a_subcells_drawing_draws_what_its_part_owns_alone(self) -> None:
        # M1 drawn in the subcell's drawing, whose part owns MD1 alone.
        pdk = pdk_lib.load("sky130A")
        part = part_pb2.Part(name="dummy", devices=["MD1"], ports=["clkb", "vss", "y"])
        drawing = Layout(switch_case.switch(pdk), pdk, part=part)
        drawing.place_rows(
            row("MD1", name="dummy", sd="down"),
            row("M1", name="switch", sd="up"),
            tap("vss", name="vss"),
        )
        with self.assertRaisesRegex(
            LayoutError,
            r"M1 is drawn, but the part of the subcell \S+/dummy doesn't own it",
        ):
            drawing.finish()

    def test_the_native_rows_techniques_leave_the_subcell_out(self) -> None:
        # MD1, which the subcell draws, is counted as drawn; and its row,
        # beside the block's own, is no row of the block's for the checks
        # of its rows' dummies, shared diffusion and butting, which the
        # subcell's own drawing holds.
        with self.assertRaises(LayoutError) as raised:
            self.layout().finish()
        text = str(raised.exception)
        self.assertNotIn("MD1 has", text)
        for words in ("dummies", "at its left end", "at its right end", "butt"):
            self.assertNotIn(words, text)


if __name__ == "__main__":
    unittest.main()
