"""`finish`'s check of the same metal over a matched group's gates
(`same_metal`) and G13's keep-off over them, where the block's subcells draw
the group (stick_format.md, "Same metal"; decisions/routing.md, "A statement
of the same metal ..."): each drawing's gates recognised in the drawing that
drew them, the cell's own and its subcells' at any depth, and the group's
coverage measured under every drawing's metal.

matched_pair_case.py's pair, lowered from the graph kept as text
(testdata/matched_free.txtpb), is the subcell `pair`'s own drawing, which
owns the whole block, and the block's own layout places it alone in a row
of cells (depth 1), or places `outer`, which places `pair` so (depth 2).
x's column T crosses the pair's gates unless `pair` states the same metal
itself, as the plain graph's solve places it.

Two more cuts of the same graph: a block that places a child block whose
finger's nets map, through its ports, onto M1's, whose channel is no gate
of the group, though its metal counts (provenance); and a subcell that
draws the pair and its tap alone, below which the block draws M3 and x's
column T over the subcell's row, which the block's lowering steers off the
pair's gates where the block states the same metal (steering)."""

from __future__ import annotations

import unittest
from dataclasses import replace
from pathlib import Path

from ledare.layout import layout as layout_lib
from ledare.layout import matched_pair_case, techniques
from ledare.layout.cell import Cell, Shape, from_library
from ledare.layout.geometry import Rect
from ledare.layout.layout import (
    Layout,
    LayoutError,
    allow_unrelated_conductors,
    row,
    same_metal,
    tap,
)
from ledare.layout.routing import graph as core
from ledare.layout.routing import graph_texts
from ledare.layout.routing.lowered import apply_lowering, objects_of
from ledare.layout.rows import native, placement_pb2
from ledare.layout.stick.frontend import part_pb2
from ledare.pdk import pdk as pdks
from ledare.schematic.intents import moderate_match, precise_match

_FREE = Path(__file__).parent / "testdata" / "matched_free.txtpb"

# The block's ports, which cross every cut, as the subcells own it whole.
_PORTS = ("a", "b", "vss", "x")

_KEPT = same_metal("M1", "M2", coverage="none")

_WAIVED = allow_unrelated_conductors("M1", "M2", why="the pair's crossings measured")

_PDKS = ("gf180mcuD", "sky130A")


def _pair(
    pdk: pdks.Pdk, match: matched_pair_case.Match, stated: bool, waived: bool = False
) -> placement_pb2.Subcell:
    """The subcell `pair`: the pair's rows and their graph lowered, as its
    own drawing; where `stated`, stating the same metal of M1 and M2 and
    lowering with it, so that T stands off their gates, and else with T over
    them; where `waived`, waiving the keep-off of unrelated conductors over
    them itself (`_WAIVED`). It leaves m4 open, which its drawing doesn't
    use."""
    part = part_pb2.Part(name="pair", devices=["M1", "M2", "M3"], ports=list(_PORTS))
    layout, rows = matched_pair_case.placed(pdk, match, "cut", part)
    if waived:
        layout.state(_WAIVED)
    off: tuple[core.SameMetal, ...] = ()
    if stated:
        layout.state(_KEPT)
        off = (core.SameMetal(str(_KEPT), _KEPT.members, _KEPT.coverage),)
    graph = replace(graph_texts.read(_FREE), same_metals=off)
    apply_lowering(layout, graph, rows.pins, objects_of(rows))
    layout.leave_open("m4", why="the placer's metal over the pair's gates")
    cell = layout.finish()
    return placement_pb2.Subcell(part=part, cells=cell.library(pdk.name))


def _placing(
    pdk: pdks.Pdk,
    match: matched_pair_case.Match,
    subcell: placement_pb2.Subcell,
    part: part_pb2.Part | None = None,
) -> Layout:
    """The drawing of the block, or of the subcell of `part` where given,
    that places `subcell` alone in a row of cells, its pins copies of the
    subcell's, and m4 left open. A subcell copies only each pin's top
    500 nm: a copy of x's whole pin, a line beside the pair, would be its
    own G13's to widen over M2's gate, which no statement of its own keeps
    off, and which the block's coverage "none" would then refuse."""
    block = matched_pair_case.block(pdk, match, "cut")
    layout = Layout(block, pdk, subcells=[subcell], part=part)
    rows = layout.place_rows(native.instances(subcell.part.name, name="sub"))
    for key, pin in rows.pins.items():
        if key.startswith(f"sub.{subcell.part.name}.") and pin.net in _PORTS:
            r = pin.rect
            rect = r if part is None else Rect(r.x0, max(r.y0, r.y1 - 500), r.x1, r.y1)
            layout.add(pin.layer, rect, pin.net)
            layout.pin(pin.net, pin.layer, rect)
    layout.leave_open("m4", why="the placer's metal over the pair's gates")
    return layout


