"""A layout holds a subcell of its block's stick diagram through `finish`
(stick_format.md, "Subcells"): a row of cells places the cell that the
subcell's own drawing drew (`Layout(..., part=...)`), transparent, its nets
the block's own and the blocks that it places at their own paths; the rows
placed again place it again; the block's connectivity is strict, where a
subcell's own drawing takes a port's net in pieces each of which reaches a
pin of it; the fill's checks see the blocks that a subcell places; the
dummy switches' check reads across its cut, and the techniques of the
cell's own native rows leave it out; and no file holds it, as its placer
flattens it, level by level, where a subcell places a subcell.

The block is a chain of two units, X1 from a to mid and X2 from mid to b,
each a cell drawn by hand: its port p's pin at its top and q's at its
bottom, on m2. The subcell `first` owns X1, so a and mid cross its cut; its
placer places it above X2, and joins mid by a strip of m2 between the two
facing pins. A unit holds no device, so a piece of metal reaches a
terminal at a pin alone: mid is a port of the chain too, which its placer
pins on X2's pin."""

from __future__ import annotations

import copy
import dataclasses
import itertools
import random
import re
import sys
import tempfile
import unittest
from collections.abc import Callable, Iterable, Sequence
from pathlib import Path
from typing import cast
from unittest import mock

from ledare import units, units_pb2
from ledare.circuit import circuit_pb2
from ledare.layout import (
    _core,
    abutment,
    cell_pb2,
    child_cells,
    gds,
    generate,
    relaxed_rules,
    switch_case,
)
from ledare.layout import fingers as fingers_lib
from ledare.layout import layout as layout_lib
from ledare.layout import subcells as subcells_lib
from ledare.layout.cell import (
    AllowUnrelatedStatement,
    Cell,
    EndPadOutcome,
    G13Line,
    G13Outcome,
    GapsAlikeStatement,
    GuardRingStatement,
    Instance,
    NamedCut,
    NoMatchedEnclosuresStatement,
    OpenLayersStatement,
    PartialSameMetalStatement,
    Pin,
    RelaxationStatement,
    RowGroupRecord,
    Shape,
    SingleCutsStatement,
    SubcellScope,
    TapRowRecord,
    TransistorRowRecord,
    TurnedDeviceRecord,
    from_library,
)
from ledare.layout.child_cells import ChildCell, ChildCells
from ledare.layout.devices import primitives
from ledare.layout.errors import LayoutError
from ledare.layout.geometry import Rect, Transform
from ledare.layout.golden import golden
from ledare.layout.layout import Layout, NativeRows, least_spaces, no_end_pads
from ledare.layout.model import part_pb2
from ledare.layout.routing import lowered
from ledare.layout.routing.graph import Graph
from ledare.layout.rows import placement_pb2
from ledare.layout.rows.declarations_pb2 import DeclaredRow
from ledare.layout.stick.cases import case_drawing, fixture_goldens, script_rows
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.procedural.testing import schematic_script
from ledare.schematic.schematic import (
    Block,
    Generator,
    Netlist,
    inout,
    out,
)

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


def _rows(layout: Layout, *rows: DeclaredRow) -> NativeRows:
    """`rows`, rows of cells of the block's instances and its subcells'
    parts, placed on `layout` as the drawing step places a diagram's rows'
    declarations (`Layout.place_declarations`), given as their message:
    the test draws its subcells itself, which a diagram names only by its
    own."""
    return layout.place_declarations(case_drawing.declarations(*rows))


def _add(layout: Layout, layer: str, rect: Rect, net: str = "") -> None:
    """`rect` on `layer` of `net` written into `layout`'s cell, as a block
    draws a shape of its own."""
    layout.cell.add(layer, rect, net, cell_pb2.Shape.BLOCK)


def _pin(layout: Layout, net: str, layer: str, rect: Rect) -> None:
    """Port `net`'s pin on `rect` of `layer`, written into `layout`'s
    cell."""
    layout.cell.pin(net, layer, rect)


def _via(
    layout: Layout, net: str, x: int, y: int, *, cuts: int = 1, along: str = "x"
) -> None:
    """A via of `net` from m1 to m2 at (x, y), `cuts` cuts in a row along
    `along`, written into `layout`'s cell as its routing's, as direct
    drawing drew one (`primitives.via`, `row_regions`)."""
    tech = layout.tech
    regions = primitives.row_regions(tech, "m1", "m2", cuts, along)
    for shape in primitives.via(tech, "m1", "m2", x, y, net, regions=regions):
        layout.cell.add(shape.layer, shape.rect, shape.net, cell_pb2.Shape.GENERATED)


