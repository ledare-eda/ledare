"""Tests of layouts of blocks of blocks: what a parent's checks find
between the cells that it places, which neither child's own check sees.
Its fixtures place their children by the cells' own `Cell.place`."""

from __future__ import annotations

import unittest
from typing import Any

from ledare import units, units_pb2
from ledare.layout import child_cells, relaxed_rules
from ledare.layout import layout as layout_library
from ledare.layout.cell import Cell, EndPadOutcome, Shape
from ledare.layout.layout import (
    Layout,
    LayoutGenerator,
    Rect,
    layout,
    no_end_pads,
    no_notch_fill,
)
from ledare.layout.tech import Tech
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


@generator(parameters=units_pb2.Length, ports=[inout("p", no_connect=True)])
def landed(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """A port and nothing else, whose layout is a rail on a via."""


@layout(schematic=landed)
def landed_layout(p: units_pb2.Length, layout: Layout) -> None:
    """An m1 rail of p 500 nm wide, whose end lands on a via of two cuts up
    to m2, its pin at its far end, which keeps no end pad on m1 by the
    block's own statement (layout_test.py's
    test_g13_direct_via_end_pad_uses_existing_rail), and a marker, which no
    rule of these holds, to give the cell its box, leaving every layer that
    the PDK fills open."""
    layout.leave_open(
        *(f.layer for f in layout.pdk.descriptor.verification.fill.layers),
        why="a test's block, whose parent lands on its via",
    )
    layout.add("res_mk", Rect(-2000, -2000, 2000, 2000))
    layout.add("m1", Rect(-1500, -250, 1500, 250), "p")
    layout.pin("p", "m1", Rect(-1500, -250, -1000, 250))
    layout.state(no_end_pads("p", layers="m1", why="the block's"))
    layout.via("p", 1200, 0, "m1", "m2", cuts=2, along="x")


@generator(parameters=units_pb2.Length, ports=[inout("p")])
def lands(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """The landed block, whose via its parent lands on."""
    netlist.add("X1", landed(units.um(1), pdk), p="p")


@layout(schematic=lands)
def lands_layout(p: units_pb2.Length, layout: Layout) -> None:
    """The block placed, and an m2 line of p 280 nm wide of the parent's
    own that ends on the block's via from the right, its pin at its far
    end; the parent states that p's m1, the block's metal alone, keeps no
    end pads."""
    placed = layout.cell.place(
        "X1", layout.children.cell("X1", layout.schematic.instance("X1"), layout.pdk)
    )
    cuts = [
        placed.transform.rect(s.rect) for s in placed.cell.shapes if s.layer == "via1"
    ]
    box = Rect.bounding(cuts)
    line = Rect(box.x0, box.cy - 140, box.x1 + 3000, box.cy + 140)
    layout.add("m2", line, "p")
    layout.pin("p", "m2", Rect(line.x1 - 500, line.y0, line.x1, line.y1))
    layout.state(no_end_pads("p", layers="m1", why="the parent's"))


@generator(parameters=units_pb2.Length, ports=[inout("p", no_connect=True)])
def railed(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """A port and nothing else, whose layout is a narrow rail."""


@layout(schematic=railed)
def railed_layout(p: units_pb2.Length, layout: Layout) -> None:
    """An m1 rail of p 440 nm wide, wider than a via's own landing, which
    so leaves its end an end, its pin at its far left end, whose right end
    its parent's via lands on, and a marker, which no rule of
    these holds, to give the cell its box, leaving every layer that the
    PDK fills open."""
    layout.leave_open(
        *(f.layer for f in layout.pdk.descriptor.verification.fill.layers),
        why="a test's block, whose parent's via lands on its rail",
    )
    layout.add("res_mk", Rect(-2000, -2000, 2000, 2000))
    layout.add("m1", Rect(-1500, -220, 1340, 220), "p")
    layout.pin("p", "m1", Rect(-1500, -220, -1000, 220))


@generator(parameters=units_pb2.Length, ports=[inout("p")])
def rails(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """The railed block, on whose rail its parent's via lands."""
    netlist.add("X1", railed(units.um(1), pdk), p="p")


def _railed_via(layout: Layout) -> None:
    """The railed block placed, and a via of the parent's own from m1 to m2
    on the end of the block's rail, its m1 pad along the rail, which so
    leaves the rail's end an end, its m2 line leading away to its pin."""
    layout.cell.place(
        "X1", layout.children.cell("X1", layout.schematic.instance("X1"), layout.pdk)
    )
    layout.via("p", 1200, 0, "m1", "m2", horizontal={"m1": True})
    line = Rect(1070, -140, 4000, 140)
    layout.add("m2", line, "p")
    layout.pin("p", "m2", Rect(line.x1 - 500, line.y0, line.x1, line.y1))


@layout(schematic=rails)
def rails_layout(p: units_pb2.Length, layout: Layout) -> None:
    """The parent's via on the block's rail (`_railed_via`); the parent
    states that p's m1 keeps no end pads."""
    _railed_via(layout)
    layout.state(no_end_pads("p", layers="m1", why="the parent's"))


@layout(schematic=rails)
def mixed_rails_layout(p: units_pb2.Length, layout: Layout) -> None:
    """The parent's via on the block's rail (`_railed_via`), and a strip of
    p's m1 of the parent's own over the rail where the end-pad reading
    takes its line, 520 nm across, wider than the rail, so that both
    drawings draw the end; the parent states that p's m1 keeps no end
    pads."""
    _railed_via(layout)
    layout.add("m1", Rect(400, -260, 800, 260), "p")
    layout.state(no_end_pads("p", layers="m1", why="the parent's"))


@layout(schematic=rails)
def filled_rails_layout(p: units_pb2.Length, layout: Layout) -> None:
    """The parent's via on the block's rail (`_railed_via`), and p's m1 of
    the parent's own above the rail's end, 230 nm from the rail and nearer
    the pad that its end takes, joined to the rail far from it, so that the
    pad leaves a notch that a fill closes; the parent states, alone, that
    p's m1 pads take no fill."""
    _railed_via(layout)
    layout.add("m1", Rect(-800, 0, -500, 730), "p")
    layout.add("m1", Rect(-800, 450, 1400, 730), "p")
    layout.state(no_notch_fill("p", layers="m1", why="the parent's fill"))


@generator(parameters=units_pb2.Length, ports=[inout("p"), inout("q", no_connect=True)])
def crowded_rails(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """The railed block, on whose rail its parent's via lands, and a net q
    of the parent's own."""
    netlist.add("X1", railed(units.um(1), pdk), p="p")


@layout(schematic=crowded_rails)
def crowded_rails_layout(p: units_pb2.Length, layout: Layout) -> None:
    """The parent's via on the block's rail (`_railed_via`), and q's m1 wire
    above it, at m1's least space from the rail, too near for the pad that
    the rail's end takes."""
    _railed_via(layout)
    wire = Rect(500, 450, 2000, 730)
    layout.add("m1", wire, "q")
    layout.pin("q", "m1", wire)


class PlacedLandingTest(unittest.TestCase):
    def test_a_parent_explains_the_landing_that_it_draws_alone(self) -> None:
        """A parent's m2 lands on a placed block's via, whose m1 is the
        block's alone, and which the block keeps unpadded by its own
        statement: the parent's finishing reads the block's m1 end there,
        which it may pad where it has room, but its own statement of m1
        gives it no reason, as the parent draws no m1 there."""
        pdk = pdk_lib.load("gf180mcuD")
        cell = child_cells.draw(lands_layout, units.um(1), pdk, [landed_layout]).cell
        (placed,) = cell.instances
        block = {
            o.metal: o.statement_why
            for o in placed.cell.end_pad_outcomes
            if o.cut.layer == "via1"
        }
        self.assertEqual(block.get("m1"), "the block's")
        cuts = {
            placed.transform.rect(s.rect)
            for s in placed.cell.shapes
            if s.layer == "via1"
        }
        theirs = [o for o in cell.end_pad_outcomes if o.cut.rect in cuts]
        self.assertIn("m1", {o.metal for o in theirs})
        self.assertEqual(
            [o.statement_why for o in theirs if o.statement_why], [], theirs
        )


class OwnViaOnABlocksRailTest(unittest.TestCase):
    """A parent's own via lands on a placed block's narrow m1 rail, at its
    end: the end is the rail's, which the block draws, so no statement of
    the parent's gives it a reason, though the cut is the parent's."""

    def _theirs(self, layout_generator: LayoutGenerator[Any]) -> list[EndPadOutcome]:
        """The parent's outcomes at its via on m1, as `layout_generator`
        draws it on gf180mcuD."""
        pdk = pdk_lib.load("gf180mcuD")
        cell = child_cells.draw(
            layout_generator, units.um(1), pdk, [railed_layout]
        ).cell
        own = [s.rect for s in cell.shapes if s.layer == "via1" and not s.relaxed_strip]
        self.assertTrue(own)
        theirs = [
            o for o in cell.end_pad_outcomes if o.cut.rect in own and o.metal == "m1"
        ]
        self.assertTrue(theirs)
        return theirs

    def test_a_parents_statement_explains_not_the_blocks_rail(self) -> None:
        # Its `no_end_pads` gives no reason, and the end, the block's,
        # says its direction, along x, as the sign-off finds it by the
        # block's metal (`Layout._relax`).
        theirs = self._theirs(rails_layout)
        self.assertEqual([o.statement_why for o in theirs if o.statement_why], [])
        self.assertEqual({o.along for o in theirs}, {"x"})

    def test_an_end_that_both_draw_is_not_the_parents_alone(self) -> None:
        # The parent's strip stands with the rail where the reading takes
        # the line: the end is both drawings', so the parent's statement
        # gives it no reason either.
        theirs = self._theirs(mixed_rails_layout)
        self.assertEqual([o.statement_why for o in theirs if o.statement_why], [])

    def test_a_parents_fill_statement_explains_not_the_blocks_rail(self) -> None:
        # The pad leaves a notch beside the parent's metal, which a fill
        # closes; the parent's `no_notch_fill`, stated alone, keeps it out
        # not, as the end is the block's: the pad is drawn, with its fill.
        theirs = self._theirs(filled_rails_layout)
        self.assertEqual([o.statement_why for o in theirs if o.statement_why], [])
        self.assertNotIn(relaxed_rules.STATED_FILL, {o.blocker for o in theirs})
        self.assertEqual([(o.drawn, o.blocker) for o in theirs], [(True, "")])

    def test_a_blocked_end_of_the_blocks_says_its_direction(self) -> None:
        # q's wire leaves the rail's end no room for its pad: the parent
        # records the blocker it measured, along x, the end's direction.
        theirs = self._theirs(crowded_rails_layout)
        self.assertEqual(
            [(o.drawn, bool(o.blocker), o.along) for o in theirs], [(False, True, "x")]
        )


class DrawnLandingsTest(unittest.TestCase):
    def test_a_line_at_a_cut_is_the_drawing_that_draws_it(self) -> None:
        """At a cut, the cell's own via's or a placed block X1's alike, the
        end-pad reading's two lines: X1's m1 along y, and the cell's own m1
        along x, which stands at the station past the cut from which the
        reading takes it. The cell's line is its own, and X1's carries X1's
        path, so that no statement of the cell's covers it; where X1's metal
        stands with the cell's at the station too, the line is X1's as well.
        By the metal alone, as the relaxed enclosures read a landing, both
        drawings' m1 meet the cut, and both landings are X1's; with the
        cell's metal on m2 alone, they are X1's; and with no metal known,
        each is as read."""
        tech = Tech(pdk_lib.load("gf180mcuD"))
        cut = Shape("via1", Rect(-130, -130, 130, 130), "p")
        theirs = Shape("m1", Rect(-140, -1000, 140, 190), "p")
        ours = Shape("m1", Rect(-130, -140, 1000, 140), "p")
        read = relaxed_rules.end_pad_candidates_at_cut

        def scopes(
            drawn: dict[tuple[str, str], list[tuple[str, Rect]]], directed: bool
        ) -> list[tuple[str, str]]:
            landings = layout_library._drawn_landings(read, drawn, directed)
            return sorted(
                ("y" if line.rect.height > line.rect.width else "x", line.scope)
                for line, _ in landings(tech, cut, [cut, theirs, ours])
            )

        both = {("m1", "p"): [("X1", theirs.rect), ("", ours.rect)]}
        self.assertEqual(scopes(both, True), [("x", ""), ("y", "X1")])
        self.assertEqual(scopes(both, False), [("x", "X1"), ("y", "X1")])
        mixed = {("m1", "p"): [("X1", theirs.rect), ("X1", ours.rect), ("", ours.rect)]}
        self.assertEqual(scopes(mixed, True), [("x", "X1"), ("y", "X1")])
        on_m2 = {("m1", "p"): [("X1", theirs.rect)], ("m2", "p"): [("", ours.rect)]}
        self.assertEqual(scopes(on_m2, False), [("x", "X1"), ("y", "X1")])
        self.assertEqual(scopes({}, True), [("x", ""), ("y", "")])


class OwnShapesByDrawingTest(unittest.TestCase):
    def test_a_copy_of_a_placed_cells_pin_is_that_cells(self) -> None:
        """A shape of the cell's own that another drawing's is, a
        `pass_through`'s copy of X1's pin (`Layout.pass_pin`), stands at
        that drawing's path among the cell's shapes by instance, as X1's
        own do, so that G13's checks of pairs and of the lines at a cut
        take it as X1's; the cell's own at ""."""
        block = Netlist().build("copies", [inout("p", no_connect=True)])
        cell = Cell("copies")
        cell.add("m3", Rect(0, 0, 280, 1000), "p")
        cell.add("m3", Rect(1000, 0, 1280, 1000), "p", scope="X1")
        self.assertEqual(
            [
                (path, shape.rect.x0)
                for path, shape in layout_library._flat_by_instance(cell, block)
            ],
            [("", 0), ("X1", 1000)],
        )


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