def _block(
    pdk_name: str,
    depth: int,
    *,
    stated: bool = True,
    match: matched_pair_case.Match = moderate_match,
    waived: bool = False,
) -> Layout:
    """The block's own layout, unfinished, that places `pair` at `depth`, 1
    or 2, on `pdk_name`, `pair` stating the same metal where `stated`, and
    waiving the keep-off of unrelated conductors over M1 and M2 where
    `waived`."""
    pdk = matched_pair_case.drawn_cuts_pdk(pdk_name)
    subcell = _pair(pdk, match, stated, waived)
    if depth == 2:
        part = part_pb2.Part(
            name="outer",
            devices=["M1", "M2", "M3"],
            subcells=["pair"],
            ports=list(_PORTS),
        )
        cell = _placing(pdk, match, subcell, part).finish()
        subcell = placement_pb2.Subcell(part=part, cells=cell.library(pdk.name))
    return _placing(pdk, match, subcell)


def _subcell_gates(layout: Layout) -> dict[str, list[Rect]]:
    """M1's and M2's gates where the block's subcell stands them, read in
    the subcell's own cell, flattened, its scopes' shapes among it."""
    (instance,) = layout.cell.instances
    return techniques.gates(
        [s.transformed(instance.transform) for s in instance.cell.shapes],
        _KEPT,
        layout._mosfets(),
    )


# The nodes of matched_free.txtpb that the pair and its tap own, which the
# subcell `pair` of the steering cut draws; the rest, M3's and x's, the
# block's, M3's strap to the block's own tap, which stands below the subcell.
_TAP_PINS = ("vss.rail.0", "vss.rail.1", "vss.rail.2", "vss.rail.pin")


def _split(stated: bool) -> tuple[core.Graph, core.Graph]:
    """matched_free.txtpb cut in two: the subcell's graph, the pair's
    diodes and straps to its tap, exporting a, b and vss; and the block's,
    M3's diode and strap to the block's own tap, a join on m2 from that tap
    up to the subcell's pin of vss, and x from M3's drain up the column T,
    between M3's row and the block's tap, to the top edge, over the
    subcell, with the same metal of M1 and M2 where `stated`."""
    free = graph_texts.read(_FREE)
    own = {
        n.name for n in free.nodes if n.name.startswith("pair.") or n.name in _TAP_PINS
    }
    subcell = core.Graph(
        tuple(n for n in free.nodes if n.name in own),
        tuple(s for s in free.segments if s.start in own and s.end in own),
        exports=tuple(e for e in free.exports if e.net != "x"),
    )
    join = (
        core.Pin("vss.rail.join", "vss.rail"),
        core.Via("vss.join.low", "m1", "m2", at="vss.rail.join"),
        core.Pin("sub.vss", "sub.pair.vss"),
        core.Via("vss.join.high", "m1", "m2", at="sub.vss"),
    )
    block = replace(
        free,
        nodes=(*(n for n in free.nodes if n.name not in own), *join),
        segments=(
            *(s for s in free.segments if not (s.start in own and s.end in own)),
            core.Segment("vss.join", "m2", "vss.join.low", "vss.join.high", "up"),
        ),
        exports=tuple(e for e in free.exports if e.net == "x"),
        same_metals=(
            (core.SameMetal(str(_KEPT), _KEPT.members, _KEPT.coverage),)
            if stated
            else ()
        ),
    )
    return subcell, block


def _steered(pdk_name: str, stated: bool) -> Layout:
    """The steering cut on `pdk_name`, the block's graph lowered, unfinished:
    the subcell `pair`, the pair over its tap, which leaves m2 to m4 open,
    placed in a row of cells 1 um above the block's own tap of vss, M3's row
    1 um below that, the subcell's pins of a, b and vss copied as the
    block's; the block stating the same metal of M1 and M2 where `stated`."""
    pdk = matched_pair_case.drawn_cuts_pdk(pdk_name)
    block = matched_pair_case.block(pdk, moderate_match, "steered")
    graph, outer = _split(stated)
    part = part_pb2.Part(name="pair", devices=["M1", "M2"], ports=["a", "b", "vss"])
    drawing = Layout(block, pdk, part=part)
    rows = drawing.place_rows(
        row("M1 M2", name="pair", sd="down"), tap("vss", name="vss"), gaps=[0]
    )
    apply_lowering(drawing, graph, rows.pins, objects_of(rows))
    drawing.leave_open("m2", "m3", "m4", why="the block's join of vss and column T")
    cell = drawing.finish()
    subcell = placement_pb2.Subcell(part=part, cells=cell.library(pdk.name))
    layout = Layout(block, pdk, subcells=[subcell])
    rows = layout.place_rows(
        native.instances("pair", name="sub"),
        tap("vss", name="vss"),
        row("M3", name="lower", sd="up"),
        gaps=[1000, 1000],
    )
    for key, contact in rows.pins.items():
        if key.startswith("sub.pair."):
            layout.add(contact.layer, contact.rect, contact.net)
            layout.pin(contact.net, contact.layer, contact.rect)
    if stated:
        layout.state(_KEPT)
    apply_lowering(layout, outer, rows.pins, objects_of(rows))
    return layout