class _Chain:
    """The chain on `pdk`, its units leaving `open_layers` open, each
    stating its box fill-sensitive where `areas`, its port a joined at its
    top edge where `edged`, the subcell passing X1's pins
    (`Layout.pass_pin`) where `passed`, and pinning a again as its own
    where it passes X1's pin of a, where `doubled`."""

    def __init__(
        self,
        pdk: pdk_lib.Pdk,
        open_layers: Sequence[str] = ("m1", "m2", "m3", "m4"),
        areas: bool = False,
        edged: bool = False,
        passed: bool = False,
        doubled: bool = False,
    ) -> None:
        self.pdk = pdk
        self.passed = passed
        self.doubled = doubled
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
        rows = _rows(layout, case_drawing.instances("one", "X1"))
        for port, net in (("p", "a"), ("q", "mid")):
            pin = rows.pins[f"one.X1.{port}"]
            if self.passed:
                layout.pass_pin("X1", rows.contact(f"one.X1.{port}"), net)
                if self.doubled and net == "a":
                    _pin(layout, net, pin.layer, pin.rect)
                continue
            _add(layout, pin.layer, pin.rect, net)
            _pin(layout, net, pin.layer, pin.rect)
        if extra is not None:
            _add(layout, "m2", extra, "a")
            if pinned:
                _pin(layout, "a", "m2", extra)
        return layout

    def subcell(self, cut: Rect | None = None) -> placement_pb2.Subcell:
        """The subcell: its part, and the cells that its drawing drew, with
        a via1 of a's at `cut` and m1 under it, where given."""
        drawing = self.drawing()
        if cut is not None:
            _add(drawing, "via1", cut, "a")
            _add(drawing, "m1", cut.grown(100), "a")
        cell = drawing.finish()
        return placement_pb2.Subcell(part=self.part, cells=cell.library(self.pdk.name))

    def placer(self, cut: Rect | None = None) -> tuple[Layout, NativeRows]:
        """The block's own layout: the subcell, its cut at `cut` where given,
        above X2, each in a row of cells, and the rows that it placed."""
        layout = Layout(
            self.block, self.pdk, self.children, subcells=[self.subcell(cut)]
        )
        rows = _rows(
            layout,
            case_drawing.instances("sub", "first"),
            case_drawing.instances("stages", "X2"),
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
            _add(layout, pin.layer, pin.rect, net)
            _pin(layout, net, pin.layer, pin.rect)
        if join:
            upper, lower = (
                rows.pins["sub.first.mid"].rect,
                rows.pins["stages.X2.p"].rect,
            )
            x0, x1 = max(upper.x0, lower.x0), min(upper.x1, lower.x1)
            _add(layout, "m2", Rect(x0, lower.y0, x1, upper.y1), "mid")


@schematic_script(parameters=units_pb2.Length)
def capacitor(p: units_pb2.Length, pdk: pdk_lib.Pdk) -> str:
    """A MIM capacitor `p` wide and long."""
    del pdk
    side = units.length_nm(p)
    return f"""
        ports([inout("top"), inout("bottom")])
        capacitor("C", "mim", a = "top", b = "bottom", w = {side}, l = {side})
    """


class _CapacitorRow:
    """`capacitor`'s layout, FillReachTest's child: the capacitor a
    capacitor row placed from a procedural layout of the row alone, as the
    drawing step's script mode places it (`script_rows.rows`), with its
    terminals' pins, stated fill-sensitive, its cell's edges 4 um left of it
    and below it, by strips of its bottom plate written into the cell,
    gf180mcuD's diffusion fill's ring, the least of its rings
    (fill/fill_exclusion_test.py's); finished. A drawer of the cells that
    `child_cells.drawn` gives a parent (`child_cells.Drawer`)."""

    @property
    def name(self) -> str:
        return "capacitor_row"

    @property
    def schematic(self) -> Generator[units_pb2.Length]:
        return capacitor

    def __call__(
        self,
        parameters: units_pb2.Length,
        pdk: pdk_lib.Pdk,
        children: ChildCells | None = None,
    ) -> Cell:
        return self._layout(parameters, pdk, children).cell

    def draw(
        self,
        parameters: units_pb2.Length,
        pdk: pdk_lib.Pdk,
        children: ChildCells | None = None,
    ) -> child_cells.Drawing:
        """Never called: the fake draws its cell alone (`__call__`), with the
        Python `Layout`'s own API, as the tests' own fixtures write their
        shapes (proposals/layout_in_rust.md, Decided 5), until step 17."""
        raise NotImplementedError("a fake drawer draws its cell alone")

    def _layout(
        self,
        parameters: units_pb2.Length,
        pdk: pdk_lib.Pdk,
        children: ChildCells | None = None,
    ) -> Layout:
        layout = Layout(capacitor(parameters, pdk), pdk, children)
        script = (
            "def layout():\n"
            '    place_rows([capacitors("c", "C", contacts = "right")])\n'
        )
        native = script_rows.rows(layout, "capacitor.stk.star", text=script)
        (row,) = native.rows
        for terminal in ("a", "b"):
            contact = row.terminal("C", terminal)
            assert contact is not None
            shape = contact.shape
            _pin(layout, shape.net, shape.layer, shape.rect)
        plate = row.terminal("C", "b")
        assert plate is not None
        box = Rect.bounding(
            s.rect for s, owner in native.owners.items() if owner == "c"
        )
        rect, net, layer = plate.shape.rect, plate.shape.net, plate.shape.layer
        x, y = rect.x0 + 300, rect.y0 + 300
        _add(layout, layer, Rect(box.x0 - 4000, rect.y0, x, y), net)
        _add(layout, layer, Rect(rect.x0, box.y0 - 4000, x, y), net)
        layout.exclude_fill("C", why="its parasitics would change")
        layout.finish()
        return layout


@schematic_script(
    parameters=units_pb2.Length,
    children={"cap": lambda _p, pdk: capacitor(units.um(6), pdk)},
)
def beside(p: units_pb2.Length, pdk: pdk_lib.Pdk) -> str:
    """The capacitor 6 um wide as X2, and a MIM capacitor C1 `p` wide and
    long, of the block's own."""
    del pdk
    side = units.length_nm(p)
    return f"""
        ports([inout("top"), inout("bottom"), inout("ca"), inout("cb")])
        instance("X2", child("cap"), top = "top", bottom = "bottom")
        capacitor("C1", "mim", a = "ca", b = "cb", w = {side}, l = {side})
    """


def _pinned(layout: Layout, rows: NativeRows, contacts: dict[str, str]) -> None:
    """`layout`'s pins of the nets that `contacts` give, by its rows'
    contacts, each a copy of the contact's pin."""
    for contact, net in contacts.items():
        pin = rows.pins[contact]
        _add(layout, pin.layer, pin.rect, net)
        _pin(layout, net, pin.layer, pin.rect)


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
                subcell = _instance(layout, "first").cell
                self.assertTrue(subcell.subcell)
                self.assertEqual(subcell.name, f"{chain.block.name}/first")
                cell = layout.finish()
                # Held through the checks, the subcell is flattened at their
                # end: X1, which it placed, is the block's own, where the
                # subcell stood it; its pins are no pins of the block's; and
                # its scope records where it stood.
                instances = {i.name: i for i in cell.instances}
                self.assertEqual(sorted(instances), ["X1", "X2"])
                self.assertEqual(instances["X1"].bbox, x1)
                self.assertEqual(sorted(p.net for p in cell.pins), ["a", "b", "mid"])
                (scope,) = cell.subcells
                self.assertEqual(scope.path, "first")
                self.assertEqual(scope.box, subcell.bbox)
                self.assertNotIn(subcell.name, cell.cells())
                # Its shapes are on the block's own nets, and X1 keeps its
                # own path in the block's flat shapes.
                nets = {s.net for s in layout.flat_shapes()}
                self.assertLessEqual({"a", "mid", "b"}, nets)
                self.assertFalse(any(n.startswith("first/") for n in nets))
                # The exclusion that the statement drew over the subcell's
                # area and X2's stands over X1's after the flatten.
                exclusion = pdk_lib.load(name).descriptor.layout.fill_exclusion
                if exclusion:
                    drawn = [s.rect for s in cell.shapes if s.layer == exclusion]
                    self.assertTrue(any(r.contains(x1) for r in drawn), drawn)
                # Its files are written, one cell of the block's and the
                # blocks that it places.
                with tempfile.TemporaryDirectory() as directory:
                    at = Path(directory)
                    outputs = generate.Outputs(
                        *(str(at / n) for n in ("g.gds", "c", "d", "s", "k"))
                    )
                    generate.write(layout, outputs)
                    library = cell_pb2.Library.FromString((at / "c").read_bytes())
                    self.assertEqual(
                        sorted(c.name for c in library.cells),
                        sorted({chain.block.name, instances["X1"].cell.name}),
                    )
                self.assertTrue(cell.frozen)

    def test_a_subcell_inside_a_subcell_is_held_and_flattened_level_by_level(
        self,
    ) -> None:
        # `outer`, a subcell of level 1, places `first`, of level 2, above
        # X2, and joins mid, as the block's own layout does in `placer`; its
        # part owns X1 through `first`, and X2. Its own drawing holds `first`
        # through its checks, transparent, and flattens it, its scope
        # `first`; the block places `outer` alone and flattens it in turn, so
        # that `first`'s scope is `outer/first`, its transform composed with
        # `outer`'s, X1 and X2 the block's own at their own paths, and the
        # block's cell one cell with no subcell's.
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=name):
                chain = _Chain(pdk_lib.load(name))
                part = part_pb2.Part(
                    name="outer",
                    instances=["X1", "X2"],
                    subcells=["first"],
                    ports=["a", "b", "mid"],
                )
                drawing = Layout(
                    chain.block,
                    chain.pdk,
                    chain.children,
                    subcells=[chain.subcell()],
                    part=part,
                )
                _rows(
                    drawing,
                    case_drawing.instances("sub", "first"),
                    case_drawing.instances("stages", "X2"),
                )
                chain.joined(drawing)
                inner = _instance(drawing, "first").transform
                held = drawing.finish()
                self.assertEqual(sorted(i.name for i in held.instances), ["X1", "X2"])
                self.assertEqual([s.path for s in held.subcells], ["first"])
                self.assertEqual(held.subcells[0].transform, inner)
                outer = placement_pb2.Subcell(
                    part=part, cells=held.library(chain.pdk.name)
                )
                layout = Layout(
                    chain.block, chain.pdk, chain.children, subcells=[outer]
                )
                rows = _rows(layout, case_drawing.instances("top", "outer"))
                _pinned(
                    layout,
                    rows,
                    {"top.outer.a": "a", "top.outer.mid": "mid", "top.outer.b": "b"},
                )
                placed = _instance(layout, "outer")
                self.assertTrue(placed.cell.subcell)
                self.assertEqual(placed.cell.name, f"{chain.block.name}/outer")
                # The rows read `outer`'s cell transparent, `first`'s shapes
                # among it: X1 and X2 at their own paths, of the block's nets.
                nets = {s.net for s in layout.flat_shapes()}
                self.assertLessEqual({"a", "mid", "b"}, nets)
                self.assertFalse(
                    any(n.startswith(("outer/", "first/")) for n in nets), nets
                )
                cell = layout.finish()
                instances = {i.name: i for i in cell.instances}
                self.assertEqual(sorted(instances), ["X1", "X2"])
                x1 = next(i for i in held.instances if i.name == "X1")
                self.assertEqual(
                    instances["X1"].transform,
                    x1.transform.then(placed.transform),
                )
                scopes = {s.path: s for s in cell.subcells}
                self.assertEqual(sorted(scopes), ["outer", "outer/first"])
                self.assertEqual(
                    scopes["outer/first"].transform, inner.then(placed.transform)
                )
                self.assertEqual(
                    {s.scope for s in cell.shapes} - {""}, {"outer", "outer/first"}
                )
                self.assertNotIn(placed.cell.name, cell.cells())
                self.assertEqual(sorted(p.net for p in cell.pins), ["a", "b", "mid"])

    def test_a_nested_subcells_row_reserves_its_blocks_where_the_assembled_cell_has_them(
        self,
    ) -> None:
        # The unit made asymmetric, its box from (200, 200) to (3800, 1800) by
        # a longer piece of q, so that every turn stands it elsewhere: X1
        # turned 90 in `first`'s own drawing; `first`, its cell flattened,
        # mirrored and turned 180 in `outer`'s, beside X2, so that `outer`'s
        # cell places X1 mirrored at a quarter turn; and `outer`, X1 and X2
        # flattened into its cell, mirrored and turned 90 in the block's row.
        # The row's entries for the lowering (`object_cells`) are X1 and X2,
        # each at the box that the block's cell assembled with `outer` holds
        # it at, as `finish` reads the blocks inside a subcell (`_assembled`),
        # through every level's turn; and nothing of `outer`'s or `first`'s
        # own.
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=name):
                chain = _Chain(pdk_lib.load(name))
                (unit,) = chain.children
                (cell,) = unit.library.cells
                cell.geometry.shapes.add(
                    layer="m2",
                    net="q",
                    rect=cell_pb2.Rect(x0=200, y0=200, x1=3800, y1=600),
                )
                first = part_pb2.Part(
                    name="first", instances=["X1"], ports=["a", "mid"]
                )
                drawing = Layout(chain.block, chain.pdk, chain.children, part=first)
                rows = _rows(
                    drawing, case_drawing.instances("one", "X1", turned={"X1": 90})
                )
                _pinned(drawing, rows, {"one.X1.p": "a", "one.X1.q": "mid"})
                inner = placement_pb2.Subcell(
                    part=first, cells=drawing.finish().library(chain.pdk.name)
                )
                part = part_pb2.Part(
                    name="outer",
                    instances=["X1", "X2"],
                    subcells=["first"],
                    ports=["a", "b", "mid"],
                )
                drawing = Layout(
                    chain.block, chain.pdk, chain.children, subcells=[inner], part=part
                )
                rows = _rows(
                    drawing,
                    case_drawing.instances(
                        "sub", "first", mirrored=["first"], turned={"first": 180}
                    ),
                    case_drawing.instances("stages", "X2"),
                )
                _pinned(
                    drawing,
                    rows,
                    {
                        "sub.first.a": "a",
                        "sub.first.mid": "mid",
                        "stages.X2.p": "mid",
                        "stages.X2.q": "b",
                    },
                )
                outer = placement_pb2.Subcell(
                    part=part, cells=drawing.finish().library(chain.pdk.name)
                )
                (x1,) = (
                    p
                    for c in outer.cells.cells
                    if c.HasField("geometry")
                    for p in c.geometry.placements
                    if p.name == "X1"
                )
                self.assertEqual((x1.mirror, x1.rotation % 180), (True, 90), x1)
                layout = Layout(
                    chain.block, chain.pdk, chain.children, subcells=[outer]
                )
                rows = _rows(
                    layout,
                    case_drawing.instances(
                        "top", "outer", mirrored=["outer"], turned={"outer": 90}
                    ),
                )
                boxes = {i: r for i, r, _ in rows.object_cells["row.top"]}
                assembled = {i.name: i.bbox for i in layout._assembled().instances}
                self.assertEqual(sorted(boxes), ["X1", "X2"])
                self.assertEqual(boxes, {n: assembled[n] for n in ("X1", "X2")})
                for box in boxes.values():
                    self.assertEqual(sorted((box.width, box.height)), [1600, 3600], box)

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
        _add(layout, pin.layer, pin.rect, "mid")
        _pin(layout, "mid", pin.layer, pin.rect)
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
        _rows(drawing, case_drawing.instances("one", "X1", "X2"))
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
        # places the subcell's, unfinished: neither is written.
        pdk = pdk_lib.load("sky130A")
        chain = _Chain(pdk)
        drawing = chain.drawing()
        drawing.finish()
        layout, _ = chain.placer()
        chain.joined(layout)
        cell = layout.cell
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
            # The cut reloaded from its Library, as its placer reads it, is
            # marked still: the Library carries the mark.
            reloaded = from_library(drawing.cell.library(pdk.name))
            self.assertTrue(reloaded.subcell)
            for written in (drawing.cell, reloaded, cell):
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
        # Finished, the block's cell places the cut no longer, as its
        # `finish` flattens it last: a golden drawing holds it.
        finished = layout.finish()
        self.assertFalse(
            any(i.cell.subcell for _, c in finished.walk() for i in c.instances)
        )
        self.assertTrue(golden.cell_drawing(finished, layout.drawn, "").cells)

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

    def test_the_cells_finishing_takes_a_subcells_cuts_as_foreign(self) -> None:
        # The subcell's own via1 on a, where the subcell stands: G13's end
        # pads, both passes, read it as the subcell's, by the scope that it
        # carries, which no statement of the block's covers
        # (relaxed_rules.covers), the shapes around it carrying theirs, and
        # a cut of the block's own its own; that the block pads such a cut
        # where its statement would cover its own is the next test's.
        chain = _Chain(pdk_lib.load("gf180mcuD"))
        at = Rect(600, 1450, 860, 1710)
        layout, _ = chain.placer(cut=at)
        chain.joined(layout)
        placed = _instance(layout, "first").transform.rect(at)
        with mock.patch.object(
            relaxed_rules, "end_pads", wraps=relaxed_rules.end_pads
        ) as end_pads:
            layout.finish()
        self.assertEqual(len(end_pads.call_args_list), 2)
        for call in end_pads.call_args_list:
            cuts, shapes = call.args[1], call.args[2]
            for cut in cuts:
                self.assertEqual(cut.scope, "first" if cut.rect == placed else "")
            self.assertEqual({s.scope for s in shapes if s.rect == placed}, {"first"})
            self.assertIn("", {s.scope for s in shapes})

    def test_the_cells_finishing_pads_a_subcells_cut_its_statement_covers_not(
        self,
    ) -> None:
        # The subcell `first` draws a via of p, of two cuts, generated; the
        # block's m1 rail of p, 500 nm wide, lands on it 300 nm from its
        # end, and the block states that p's m1 keeps no end pads. The
        # statement covers the block's own cuts alone: its finishing pads
        # the rail's end at the subcell's cut, an outcome of its own, which
        # names no statement, as it pads it where it states none
        # (layout_test.py's test_g13_direct_via_end_pad_uses_existing_rail).
        pdk = pdk_lib.load("gf180mcuD")
        block = Netlist().build("rail_on_a_cut", [inout("p", no_connect=True)])
        part = part_pb2.Part(name="first", ports=["p"])
        drawing = Layout(block, pdk, part=part)
        _via(drawing, "p", 0, 0, cuts=2, along="x")
        (top_pad,) = [s for s in drawing.cell.shapes if s.layer == "m2"]
        _pin(drawing, "p", "m2", top_pad.rect)
        cells = drawing.finish().library(pdk.name)
        layout = Layout(
            block, pdk, subcells=[placement_pb2.Subcell(part=part, cells=cells)]
        )
        _rows(layout, case_drawing.instances("sub", "first"))
        at = _instance(layout, "first").transform
        cuts = [at.rect(s.rect) for s in drawing.cell.shapes if s.layer == "via1"]
        x, y = Rect.bounding(cuts).cx, Rect.bounding(cuts).cy
        _add(layout, "res_mk", Rect(x - 4000, y - 4000, x + 4000, y + 4000))
        _add(layout, "m1", Rect(x - 2700, y - 250, x + 300, y + 250), "p")
        _pin(layout, "p", "m1", Rect(x - 2700, y - 250, x - 2200, y + 250))
        layout.state(no_end_pads("p", layers="m1", why="measured load"))
        cell = layout.finish()
        theirs = [
            o for o in cell.end_pad_outcomes if o.metal == "m1" and o.cut.rect in cuts
        ]
        self.assertTrue(theirs)
        self.assertTrue(any(o.drawn for o in theirs), theirs)
        self.assertFalse(any(o.statement_why for o in theirs), theirs)
        # Each says its line's direction, as a flatten may meet the
        # subcell's own outcome of the cut there.
        self.assertTrue(all(o.along in ("x", "y") for o in theirs), theirs)

    def test_a_cut_that_two_drawings_draw_is_refused(self) -> None:
        # The subcell's own via1 on a, and the block's own via1 on a where
        # it stands: one cut, whose end pads, statements and count two
        # drawings would each claim. `finish` refuses it before G13's
        # finishing reads the cuts; one beside it is the block's alone.
        chain = _Chain(pdk_lib.load("gf180mcuD"))
        at = Rect(600, 1450, 860, 1710)
        layout, _ = chain.placer(cut=at)
        chain.joined(layout)
        placed = _instance(layout, "first").transform.rect(at)
        _add(layout, "via1", placed, "a")
        with (
            mock.patch.object(layout, "_relax") as relax,
            self.assertRaisesRegex(
                LayoutError,
                r"the cell's own and the subcell first's via1 cuts coincide at "
                + re.escape(str(placed)),
            ),
        ):
            layout.finish()
        relax.assert_not_called()

    def test_a_pair_that_a_subcell_keeps_at_the_least_space_is_its_own(
        self,
    ) -> None:
        # The subcell `first` draws m1 of p and of q 230 nm apart, m1's
        # least space on gf180mcuD, and states why. Its placer's check of
        # spaces leaves the pair to the subcell's drawing, which judged it:
        # the finished cell holds the subcell's finding alone, explained by
        # its reason, and none of the placer's that nothing explains.
        pdk = pdk_lib.load("gf180mcuD")
        block = Netlist().build(
            "close_pair", [inout("p", no_connect=True), inout("q", no_connect=True)]
        )
        part = part_pb2.Part(name="first", ports=["p", "q"])
        drawing = Layout(block, pdk, part=part)
        for net, x in (("p", 0), ("q", 230 + 230)):
            r = Rect(x, 0, x + 230, 3000)
            _add(drawing, "m1", r, net)
            _pin(drawing, net, "m1", r)
        drawing.state(least_spaces(("p", "q"), layers="m1", why="pinned pins"))
        cells = drawing.finish().library(pdk.name)
        layout = Layout(
            block, pdk, subcells=[placement_pb2.Subcell(part=part, cells=cells)]
        )
        rows = _rows(layout, case_drawing.instances("sub", "first"))
        # The block pins each net on m1 of its own that leads away from the
        # other, which stands no nearer to it than the subcell's.
        p, q = rows.pins["sub.first.p"].rect, rows.pins["sub.first.q"].rect
        self.assertLess(p.x1, q.x0)
        for net, r in (
            ("p", Rect(p.x0 - 1000, p.y0, p.x0, p.y1)),
            ("q", Rect(q.x1, q.y0, q.x1 + 1000, q.y1)),
        ):
            _add(layout, "m1", r, net)
            _pin(layout, net, "m1", r)
        cell = layout.finish()
        spaces = [line for line in cell.g13_lines if line.kind == "space"]
        self.assertTrue(spaces)
        self.assertEqual(
            {(line.statement, line.why, line.drawn_width_nm) for line in spaces},
            {(relaxed_rules.STATED_SPACES, "pinned pins", 230)},
        )

    def test_a_passed_pin_is_the_placed_cells_metal(self) -> None:
        # The block passes X2's pin of mid as its own (`Layout.pass_pin`, a
        # stick diagram's `pass_through`): a copy of the pin on mid, which
        # Ledare draws, of X2's drawing, and the block's pin of mid on it.
        chain = _Chain(pdk_lib.load("gf180mcuD"))
        layout, rows = chain.placer()
        contact = rows.contact("stages.X2.p")
        layout.pass_pin("X2", contact, "mid")
        pin = contact.shape
        (copy,) = [
            s for s in layout.cell.shapes if (s.layer, s.rect) == (pin.layer, pin.rect)
        ]
        self.assertEqual(
            (copy.net, copy.source, copy.scope), ("mid", cell_pb2.Shape.GENERATED, "X2")
        )
        self.assertIn(
            ("mid", pin.layer, pin.rect),
            {(p.net, p.layer, p.rect) for p in layout.cell.pins},
        )

    def test_a_pin_passed_on_keeps_the_drawing_that_drew_it(self) -> None:
        # The subcell passes X1's pin of a, and the block passes the
        # subcell's in turn: the rows' contact on it carries X1's drawing
        # from the subcell's pin (`NativeContact.scope`), and the block's
        # copy and its pin keep it, a block that the subcell places, which
        # the flatten places again at its own path, not the subcell's
        # (`Layout._drawer`).
        chain = _Chain(pdk_lib.load("gf180mcuD"), passed=True)
        layout, rows = chain.placer()
        contact = rows.contact("sub.first.a")
        self.assertEqual(contact.scope, "X1")
        layout.pass_pin("first", contact, "a")
        pin = contact.shape
        (copy,) = [
            s for s in layout.cell.shapes if (s.layer, s.rect) == (pin.layer, pin.rect)
        ]
        (passed,) = [p for p in layout.cell.pins if p.net == "a"]
        self.assertEqual(
            (copy.source, copy.scope, passed.rect, passed.scope),
            (cell_pb2.Shape.GENERATED, "X1", pin.rect, "X1"),
        )

    def test_coincident_pins_keep_their_own_drawings(self) -> None:
        # The subcell passes X1's pin of a and pins a again as its own on
        # the same metal: two pins of a, one X1's and one the subcell's,
        # which the rows give two contacts, each carrying its own pin's
        # drawing. The block passes both: one copy and pin X1's, the other
        # the subcell's, whatever their order, as no rectangle tells them
        # apart.
        chain = _Chain(pdk_lib.load("gf180mcuD"), passed=True, doubled=True)
        layout, rows = chain.placer()
        contacts = [rows.contact(f"sub.first.a.{k}") for k in (0, 1)]
        self.assertEqual(contacts[0].shape, contacts[1].shape)
        self.assertEqual([c.scope for c in contacts], ["X1", ""])
        for contact in reversed(contacts):
            layout.pass_pin("first", contact, "a")
        pin = contacts[0].shape
        self.assertEqual(
            [p.scope for p in layout.cell.pins if p.net == "a"], ["first", "X1"]
        )
        self.assertEqual(
            [
                s.scope
                for s in layout.cell.shapes
                if (s.layer, s.rect) == (pin.layer, pin.rect)
            ],
            ["first", "X1"],
        )

    def test_a_pin_that_a_block_passed_is_of_its_drawing_within_it(self) -> None:
        # A contact on X2's pin of p that carries a drawing of X2's own, a
        # subcell's, as a block that passed the pin carries it: the block's
        # copy and its pin are that drawing's, its path within X2's.
        chain = _Chain(pdk_lib.load("gf180mcuD"))
        layout, rows = chain.placer()
        contact = dataclasses.replace(rows.contact("stages.X2.p"), scope="first")
        layout.pass_pin("X2", contact, "mid")
        pin = contact.shape
        (copy,) = [
            s for s in layout.cell.shapes if (s.layer, s.rect) == (pin.layer, pin.rect)
        ]
        self.assertEqual(copy.scope, "X2/first")
        self.assertEqual(
            {p.scope for p in layout.cell.pins if p.net == "mid"}, {"X2/first"}
        )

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
        _add(
            layout, "m3", Rect(x1.x0 + 600, x1.y0 + 600, x1.x0 + 1400, x1.y1 - 600), "a"
        )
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
        # um wide, in a capacitor row 2 um below the subcell's, stated
        # together: their area is the box over C1's drawing and X2's area,
        # which reaches X2's corner below and beside its area, beyond its
        # strips, where its own fill may stand. The refusal names X2, though
        # the subcell places it.
        pdk = pdk_lib.load("gf180mcuD")
        block = beside(units.um(12), pdk)
        children = child_cells.drawn(block, pdk, [_CapacitorRow()])
        part = part_pb2.Part(name="half", instances=["X2"], ports=["top", "bottom"])
        drawing = Layout(block, pdk, children, part=part)
        rows = _rows(drawing, case_drawing.instances("row", "X2"))
        _pinned(drawing, rows, {"row.X2.top": "top", "row.X2.bottom": "bottom"})
        cells = drawing.finish().library(pdk.name)
        subcell = placement_pb2.Subcell(part=part, cells=cells)
        layout = Layout(block, pdk, children, subcells=[subcell])
        capacitor = DeclaredRow()
        capacitor.capacitors.name.str = "lower"
        capacitor.capacitors.names.append("C1")
        capacitor.capacitors.contacts.str = "right"
        rows = layout.place_declarations(
            case_drawing.declarations(
                case_drawing.instances("upper", "half"), capacitor, gaps=[2000]
            )
        )
        _pinned(layout, rows, {"upper.half.top": "top", "upper.half.bottom": "bottom"})
        for contact in rows.row("lower").contacts:
            shape = contact.shape
            _pin(layout, shape.net, shape.layer, shape.rect)
        layout.exclude_fill("C1", "half", why="their areas are near")
        with self.assertRaises(LayoutError) as raised:
            layout.finish()
        text = str(raised.exception)
        self.assertRegex(text, r"reaches into X2 \(capacitor_\w+\) where its own fill")
        self.assertNotIn("reaches into half", text)


# The orientations of a subcell under which its records are flattened: turned
# 180, and mirrored, each moved.
# A subcell's placements: turned 180, mirrored, and turned a quarter, as a
# child block's cell turns, mirrored or not.
_TURNS = (
    Transform(5000, 3000, 180, False),
    Transform(5000, 3000, 0, True),
    Transform(5000, 3000, 90, False),
    Transform(5000, 3000, 270, True),
)


def _records(cell: Cell, cut: Shape, via: Shape) -> None:
    """`cell`'s records of each kind, around `cut`, its cut on n, and `via`,
    a routing via's cut on n that a statement names."""
    line = Shape("m1", Rect(0, 0, 230, 2000), "n")
    cell.single_cuts = [
        SingleCutsStatement(("n",), "every one of its own"),
        SingleCutsStatement(("n",), "the via alone", ("via.A",)),
    ]
    cell.named_cuts = [NamedCut("via.A", via)]
    cell.no_end_pads = [RelaxationStatement(("n",), (), "no room")]
    cell.least_widths = [RelaxationStatement(("n",), ("m1",), "narrow")]
    cell.least_rows = [RelaxationStatement((), ("poly",), "least poly")]
    cell.g13_lines = [G13Line(line, 280, 230, "least_widths", "narrow")]
    cell.g13_outcomes = [G13Outcome(line, "no room")]
    cell.end_pad_outcomes = [EndPadOutcome(cut, "m1", False, "no room", along="x")]
    cell.no_matched_enclosures = [NoMatchedEnclosuresStatement(("M1",), "tight")]
    cell.allow_unrelated_conductors = [AllowUnrelatedStatement(("M1", "M2"), "fine")]
    cell.gaps_alike = [GapsAlikeStatement((("p", "n", 400),), "alike")]
    cell.transistor_rows = [
        TransistorRowRecord(
            Rect(0, 0, 1000, 500),
            (RowGroupRecord("M1", 2, False, True),),
            False,
            (),
            True,
            1,
            False,
            (),
        )
    ]
    cell.tap_rows = [TapRowRecord(Rect(0, 800, 1000, 1100), 1, 400)]
    cell.guard_rings = [
        GuardRingStatement(
            "ring",
            "vss",
            False,
            ("M1",),
            Rect(0, 800, 1000, 1100),
            Rect(0, -600, 1000, -300),
            Rect(-300, -600, 0, 1100),
            Rect(1000, -600, 1300, 1100),
        )
    ]