class SubcellGatesTest(unittest.TestCase):
    def test_a_blocks_same_metal_over_its_subcells_gates_finishes(self) -> None:
        # Before, `finish` read the cell's own shapes alone, and found "M1
        # has 0 of its 2 fingers in the cell".
        for pdk_name in _PDKS:
            for depth in (1, 2):
                with self.subTest(pdk=pdk_name, depth=depth):
                    layout = _block(pdk_name, depth)
                    layout.state(_KEPT)
                    layout.finish()

    def test_metal_that_the_block_draws_over_a_subcells_gate_is_refused(
        self,
    ) -> None:
        for depth in (1, 2):
            with self.subTest(depth=depth):
                layout = _block("gf180mcuD", depth)
                layout.state(_KEPT)
                gate = _subcell_gates(layout)["M2"][0]
                layout.add("m4", gate, "a")
                with self.assertRaisesRegex(
                    LayoutError,
                    r'same_metal\("M1", "M2", coverage="none"\): m4 of a over 50 % '
                    "of M2's gate area",
                ):
                    layout.finish()

    def test_a_subcells_own_metal_over_a_gate_is_refused_by_the_blocks_none(
        self,
    ) -> None:
        # `pair` states nothing, so its T crosses the gates: the group's
        # coverage is every drawing's metal, which the block's "none"
        # refuses, though the block draws none of it.
        for depth in (1, 2):
            with self.subTest(depth=depth):
                layout = _block("gf180mcuD", depth, stated=False)
                layout.state(_KEPT)
                with self.assertRaisesRegex(
                    LayoutError,
                    r'same_metal\("M1", "M2", coverage="none"\): m3 of x over',
                ):
                    layout.finish()

    def test_g13_keeps_off_a_subcells_gates_of_a_stated_group(self) -> None:
        for pdk_name in _PDKS:
            for depth in (1, 2):
                with self.subTest(pdk=pdk_name, depth=depth):
                    layout = _block(pdk_name, depth)
                    self.assertEqual(layout._kept_off_gates(), [])
                    layout.state(_KEPT)
                    gates = _subcell_gates(layout)
                    self.assertEqual([len(g) for g in gates.values()], [2, 2])
                    self.assertEqual(
                        sorted(k.rect for k in layout._kept_off_gates()),
                        sorted(g for c in gates.values() for g in c),
                    )

    def test_g13_keeps_off_a_subcells_gates_of_a_group_without_unrelated_conductors(
        self,
    ) -> None:
        # The precise group asks for no unrelated conductors: each gate is
        # kept off with its member's nets, though no statement names it. On
        # gf180mcuD, where `pair`'s T fits between the gates.
        for depth in (1, 2):
            with self.subTest(depth=depth):
                layout = _block("gf180mcuD", depth, match=precise_match)
                gates = _subcell_gates(layout)
                found = {k.rect: k.nets for k in layout._kept_off_gates()}
                self.assertEqual(
                    found,
                    {
                        **{g: frozenset({"a", "vss"}) for g in gates["M1"]},
                        **{g: frozenset({"b", "vss"}) for g in gates["M2"]},
                    },
                )

    def test_g13_adds_the_blocks_metal_over_a_group_that_the_block_waives(
        self,
    ) -> None:
        # The block copies x's whole pin of `pair`, a line beside the pair,
        # which G13 widens over M2's gate, on x, no terminal of M2's, where
        # the block's own waiver names the group, and not where it doesn't.
        # Of the same metal, which a waiver doesn't free, it keeps every
        # net off the gates still.
        for waived in (False, True):
            with self.subTest(waived=waived):
                layout = _block("gf180mcuD", 1, match=precise_match)
                gates = _subcell_gates(layout)
                if waived:
                    layout.state(_WAIVED)
                kept = layout._kept_off_gates()
                self.assertEqual(len(kept), 0 if waived else 4)
                cell = layout.finish()
                self.assertEqual(bool(_unrelated_strips(cell, gates)), waived)
        layout = _block("gf180mcuD", 1, match=precise_match)
        layout.state(_WAIVED, _KEPT)
        gates = _subcell_gates(layout)
        self.assertEqual(
            {k.rect: k.nets for k in layout._kept_off_gates()},
            {g: frozenset() for c in gates.values() for g in c},
        )
        self.assertEqual(_unrelated_strips(layout.finish(), gates), [])

    def test_a_subcells_waiver_frees_none_of_the_blocks_metal(self) -> None:
        # `pair` waives the group in its own drawing, which covers its own
        # metal alone: the block, which doesn't, keeps its own off the
        # gates, at either depth.
        for depth in (1, 2):
            with self.subTest(depth=depth):
                layout = _block(
                    "gf180mcuD", depth, stated=False, match=precise_match, waived=True
                )
                gates = _subcell_gates(layout)
                self.assertEqual(
                    sorted(k.rect for k in layout._kept_off_gates()),
                    sorted(g for c in gates.values() for g in c),
                )
                self.assertEqual(_unrelated_strips(layout.finish(), gates), [])

    def test_a_placed_blocks_finger_is_no_gate_of_the_group_though_its_metal_counts(
        self,
    ) -> None:
        # A block's cell, X1, the plain `pair`'s, placed where `pair` stands:
        # its fingers' nets, a, b and vss, are the cell's own names, as a
        # child's ports joined to a, b and vss would give them, so that a
        # recognition of the flat cell would take its fingers for M1's and
        # M2's. The drawings leave it out, two fingers each; its T, on x,
        # crosses the gates, and counts.
        layout = _block("gf180mcuD", 1)
        (instance,) = layout.cell.instances
        expected = _subcell_gates(layout)
        child = from_library(_pair(layout.pdk, moderate_match, False).cells)
        child.subcell = False
        placed = layout.cell.place("X1", child)
        placed.transform = instance.transform
        drawings = layout_lib._drawings(layout.cell)
        self.assertEqual(
            sum(len(d) for d in drawings),
            len(layout.cell.shapes) + len(instance.cell.shapes),
        )
        gates = techniques.drawn_gates(drawings, _KEPT, layout._mosfets())
        self.assertEqual(gates, expected)
        metal = [s for d in drawings for s in d] + [
            s.transformed(placed.transform) for s in child.shapes
        ]
        (problem,) = techniques.covered_gates(
            drawings, metal, [_KEPT], layout._mosfets()
        )
        self.assertRegex(problem, r"^same_metal\(.*\): m3 of x over")
        self.assertNotIn("fingers", problem)
        # Recognised flat, as one drawing, the child's fingers pass for the
        # members'.
        flat = techniques.drawn_gates([metal], _KEPT, layout._mosfets())
        self.assertEqual([len(g) for g in flat.values()], [4, 4])

    def test_the_blocks_lowering_steers_its_column_off_a_subcells_gates(
        self,
    ) -> None:
        # Unstated, the solve stands T over the pair, as the leaf's plain
        # graph does (matched_gates_test); stated, the block's lowering
        # finds the subcell's gates among the shapes drawn before it and
        # keeps T off them, and the block finishes.
        for pdk_name in _PDKS:
            with self.subTest(pdk=pdk_name):
                plain = _steered(pdk_name, False)
                gates = [g for c in _subcell_gates(plain).values() for g in c]
                self.assertEqual(len(gates), 4)
                self.assertTrue(
                    any(c.overlaps(g) for c in _column(plain) for g in gates)
                )
                kept = _steered(pdk_name, True)
                gates = [g for c in _subcell_gates(kept).values() for g in c]
                self.assertFalse(
                    any(c.overlaps(g) for c in _column(kept) for g in gates)
                )
                kept.finish()


def _unrelated_strips(cell: Cell, gates: dict[str, list[Rect]]) -> list[Shape]:
    """The relaxed strips that `cell`'s own drawing's G13 added (scope "")
    over a gate of `gates`, M1's or M2's, of another net than the
    member's own, a, b or vss."""
    nets = {"M1": {"a", "vss"}, "M2": {"b", "vss"}}
    return [
        s
        for s in cell.shapes
        if s.relaxed_strip
        and not s.scope
        and any(
            s.net not in nets[member] and s.rect.overlaps(g)
            for member, rects in gates.items()
            for g in rects
        )
    ]


def _column(layout: Layout) -> list[Rect]:
    """x's m3, T, that the block's own lowering drew."""
    return [s.rect for s in layout.cell.shapes if s.net == "x" and s.layer == "m3"]


if __name__ == "__main__":
    unittest.main()