def _dummy(length_nm: int = 0) -> circuit_pb2.Device:
    """A dummy, as a cell's rows draw one, named `dummy1`, its gate
    `length_nm` long."""
    return circuit_pb2.Device(
        name="dummy1",
        mosfet=circuit_pb2.Mosfet(d="n", g="vss", s="n", b="vss", length_nm=length_nm),
    )


class FlattenTest(unittest.TestCase):
    """`subcells.flatten` of a subcell `first`, of every record, into a cell
    of its own records too, under each of `_TURNS`, each moved record
    carrying the drawing that made it."""

    def _flattened(
        self, turn: Transform, outcomes: Sequence[EndPadOutcome] = ()
    ) -> tuple[Cell, Cell, Cell]:
        """The placer's cell, flattened, the subcell's and the block that it
        placed; the placer's `outcomes`, at the subcell's cut where it
        stands, as its finishing judges one where its metal lands on it."""
        block = Cell("unit")
        block.add("m2", Rect(0, 0, 500, 500), "q")
        block.freeze()
        sub = Cell("top/first")
        cut = Shape("via1", Rect(100, 100, 360, 360), "n")
        via = Shape("via1", Rect(1100, 100, 1360, 360), "n")
        # Its own shapes, and one that a subcell that it flattened in turn,
        # `inner`, drew.
        sub.shapes = [
            cut,
            via,
            Shape("m1", Rect(0, 0, 2000, 460), "n"),
            Shape("m1", Rect(4000, 0, 4230, 2000), "n", scope="inner"),
        ]
        sub.place("X1", block).move(200, 0)
        sub.pin("n", "m1", Rect(0, 0, 2000, 460))
        # Of another size than the cell's own, so a dummy of its own.
        sub.dummy(_dummy(length_nm=500))
        sub.open_layers = [OpenLayersStatement(("m3",), "open")]
        sub.top_to_bottom = True
        sub.abutting = frozenset({"top"})
        _records(sub, cut, via)
        sub.subcells = [
            SubcellScope(
                "inner",
                Transform(10, 20),
                Rect(0, 0, 50, 50),
                single_cuts=(SingleCutsStatement(("n",), "the inner's"),),
            )
        ]
        sub.subcell = True
        sub.freeze()
        top = Cell("top")
        top.shapes = [Shape("via1", Rect(-900, 100, -640, 360), "n")]
        top.single_cuts = [SingleCutsStatement(("n",), "the block's own")]
        top.named_cuts = [NamedCut("via.A", top.shapes[0])]
        top.no_matched_enclosures = list(sub.no_matched_enclosures)
        top.dummy(_dummy())
        top.pin("n", "m1", Rect(-1000, 0, -500, 460))
        top.place("first", sub).transform = turn
        top.end_pad_outcomes = list(outcomes)
        module = circuit_pb2.Module()
        module.netlist.devices.add(name="M1")
        module.netlist.instances.add(name="X1")
        self.assertEqual(subcells_lib.flatten(top, module), ["first"])
        return top, sub, block

    def test_a_findings_line_keeps_its_drawing(self) -> None:
        # The subcell's G13 findings, at a line of its own and at its copy
        # of X1's pin on it, keep their drawings as its shapes do: its
        # own the subcell's path, the copy's X1's, a block that it places,
        # which stands at its own path in the cell, so that the sign-off
        # reports both (signoff/records/records.rs'
        # `record_g13_lines`).
        block = Cell("unit")
        block.add("m2", Rect(0, 0, 500, 500), "q")
        block.freeze()
        line = Shape("m3", Rect(0, 0, 280, 2000), "a")
        sub = Cell("top/first")
        sub.add(line.layer, line.rect, line.net)
        sub.g13_lines = [
            G13Line(line, 310, 280, "stated", "measured load"),
            G13Line(line.replace(scope="X1"), 310, 280),
        ]
        sub.place("X1", block)
        sub.subcell = True
        sub.freeze()
        top = Cell("top")
        top.place("first", sub)
        module = circuit_pb2.Module()
        module.netlist.instances.add(name="X1")
        subcells_lib.flatten(top, module)
        self.assertEqual([f.line.scope for f in top.g13_lines], ["first", "X1"])

    def test_a_pin_that_the_subcell_passed_keeps_its_blocks_path(self) -> None:
        # The subcell's copy of its block X1's pin (`Layout.pass_pin`) is
        # X1's metal, scope X1; X1 stands at its own path in the cell, as
        # the flatten places it again, and so does the copy, where the
        # subcell's own shapes take its path; turned as the subcell stands,
        # a quarter among them, the copy still on X1's metal.
        for turn in _TURNS:
            with self.subTest(turn=turn):
                block = Cell("unit")
                block.add("m2", Rect(0, 0, 500, 500), "q")
                block.freeze()
                sub = Cell("top/first")
                sub.add(
                    "m2",
                    Rect(0, 0, 500, 500),
                    "q",
                    cell_pb2.Shape.GENERATED,
                    scope="X1",
                )
                sub.add("m1", Rect(0, 0, 2000, 460), "n")
                sub.place("X1", block)
                sub.subcell = True
                sub.freeze()
                top = Cell("top")
                top.place("first", sub).transform = turn
                module = circuit_pb2.Module()
                module.netlist.instances.add(name="X1")
                subcells_lib.flatten(top, module)
                self.assertEqual(
                    sorted((s.layer, s.scope) for s in top.shapes),
                    [("m1", "first"), ("m2", "X1")],
                )
                (x1,) = top.instances
                (copy,) = [s for s in top.shapes if s.layer == "m2"]
                self.assertEqual(
                    (x1.name, copy.rect),
                    ("X1", x1.transform.rect(Rect(0, 0, 500, 500))),
                )
                self.assertEqual([i.name for i in top.instances], ["X1"])

    def test_the_subcells_contents_are_the_cells_where_it_stood(self) -> None:
        for turn in _TURNS:
            with self.subTest(turn=turn):
                top, sub, block = self._flattened(turn)
                # Its shapes and its block where it stood it, each shape of
                # its scope, its own or its inner's; not its pins, its open
                # layers, its turn top to bottom or its abutting edges; its
                # dummy, of another size than the cell's, renamed after the
                # cell's own.
                ((name, placed),) = [(i.name, i) for i in top.instances]
                self.assertEqual(name, "X1")
                self.assertIs(placed.cell, block)
                self.assertEqual(placed.transform, Transform(200, 0).then(turn))
                self.assertEqual(
                    [(s, s.scope) for s in top.shapes[1:]],
                    [(s.transformed(turn), "first") for s in sub.shapes[:3]]
                    + [(sub.shapes[3].transformed(turn), "first/inner")],
                )
                self.assertEqual(top.shapes[0].scope, "")
                self.assertEqual([p.net for p in top.pins], ["n"])
                self.assertEqual(top.pins[0].rect, Rect(-1000, 0, -500, 460))
                self.assertEqual(top.open_layers, [])
                self.assertFalse(top.top_to_bottom)
                self.assertEqual(top.abutting, frozenset())
                self.assertEqual([d.name for d in top.dummies], ["dummy1", "dummy2"])
                # Its geometric records where it stood them, its outcome of
                # its scope.
                self.assertEqual(
                    [f.line for f in top.g13_lines],
                    [sub.g13_lines[0].line.transformed(turn)],
                )
                self.assertEqual(
                    [o.line for o in top.g13_outcomes],
                    [sub.g13_outcomes[0].line.transformed(turn)],
                )
                self.assertEqual(
                    [
                        (o.cut, o.along, o.scope, o.cut.scope)
                        for o in top.end_pad_outcomes
                    ],
                    [
                        (
                            sub.end_pad_outcomes[0].cut.transformed(turn),
                            "y" if turn.rotation % 180 else "x",
                            "first",
                            "first",
                        )
                    ],
                )
                # Its statement of the parameters' matched enclosures, which
                # the cell states too, once.
                self.assertEqual(top.no_matched_enclosures, sub.no_matched_enclosures)

    def test_an_end_has_one_outcome_the_cells(self) -> None:
        # The cell's outcome at the subcell's cut on m1 along y, which its
        # finishing judged again where its metal lands on it: the cell's
        # alone. The subcell's own, along x on m1, is another end, kept,
        # where the subcell stands upright or turned 180; turned a quarter,
        # it runs along y, the cell's end, which the cell's alone holds.
        for turn in _TURNS:
            with self.subTest(turn=turn):
                moved = Shape("via1", Rect(100, 100, 360, 360), "n").transformed(turn)
                top, sub, _ = self._flattened(
                    turn,
                    [
                        EndPadOutcome(moved, "m1", True, along="y"),
                        EndPadOutcome(moved, "m2", False, "no room", along="y"),
                    ],
                )
                self.assertEqual(
                    sorted(
                        (o.metal, o.along, o.drawn, o.scope)
                        for o in top.end_pad_outcomes
                        if o.cut == moved
                    ),
                    [
                        *(
                            [("m1", "x", False, "first")]
                            if turn.rotation % 180 == 0
                            else []
                        ),
                        ("m1", "y", True, ""),
                        ("m2", "y", False, ""),
                    ],
                )

    def test_each_waiver_covers_its_own_drawing_alone(self) -> None:
        # The block's statements stay its own, of its own shapes; the
        # subcell's are its scope's, under their own names, its via named
        # as the block's is, each covering its own drawing's shapes.
        for turn in _TURNS:
            with self.subTest(turn=turn):
                top, sub, _ = self._flattened(turn)
                self.assertEqual(
                    top.single_cuts, [SingleCutsStatement(("n",), "the block's own")]
                )
                self.assertEqual(top.named_cuts, [NamedCut("via.A", top.shapes[0])])
                self.assertEqual(top.no_end_pads, [])
                first, inner = top.subcells
                self.assertEqual(first.single_cuts, tuple(sub.single_cuts))
                self.assertEqual(first.named_cuts, tuple(sub.named_cuts))
                self.assertEqual(first.no_end_pads, tuple(sub.no_end_pads))
                self.assertEqual(first.least_widths, tuple(sub.least_widths))
                self.assertEqual(
                    first.allow_unrelated_conductors,
                    tuple(sub.allow_unrelated_conductors),
                )
                self.assertEqual(top.allow_unrelated_conductors, [])
                self.assertEqual(
                    inner.single_cuts, (SingleCutsStatement(("n",), "the inner's"),)
                )

    def test_the_rows_records_are_kept_in_its_frame(self) -> None:
        for turn in _TURNS:
            with self.subTest(turn=turn):
                top, sub, _ = self._flattened(turn)
                first, inner = top.subcells
                self.assertEqual(
                    first,
                    SubcellScope(
                        "first",
                        turn,
                        sub.bbox,
                        tuple(sub.transistor_rows),
                        tuple(sub.tap_rows),
                        tuple(sub.guard_rings),
                        tuple(sub.least_rows),
                        tuple(sub.gaps_alike),
                        tuple(sub.single_cuts),
                        tuple(sub.no_end_pads),
                        tuple(sub.least_widths),
                        tuple(sub.named_cuts),
                        tuple(sub.allow_unrelated_conductors),
                        # The block that the subcell placed, which its
                        # placer now places.
                        ("X1",),
                    ),
                )
                self.assertEqual(inner.path, "first/inner")
                self.assertEqual(inner.transform, Transform(10, 20).then(turn))
                # The scopes, and the shapes' scopes, are written and read
                # back as they are.
                top.freeze()
                read = from_library(top.library("gf180mcuD"))
                self.assertEqual(read.subcells, top.subcells)
                self.assertEqual(
                    [s.scope for s in read.shapes], [s.scope for s in top.shapes]
                )

    def test_a_subcells_passives_turns_compose_with_its_placement(self) -> None:
        # The subcell's drawing records each passive whatever its turn: C1
        # upright, its plate 50 by 80, and R1 turned 90. Placed by each of
        # `_TURNS`, mirrored or not, each record's turn is its own followed
        # by the placement's, its plate where the placement puts it: a
        # root cell keeps those that stand turned a quarter, which LVS's
        # reference and the extraction read, so R1, turned 90 in a subcell
        # turned 90, stands turned 180 and is dropped; and a placer that is
        # a subcell itself keeps every one, for its own placer to compose.
        module = circuit_pb2.Module()
        plate = Rect(0, 0, 50, 80)
        for turn in (Transform(500, 0), *_TURNS):
            for nested in (False, True):
                with self.subTest(turn=turn, nested=nested):
                    sub = Cell("top/first")
                    sub.add("m1", Rect(0, 0, 100, 100), "n")
                    sub.turned = [
                        TurnedDeviceRecord("C1", 0, False, (plate,)),
                        TurnedDeviceRecord("R1", 90, False),
                    ]
                    sub.subcell = True
                    sub.freeze()
                    top = Cell("top")
                    top.subcell = nested
                    top.place("first", sub).transform = turn

                    def composed(rotation: int) -> tuple[int, bool]:
                        # Mirrored about x then turned by the placement:
                        # a mirror turns the other way.
                        own = -rotation if turn.mirror else rotation
                        return (turn.rotation + own) % 360, turn.mirror

                    expected = [
                        TurnedDeviceRecord("C1", *composed(0), (turn.rect(plate),)),
                        TurnedDeviceRecord("R1", *composed(90)),
                    ]
                    subcells_lib.flatten(top, module)
                    self.assertEqual(
                        top.turned,
                        [r for r in expected if nested or r.rotation % 180],
                    )
        # Two levels: `inner`, which draws C1 upright, mirrored in `mid`, a
        # subcell itself, which keeps the record mirrored, and `mid` turned
        # 90 by the block: C1 stands mirrored and turned 90, its plate where
        # both placements put it, its mirror kept as the outer placement
        # composes a record that is mirrored already.
        inner = Cell("top/inner")
        inner.add("m1", Rect(0, 0, 100, 100), "n")
        inner.turned = [TurnedDeviceRecord("C1", 0, False, (plate,))]
        inner.subcell = True
        inner.freeze()
        mid = Cell("top/mid")
        mid.subcell = True
        mirrored = Transform(10, 0, 0, True)
        mid.place("inner", inner).transform = mirrored
        subcells_lib.flatten(mid, module)
        self.assertEqual(
            mid.turned,
            [TurnedDeviceRecord("C1", 0, True, (mirrored.rect(plate),))],
        )
        mid.freeze()
        top = Cell("top")
        turned = Transform(0, 500, 90)
        top.place("mid", mid).transform = turned
        subcells_lib.flatten(top, module)
        self.assertEqual(
            top.turned,
            [TurnedDeviceRecord("C1", 90, True, (turned.rect(mirrored.rect(plate)),))],
        )
        # A device turned 90 in a subcell turned 90 stands turned 180.
        sub = Cell("top/first")
        sub.add("m1", Rect(0, 0, 100, 100), "n")
        sub.turned = [TurnedDeviceRecord("R1", 90, False)]
        sub.subcell = True
        sub.freeze()
        top = Cell("top")
        top.subcell = True
        top.place("first", sub).transform = Transform(0, 0, 90)
        subcells_lib.flatten(top, module)
        self.assertEqual(top.turned, [TurnedDeviceRecord("R1", 180, False)])

    def test_a_cell_that_places_no_subcell_is_left_as_it_was(self) -> None:
        top = Cell("top")
        top.single_cuts = [SingleCutsStatement(("n",), "every one")]
        top.add("via1", Rect(0, 0, 260, 260), "n")
        self.assertEqual(subcells_lib.flatten(top, circuit_pb2.Module()), [])
        self.assertEqual(top.single_cuts, [SingleCutsStatement(("n",), "every one")])
        self.assertEqual([s.scope for s in top.shapes], [""])


# A dummy finger's width and its gate's length, in nm.
_W = 1000
_L = 500


def _vss_dummy(fingers: int, length: int = _L) -> circuit_pb2.Device:
    """A dummy on vss, as a row's ends draw one, `fingers` of a gate
    `length` long, named `dummy1`, as a drawing names its first."""
    return circuit_pb2.Device(
        name="dummy1",
        mosfet=circuit_pb2.Mosfet(
            d="vss",
            g="vss",
            s="vss",
            b="vss",
            finger_width_nm=_W,
            length_nm=length,
            fingers=fingers,
            multiplier=1,
        ),
    )


def _dummy_fingers(cell: Cell, xs: Sequence[int], length: int = _L) -> None:
    """A dummy's finger on vss at each of `xs` in `cell`, its gate `length`
    long, and the one dummy that its rows report of them."""
    for x in xs:
        cell.shapes.extend(
            [
                Shape("diff", Rect(x, 0, x + length, _W), ""),
                Shape("diff", Rect(x - 300, 0, x, _W), "vss"),
                Shape("diff", Rect(x + length, 0, x + length + 300, _W), "vss"),
                Shape("poly", Rect(x, -200, x + length, _W + 200), "vss"),
            ]
        )
    cell.dummy(_vss_dummy(len(xs), length))


def _slice(path: str, xs: Sequence[int], length: int = _L) -> Cell:
    """A subcell's own drawing's finished cell, at `path` in `top`, of a
    dummy's finger at each of `xs`."""
    sub = Cell(f"top/{path}")
    _dummy_fingers(sub, xs, length)
    sub.subcell = True
    sub.freeze()
    return sub


class FlattenedDummiesTest(unittest.TestCase):
    """A subcell's dummies, once its placer flattens it, joined to the
    placer's of the same nets and size, at any depth, so that the cell
    reports one a set of nets and a size, by which the fingers' recognition,
    which the matching test, the tap distance and the tap contacts read,
    tells their fingers apart."""

    def _recognised(self, top: Cell) -> list[str]:
        """The device of each finger of `top`, finished, from the left."""
        top.freeze()
        package = circuit_pb2.Package(modules=[circuit_pb2.Module(name="top")])
        found = fingers_lib.fingers(top, package)
        self.assertTrue(all(f.dummy for f in found))
        return [f.device for f in sorted(found, key=lambda f: f.channel.x0)]

    def test_two_subcells_dummies_of_one_kind_are_one(self) -> None:
        # Each slice's row reports its dummy, of one size on vss: in the
        # block, one dummy of their fingers, which the recognition finds.
        top = Cell("top")
        top.place("a", _slice("a", [0]))
        top.place("b", _slice("b", [0, 2000])).move(4000, 0)
        subcells_lib.flatten(top, circuit_pb2.Module())
        self.assertEqual(
            [(d.name, d.mosfet.fingers) for d in top.dummies], [("dummy1", 3)]
        )
        self.assertEqual(self._recognised(top), ["dummy1"] * 3)

    def test_the_placers_own_dummy_takes_its_subcells(self) -> None:
        # The block's own rows' dummy, dummy1, takes the slice's fingers, of
        # its kind, under its own name.
        top = Cell("top")
        _dummy_fingers(top, [-4000])
        top.place("a", _slice("a", [0]))
        subcells_lib.flatten(top, circuit_pb2.Module())
        self.assertEqual(
            [(d.name, d.mosfet.fingers) for d in top.dummies], [("dummy1", 2)]
        )
        self.assertEqual(self._recognised(top), ["dummy1"] * 2)

    def test_dummies_of_two_sizes_stay_two(self) -> None:
        # The second slice's gates are twice as long: its dummy is another,
        # renamed after the first, and the recognition tells their fingers
        # apart by their size.
        top = Cell("top")
        top.place("a", _slice("a", [0]))
        top.place("b", _slice("b", [0], length=2 * _L)).move(4000, 0)
        subcells_lib.flatten(top, circuit_pb2.Module())
        self.assertEqual(
            [(d.name, d.mosfet.length_nm, d.mosfet.fingers) for d in top.dummies],
            [("dummy1", _L, 1), ("dummy2", 2 * _L, 1)],
        )
        self.assertEqual(self._recognised(top), ["dummy1", "dummy2"])

    def test_a_dummy_two_levels_down_joins_the_blocks(self) -> None:
        # `inner`'s dummy joins `outer`'s at outer's flatten, and theirs the
        # block's at the block's: one dummy of all their fingers.
        outer = Cell("top/outer")
        _dummy_fingers(outer, [0])
        outer.place("inner", _slice("outer/inner", [0])).move(2000, 0)
        subcells_lib.flatten(outer, circuit_pb2.Module())
        outer.subcell = True
        outer.freeze()
        self.assertEqual(
            [(d.name, d.mosfet.fingers) for d in outer.dummies], [("dummy1", 2)]
        )
        top = Cell("top")
        _dummy_fingers(top, [-4000])
        top.place("outer", outer)
        subcells_lib.flatten(top, circuit_pb2.Module())
        self.assertEqual(
            [(d.name, d.mosfet.fingers) for d in top.dummies], [("dummy1", 3)]
        )
        self.assertEqual(self._recognised(top), ["dummy1"] * 3)


@schematic_script(parameters=units_pb2.Length)
def mim(p: units_pb2.Length, pdk: pdk_lib.Pdk) -> str:
    """A MIM capacitor C1 `p` wide and long."""
    del pdk
    side = units.length_nm(p)
    return f"""
        ports([inout("ca"), inout("cb")])
        capacitor("C1", "mim", a = "ca", b = "cb", w = {side}, l = {side})
    """


class DrawnTest(unittest.TestCase):
    def test_what_a_subcell_draws_is_drawn_in_the_block(self) -> None:
        # C1, drawn by the subcell `half`, a row of a capacitor of the rows'
        # own (testdata/subcells_mim.stk), is the block's once its `finish`
        # flattens the subcell: what the block drew of each device
        # (`Layout.drawn`), which its golden drawing holds with its cells.
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=name):
                pdk = pdk_lib.load(name)
                block = mim(units.um(6), pdk)
                part = part_pb2.Part(name="half", devices=["C1"], ports=["ca", "cb"])
                drawing = Layout(block, pdk, part=part)
                caps = case_drawing.rows(drawing, "subcells_mim.stk").row("caps")
                for contact in caps.contacts:
                    shape = contact.shape
                    _pin(drawing, shape.net, shape.layer, shape.rect)
                cells = drawing.finish().library(pdk.name)
                self.assertEqual(drawing.drawn, {"C1": 1})
                subcell = placement_pb2.Subcell(part=part, cells=cells)
                layout = Layout(block, pdk, subcells=[subcell])
                rows = _rows(layout, case_drawing.instances("upper", "half"))
                _pinned(layout, rows, {"upper.half.ca": "ca", "upper.half.cb": "cb"})
                self.assertEqual(layout.drawn, {})
                cell = layout.finish()
                self.assertEqual(layout.drawn, {"C1": 1})
                drawn = golden.cell_drawing(cell, layout.drawn, "")
                self.assertEqual(
                    [(d.device, d.count) for d in drawn.devices], [("C1", 1)]
                )
                self.assertEqual([c.name for c in drawn.cells], [block.name])


class DummySwitchAcrossACutTest(unittest.TestCase):
    """switch_case.py's switch, M1 from a to y and MD1, its dummy switch on
    y, the dummy drawn by a subcell, `dummy`, in its own row, and the switch
    by the block's own row below it."""

    def layout(self) -> Layout:
        pdk = pdk_lib.load("sky130A")
        block = switch_case.switch(pdk)
        part = part_pb2.Part(name="dummy", devices=["MD1"], ports=["clkb", "vss", "y"])
        drawing = Layout(block, pdk, part=part)
        _rows(
            drawing,
            case_drawing.transistors("dummy", "MD1", sd="down"),
            case_drawing.taps("vss", "vss"),
        )
        # The subcell's cell as its rows drew it, which this test of its
        # placer's checks needs, and not its own finish.
        drawing.cell.freeze()
        subcell = placement_pb2.Subcell(part=part, cells=drawing.cell.library(pdk.name))
        layout = Layout(block, pdk, subcells=[subcell])
        _rows(
            layout,
            case_drawing.instances("sub", "dummy"),
            case_drawing.transistors("switch", "M1", sd="up"),
            case_drawing.taps("vss", "vss"),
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
        _rows(
            drawing,
            case_drawing.transistors("dummy", "MD1", sd="down"),
            case_drawing.transistors("switch", "M1", sd="up"),
            case_drawing.taps("vss", "vss"),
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


# subcells.py's flatten as main's Python had it, verbatim but for its
# helpers' names, its own here: the reference that the flatten, the
# extension's plan and the records that subcells.py still moves, is held to.
def _reference_flatten(cell: Cell, module: circuit_pb2.Module) -> list[str]:
    """Flattens each subcell that `cell`, a placer's unfinished cell, whose
    module is `module`, places (`Cell.subcell`), in the order of their
    paths, as this module says; the subcells' paths, none where it places
    none, which leaves the cell as it was. A subcell mirrored or turned,
    a quarter among it, stands so: its shapes, its records' places, its
    passives' turns and its scope's frame composed with its placement, as a
    child block's cell does."""
    placed = sorted((i for i in cell.instances if i.cell.subcell), key=_old_name)
    if not placed:
        return []
    taken = {d.name for d in module.netlist.devices}
    taken |= {i.name for i in module.netlist.instances}
    taken |= {d.name for d in cell.dummies}
    numbers = (k for k in itertools.count(1) if f"dummy{k}" not in taken)
    for instance in placed:
        _old_moved(cell, instance, numbers)
    return [i.name for i in placed]


def _old_name(instance: Instance) -> str:
    return instance.name


def _old_dummy_key(mosfet: circuit_pb2.Mosfet) -> bytes:
    """What makes two dummies one: their MOSFETs but their fingers, their
    nets, cell, class, polarity and size, as the rows gather them
    (rows/native.rs, `gathered`)."""
    key = circuit_pb2.Mosfet()
    key.CopyFrom(mosfet)
    key.ClearField("fingers")
    return key.SerializeToString(deterministic=True)


def _old_moved(cell: Cell, instance: Instance, numbers: Iterable[int]) -> None:
    """The subcell placed as `instance` in `cell` moved into it, as
    `_old_flatten` says: each of its dummies joined to `cell`'s of the same key
    (`_old_dummy_key`), its fingers added, or, of a key that `cell` has none
    of, numbered by `numbers`."""
    sub = instance.cell
    t = instance.transform
    path = instance.name
    cell.instances.remove(instance)
    # A shape's scope is the path of the drawing that drew it, in the cell:
    # the subcell's own and those of the subcells that it flattened compose
    # with its path, but a block that it places stands at its own path in
    # the cell, as it is placed again there, and so does a shape of its
    # that the subcell's `pass_through` copied (`Layout.pass_pin`).
    blocks = {child.name for child in sub.instances}

    def moved(shape: Shape) -> Shape:
        return shape.transformed(t).replace(
            scope=shape.scope
            if shape.scope.split("/")[0] in blocks
            else subcells_lib.within(path, shape.scope),
        )

    cell.shapes.extend(moved(s) for s in sub.shapes)
    for child in sub.instances:
        cell.place(child.name, child.cell).transform = child.transform.then(t)
    counter = iter(numbers)
    for device in sub.dummies:
        same = next(
            (
                d
                for d in cell.dummies
                if _old_dummy_key(d.mosfet) == _old_dummy_key(device.mosfet)
            ),
            None,
        )
        if same is not None:
            same.mosfet.fingers += device.mosfet.fingers
            continue
        renamed = circuit_pb2.Device()
        renamed.CopyFrom(device)
        renamed.name = f"dummy{next(counter)}"
        cell.dummy(renamed)
    cell.turned = [
        *cell.turned,
        *(
            turned
            for turned in (_old_turned(r, t) for r in sub.turned)
            if cell.subcell or turned.rotation % 180
        ),
    ]
    # A G13 finding's line keeps the drawing that drew it, as a shape
    # does, so that two drawings' findings at one line stay two.
    cell.g13_lines = [
        *cell.g13_lines,
        *(dataclasses.replace(f, line=moved(f.line)) for f in sub.g13_lines),
    ]
    cell.g13_outcomes = [
        *cell.g13_outcomes,
        *(G13Outcome(o.line.transformed(t), o.reason) for o in sub.g13_outcomes),
    ]
    # One outcome an end, a cut's on a metal along a direction: the cell's,
    # where its metal lands on the subcell's cut, as its finishing judged
    # the end among the assembled geometry, after the subcell's own drawing
    # judged it.
    ends = {(o.cut.layer, o.cut.rect, o.metal, o.along) for o in cell.end_pad_outcomes}
    cell.end_pad_outcomes = [
        *cell.end_pad_outcomes,
        *(
            moved
            for moved in (
                _old_end_pad_outcome(o, t, path) for o in sub.end_pad_outcomes
            )
            if (moved.cut.layer, moved.cut.rect, moved.metal, moved.along) not in ends
        ),
    ]
    # A statement of matched enclosures names the block's devices, the
    # parameters' that each drawing states: once in the cell.
    cell.no_matched_enclosures = [
        *cell.no_matched_enclosures,
        *(s for s in sub.no_matched_enclosures if s not in cell.no_matched_enclosures),
    ]
    # A statement of the same metal over part of a group, by the drawing
    # that stated it.
    cell.partial_same_metal = [
        *cell.partial_same_metal,
        *(
            dataclasses.replace(s, scope=subcells_lib.within(path, s.scope))
            for s in sub.partial_same_metal
        ),
    ]
    cell.subcells = [
        *cell.subcells,
        SubcellScope(
            path,
            t,
            sub.bbox,
            tuple(sub.transistor_rows),
            tuple(sub.tap_rows),
            tuple(sub.guard_rings),
            tuple(sub.least_rows),
            tuple(sub.gaps_alike),
            tuple(sub.single_cuts),
            tuple(sub.no_end_pads),
            tuple(sub.least_widths),
            tuple(sub.named_cuts),
            tuple(sub.allow_unrelated_conductors),
            # The blocks that the subcell placed, its own subcells' among
            # them, which the cell now places under their names.
            tuple(sorted(child.name for child in sub.instances)),
        ),
        *(
            dataclasses.replace(
                scope,
                path=subcells_lib.within(path, scope.path),
                transform=scope.transform.then(t),
            )
            for scope in sub.subcells
        ),
    ]


def _old_turned(record: TurnedDeviceRecord, t: Transform) -> TurnedDeviceRecord:
    """`record`, a subcell's of a passive's turn, where the subcell placed
    by `t` stands it: its drawing's turn followed by `t`'s, a device turned
    90 in a subcell turned 90 standing turned 180, and its plates where `t`
    puts them, sorted."""
    turn = Transform(0, 0, record.rotation, record.mirror).then(
        Transform(0, 0, t.rotation, t.mirror)
    )
    return TurnedDeviceRecord(
        record.device,
        turn.rotation,
        turn.mirror,
        tuple(
            sorted(
                (t.rect(p) for p in record.plates),
                key=lambda p: (p.x0, p.y0, p.x1, p.y1),
            )
        ),
    )


def _old_end_pad_outcome(
    outcome: EndPadOutcome, t: Transform, path: str
) -> EndPadOutcome:
    """`outcome` of the subcell at `path`, placed by `t`, where it stands in
    its placer, its scope and its cut's its placer's names of them, as the
    placer's finishing marks a cut of the subcell's that it judged too, and
    its line's direction as its placer reads it."""
    along = outcome.along
    if along and t.rotation % 180:
        along = "x" if along == "y" else "y"
    cut = outcome.cut.transformed(t)
    return dataclasses.replace(
        outcome,
        cut=cut.replace(scope=subcells_lib.within(path, cut.scope)),
        along=along,
        scope=subcells_lib.within(path, outcome.scope),
    )


# The records that the flatten moves, which the comparisons read.
_MOVED_RECORDS = (
    "turned",
    "g13_lines",
    "g13_outcomes",
    "end_pad_outcomes",
    "no_matched_enclosures",
    "partial_same_metal",
    "subcells",
)


def _kind(rng: random.Random) -> circuit_pb2.Device:
    """A dummy of `rng`'s, of a few kinds (its gate's length), its
    fingers 1 to 3."""
    dummy = _dummy(length_nm=rng.choice([0, 150, 500]))
    dummy.mosfet.fingers = rng.randrange(1, 4)
    return dummy


def _placer(
    rng: random.Random, names: Sequence[str], tag: str = ""
) -> tuple[Cell, circuit_pb2.Module]:
    """A placer's unfinished cell of `rng`'s, placing a subcell under each
    of `names`, by a transform of every turn and mirror: its own shapes, a
    block, dummies and records; each subcell's shapes of every scope (its
    own, a block's that it places and the subcell's below that, a subcell's
    that it flattened), the blocks that it places, its dummies, every record
    and a subcell of its own, flattened; the instances' names tagged by
    `tag`."""
    unit = Cell("unit")
    unit.add("m2", Rect(0, 0, 500, 500), "q")
    unit.freeze()
    other = Cell("other")
    other.add("m1", Rect(0, 0, 100, 100), "a")
    other.freeze()
    top = Cell("top")
    top.add("via1", Rect(-900, 100, -640, 360), "n")
    top.place(f"B{tag}0", unit).move(-5000, 0)
    for k in range(rng.randrange(3)):
        dummy = _kind(rng)
        dummy.name = f"dummy{k + 1}"
        top.dummy(dummy)
    _records(
        top,
        Shape("via1", Rect(-900, 100, -640, 360), "n"),
        Shape("via1", Rect(-1900, 100, -1640, 360), "n"),
    )
    module = circuit_pb2.Module()
    module.netlist.devices.add(name="M1")
    module.netlist.devices.add(name="dummy4")
    module.netlist.instances.add(name="X1")
    for k, name in enumerate(names):
        sub = Cell(f"top/{name}")
        cut = Shape("via1", Rect(100, 100, 360, 360), "n")
        via = Shape("via1", Rect(1100, 100, 1360, 360), "n")
        sub.shapes = [
            cut,
            via,
            Shape("m1", Rect(0, 0, 2000, 460), "n"),
            Shape("m1", Rect(4000, 0, 4230, 2000), "n", scope="inner"),
            Shape("m2", Rect(0, 0, 500, 500), "q", scope=f"X{tag}{k}"),
            Shape("m2", Rect(0, 0, 50, 50), "q", scope=f"X{tag}{k}/below"),
            Shape("m3", Rect(0, 0, 50, 50), "q", scope="elsewhere/X"),
        ]
        sub.place(f"X{tag}{k}", unit).orient(
            rng.choice([0, 90, 180, 270]), rng.random() < 0.5
        ).move(rng.randrange(-3000, 3000), rng.randrange(-3000, 3000))
        sub.place(f"Y{tag}{k}", other)
        for _ in range(rng.randrange(4)):
            sub.dummy(_kind(rng))
        _records(sub, cut, via)
        sub.turned = [
            TurnedDeviceRecord(
                "C1",
                rng.choice([0, 90, 180, 270]),
                rng.random() < 0.5,
                (Rect(0, 0, 10, 20), Rect(-5, 0, 0, 7)),
            )
        ]
        sub.partial_same_metal = [
            PartialSameMetalStatement(("M1", "M2"), rng.choice(["", "inner"]))
        ]
        sub.end_pad_outcomes = [
            *sub.end_pad_outcomes,
            EndPadOutcome(cut, "m1", True, "", along=rng.choice(["", "x", "y"])),
        ]
        sub.subcells = [
            SubcellScope(
                "inner",
                Transform(10, 20, 90),
                Rect(0, 0, 50, 50),
                single_cuts=(SingleCutsStatement(("n",), "the inner's"),),
            )
        ]
        sub.subcell = True
        sub.freeze()
        top.place(name, sub).transform = Transform(
            rng.randrange(-5000, 5000),
            rng.randrange(-5000, 5000),
            rng.choice([0, 90, 180, 270]),
            rng.random() < 0.5,
        )
    return top, module


def _full(value: object) -> object:
    """`value` with every field of each shape and pin in it, at any depth of
    a record, a tuple or a list, spelled out, as `Shape`'s equality reads
    neither its scope nor its source."""
    if isinstance(value, Shape):
        return (
            "Shape",
            value.layer,
            value.rect,
            value.net,
            value.source,
            value.relaxed_strip,
            value.scope,
        )
    if isinstance(value, Pin):
        return ("Pin", value.net, value.layer, value.rect, value.scope)
    if dataclasses.is_dataclass(value) and not isinstance(value, type):
        return (
            type(value).__name__,
            tuple(_full(getattr(value, f.name)) for f in dataclasses.fields(value)),
        )
    if isinstance(value, list | tuple):
        return (type(value).__name__, tuple(_full(item) for item in value))
    return value


def _state(cell: Cell) -> tuple[object, ...]:
    """What the flatten leaves of `cell`: its instances, by name, transform
    and cell's name, and each instance's identity's place among them; its
    shapes and its moved records, every field of each shape in them; its
    dummies."""
    places: dict[int, int] = {}
    return (
        [
            (i.name, i.transform, i.cell.name, places.setdefault(id(i), len(places)))
            for i in cell.instances
        ],
        _full(list(cell.shapes)),
        list(cell.dummies),
        {name: _full(getattr(cell, name)) for name in _MOVED_RECORDS},
        cell.subcell,
    )


def _counting_reads(cell: Cell, counted: list[int]) -> Callable[[object, str], object]:
    """`Cell.__getattribute__` that counts in `counted` each read of `cell`'s
    records that the flatten moves, which the Python's flatten read again
    for each subcell, as it rebuilt each list."""
    read = object.__getattribute__

    def getattribute(self: object, name: str) -> object:
        if self is cell and name in _MOVED_RECORDS:
            counted[0] += 1
        return read(self, name)

    return getattribute


class ComparedFlattenTest(unittest.TestCase):
    """The flatten, the extension's plan and the records that subcells.py
    moves, against main's Python, kept verbatim (`_reference_flatten`), and
    the count tests of a wide subcell, many subcells and subcells nested
    several levels."""

    maxDiff = None

    def _compared(
        self, top: Cell, module: circuit_pb2.Module
    ) -> tuple[list[str], Cell]:
        """`top` flattened, and the same of a deep copy by the reference,
        alike; the paths and the cell."""
        reference = copy.deepcopy(top)
        found = _outcome(lambda: subcells_lib.flatten(top, module))
        expected = _outcome(lambda: _reference_flatten(reference, module))
        self.assertEqual(found, expected)
        self.assertEqual(_state(top), _state(reference))
        return cast(list[str], found), top

    def test_random_placers_are_flattened_as_the_python_flattened_them(self) -> None:
        rng = random.Random(1214)
        names = ["s0", "a1", "Z", "é", "s0x", "b"]
        for case in range(40):
            with self.subTest(case=case):
                placed = rng.sample(names, rng.randrange(1, 4))
                paths, top = self._compared(*_placer(rng, placed))
                self.assertEqual(paths, sorted(placed))
                self.assertEqual([i.name for i in top.instances][:1], ["B0"])

    def test_a_placer_of_no_subcell_is_left_as_it_was(self) -> None:
        top, module = _placer(random.Random(1), [])
        before = _state(top)
        self.assertEqual(self._compared(top, module)[0], [])
        self.assertEqual(_state(top), before)

    def test_a_subcells_block_named_as_the_placers_is_refused_as_it_was(self) -> None:
        # The second subcell's block X1 under a name that the placer's own
        # block has: `Cell.place`'s CellError, in its words, and the cell
        # left as the Python left it, the first subcell flattened, the
        # second's instance removed, its shapes moved and its records not;
        # and a second subcell placing a block named as the first subcell,
        # which the first's removal left free.
        top, module = _placer(random.Random(2), ["s0", "s1"])
        top.instances[0].name = "X1"
        self.assertEqual(
            self._compared(top, module)[0],
            ("CellError", "top already has an instance X1"),
        )
        unit = Cell("unit")
        unit.add("m2", Rect(0, 0, 500, 500), "q")
        unit.freeze()
        first = Cell("top/a")
        first.add("m1", Rect(0, 0, 1, 1), "n")
        first.subcell = True
        first.freeze()
        second = Cell("top/b")
        second.place("a", unit)
        second.subcell = True
        second.freeze()
        top = Cell("top")
        top.place("a", first)
        top.place("b", second)
        paths, top = self._compared(top, circuit_pb2.Module())
        self.assertEqual(([i.name for i in top.instances], paths), (["a"], ["a", "b"]))

    def test_a_subcell_past_64_bits_is_refused_as_it_was(self) -> None:
        # The error, and the cell left as the Python left it: the subcell's
        # instance removed, its shapes, which raised, not added.
        top, module = _placer(random.Random(3), ["s0"])
        top.instances[1].transform = Transform(2**63 - 100, 0)
        self.assertEqual(self._compared(top, module)[0][0], "OverflowError")

    def test_a_shapes_scope_and_source_are_compared(self) -> None:
        # The comparison reads every field of a shape, a record's too: a
        # scope or a source changed, which `Shape`'s equality doesn't read,
        # tells.
        top, _ = _placer(random.Random(4), ["s0"])
        changed = copy.deepcopy(top)
        shape = changed.shapes[0]
        changed.shapes[0] = shape.replace(scope="elsewhere")
        self.assertEqual(changed.shapes[0], shape)
        self.assertNotEqual(_state(changed), _state(top))
        changed = copy.deepcopy(top)
        line = changed.g13_lines[0]
        changed.g13_lines = [
            dataclasses.replace(line, line=line.line.replace(source=2))
        ]
        self.assertEqual(changed.g13_lines, top.g13_lines)
        self.assertNotEqual(_state(changed), _state(top))

    def test_an_instance_placed_twice_is_flattened_twice_as_it_was(self) -> None:
        # One Instance in the cell's list twice: each occurrence a subcell to
        # flatten, as the Python's sorted list held both, each removed in
        # turn; the subcell places no block, so that its second move places
        # none again.
        sub = Cell("top/s")
        sub.add("m1", Rect(0, 0, 10, 10), "n")
        sub.subcell = True
        sub.freeze()
        top = Cell("top")
        top.place("s", sub).move(100, 0)
        top.instances.append(top.instances[0])
        paths, top = self._compared(top, circuit_pb2.Module())
        self.assertEqual(
            (paths, len(top.instances), len(top.shapes)), (["s", "s"], 0, 2)
        )

    def test_a_subcell_that_holds_the_cells_own_instances_is_as_it_was(self) -> None:
        # The subcell's instances the cell's own list: the Python removed the
        # subcell's instance before it read the list, and so placed again
        # only what the cell placed beside it, which the cell has: its
        # CellError, and the cell as it left it.
        unit = Cell("unit")
        unit.add("m2", Rect(0, 0, 5, 5), "q")
        unit.freeze()
        sub = Cell("top/s")
        sub.add("m1", Rect(0, 0, 10, 10), "n")
        sub.subcell = True
        sub.freeze()
        top = Cell("top")
        top.place("s", sub)
        top.place("B", unit)
        sub.instances = top.instances
        found = self._compared(top, circuit_pb2.Module())[0]
        self.assertEqual(found, ("CellError", "top already has an instance B"))

    def test_a_later_subcell_that_holds_the_cells_list_reads_it_as_it_was(
        self,
    ) -> None:
        # An ordinary subcell `a`, then `b`, which holds the cell's own list
        # of instances: the Python removed `a`'s instance as it took it, and
        # `b`'s before it read the list, so that `b` placed nothing again;
        # the flatten removes every instance that it took before `b` reads,
        # and the cell's list is empty, as the Python left it.
        subcells = []
        for name in ("a", "b"):
            sub = Cell(f"top/{name}")
            sub.add("m1", Rect(0, 0, 10, 10), "n")
            sub.subcell = True
            sub.freeze()
            subcells.append(sub)
        top = Cell("top")
        top.place("a", subcells[0])
        top.place("b", subcells[1])
        subcells[1].instances = top.instances
        paths, top = self._compared(top, circuit_pb2.Module())
        self.assertEqual((paths, list(top.instances)), (["a", "b"], []))

    def test_moving_many_siblings_reads_each_instance_once(self) -> None:
        # Through the extension's own `move`: 3,000 sibling subcells, each
        # instance read once by `placed` and once by its `move`, which finds
        # it by its place, where a reading of the instances before it read
        # 4,501,500 more.
        unit = Cell("unit")
        unit.add("m2", Rect(0, 0, 5, 5), "q")
        unit.freeze()
        top = Cell("top")
        for k in range(3_000):
            sub = Cell(f"top/s{k:04d}")
            sub.add("m1", Rect(0, 0, 10, 10), "n")
            sub.subcell = True
            sub.freeze()
            top.place(f"s{k:04d}", sub).move(k * 20, 0)
        flattening = _core.SubcellsFlattening(top)
        for instance in flattening.placed:
            flattening.move(instance)
        flattening.done()
        self.assertEqual(flattening.instances_read, 2 * 3_000)
        self.assertEqual((len(top.instances), len(top.shapes)), (0, 3_000))

    def test_many_sibling_subcells_are_flattened_as_they_were(self) -> None:
        # 3,000 sibling subcells, each moved in turn, found by its place, the
        # crate's count test's (`Slots`), against the reference.
        names = [f"s{k:04d}" for k in range(3_000)]
        unit = Cell("unit")
        unit.add("m2", Rect(0, 0, 5, 5), "q")
        unit.freeze()
        top = Cell("top")
        for k, name in enumerate(names):
            sub = Cell(f"top/{name}")
            sub.add("m1", Rect(0, 0, 10, 10), "n")
            sub.subcell = True
            sub.freeze()
            top.place(name, sub).move(k * 20, 0)
        top.place("B", unit)
        paths, top = self._compared(top, circuit_pb2.Module())
        self.assertEqual((paths, [i.name for i in top.instances]), (names, ["B"]))

    def test_a_wide_subcell_reads_each_dummy_once(self) -> None:
        # A subcell of 3,000 blocks and 3,000 dummies of 30 kinds, into a
        # cell of 3,000 dummies of 3,000 others: each dummy's MOSFET
        # serialized once, where the Python serialized the cell's again for
        # each of the subcell's, nine million times; the names found by
        # their hash (the crate's count test).
        unit = Cell("unit")
        unit.add("m2", Rect(0, 0, 500, 500), "q")
        unit.freeze()
        sub = Cell("top/wide")
        for k in range(3_000):
            sub.place(f"X{k}", unit).move(k * 600, 0)
            dummy = _dummy(length_nm=100 + k % 30)
            dummy.mosfet.fingers = 1
            sub.dummy(dummy)
        sub.subcell = True
        sub.freeze()
        top = Cell("top")
        for k in range(3_000):
            dummy = _dummy(length_nm=1_000 + k)
            dummy.name = f"own{k}"
            top.dummy(dummy)
        top.place("wide", sub)
        serialized = 0
        key = subcells_lib._key

        def counted(device: circuit_pb2.Device) -> bytes:
            nonlocal serialized
            serialized += 1
            return key(device)

        with mock.patch.object(subcells_lib, "_key", counted):
            self.assertEqual(subcells_lib.flatten(top, circuit_pb2.Module()), ["wide"])
        self.assertEqual(serialized, 6_000)
        self.assertEqual(
            [i.name for i in top.instances], [f"X{k}" for k in range(3_000)]
        )
        self.assertEqual(
            [(d.name, d.mosfet.fingers) for d in top.dummies[3_000:]],
            [(f"dummy{k + 1}", 100) for k in range(30)],
        )

    def test_many_subcells_read_the_cells_records_once(self) -> None:
        # 200 subcells, each of every record: the cell's seven records that
        # the flatten moves read once each, where the Python read each again
        # for each subcell, as it made each list anew of the one before, 1,400
        # reads. And 20 of them against the reference.
        for count, compared in ((20, True), (200, False)):
            with self.subTest(count=count):
                names = [f"s{k:03d}" for k in range(count)]
                top, module = _placer(random.Random(count), names)
                if compared:
                    self._compared(top, module)
                    continue
                counted = [0]
                with mock.patch.object(
                    Cell, "__getattribute__", _counting_reads(top, counted)
                ):
                    subcells_lib.flatten(top, module)
                self.assertEqual(counted[0], len(_MOVED_RECORDS))
                self.assertEqual(len(top.subcells), 2 * count)

    def test_subcells_nested_several_levels_flatten_level_by_level(self) -> None:
        # Six levels, each a subcell of its own drawing placing the level
        # below it, flattened by its placer as each level's `finish` does:
        # each level against the reference, each dummy serialized once a
        # level, and the scopes composed once each.
        rng = random.Random(6)
        below: Cell | None = None
        for level in range(6):
            name = f"s{level}"
            top, module = _placer(rng, [name], tag=f"L{level}_")
            # Dummies enough that a scan, a key a comparison, would read more
            # than one each: three of the cell's own, and three a subcell's.
            for k in range(3):
                dummy = _kind(rng)
                dummy.name = f"own{level}_{k}"
                top.dummy(dummy)
            if below is not None:
                below_copy = copy.deepcopy(below)
                below_copy.subcell = True
                below_copy.freeze()
                top.place(f"n{level}", below_copy).move(level * 10, 0)
            serialized = 0
            key = subcells_lib._key

            def counted(device: circuit_pb2.Device) -> bytes:
                nonlocal serialized
                serialized += 1
                return key(device)

            dummies = len(top.dummies) + sum(
                len(i.cell.dummies) for i in top.instances if i.cell.subcell
            )
            with mock.patch.object(subcells_lib, "_key", counted):
                paths, top = self._compared(top, module)
            self.assertGreater(dummies, 0)
            self.assertEqual(serialized, dummies)
            self.assertEqual(paths, sorted([name, *([f"n{level}"] if below else [])]))
            below = Cell(f"level{level}")
            below.shapes = list(top.shapes)
            below.dummies = list(top.dummies)
            for record in _MOVED_RECORDS:
                setattr(below, record, list(getattr(top, record)))
            for instance in top.instances:
                below.place(instance.name, instance.cell).transform = instance.transform

    def test_drawings_groups_by_scope_and_placed_subcells_without_blocks(self) -> None:
        self.assertIs(layout_lib._drawings, subcells_lib.drawings)
        self.assertEqual(subcells_lib.drawings(Cell("empty")), [[]])

        top = Cell("top")
        own = Shape("m1", Rect(0, 0, 100, 100), "a")
        flattened = Shape("m1", Rect(200, 0, 300, 100), "b", scope="flat")
        top.shapes = [own, flattened]

        sub_b = Cell("sub_b")
        sub_b.subcell = True
        sub_b_own = Shape("m1", Rect(0, 0, 50, 50), "c")
        sub_b_nested = Shape("m1", Rect(10, 10, 60, 60), "d", scope="inner")
        sub_b.shapes = [sub_b_own, sub_b_nested]
        sub_b.freeze()

        sub_a = Cell("sub_a")
        sub_a.subcell = True
        sub_a_own = Shape("m1", Rect(0, 0, 40, 40), "e")
        sub_a.shapes = [sub_a_own]
        sub_a.freeze()

        block = Cell("child_block")
        block.add("m1", Rect(0, 0, 80, 80), "f")
        block.freeze()

        # Place sub_b before sub_a to verify path-sorted order, plus a non-subcell block.
        top.place("z_sub", sub_b).move(1000, 0)
        top.place("a_sub", sub_a).move(500, 0)
        top.place("X1", block).move(2000, 0)

        self.assertEqual(
            subcells_lib.drawings(top),
            [
                [own],
                [flattened],
                [sub_a_own.transformed(Transform(500, 0))],
                [sub_b_own.transformed(Transform(1000, 0))],
                [sub_b_nested.transformed(Transform(1000, 0))],
            ],
        )


def _outcome(call: Callable[[], object]) -> object:
    """What `call` gives, or the type and words of what it raises."""
    try:
        return call()
    except Exception as error:  # noqa: BLE001
        return (type(error).__name__, str(error))


if __name__ == "__main__":
    rest = fixture_goldens.configured(sys.argv[1:])
    unittest.main(argv=[sys.argv[0], *rest])
