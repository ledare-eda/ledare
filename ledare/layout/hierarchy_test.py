"""Tests of layouts of blocks of blocks: what a parent's checks find
between the cells that it places, which neither child's own check sees.
Its fixtures place their children by the cells' own `Cell.place`, and write
their shapes, a via's among them, into their cells directly, as the shapes
that a check is held to stand exactly where the test puts them; each
child's finished cell is given to its parent as data, by its module."""

from __future__ import annotations

import unittest
from collections.abc import Callable

from ledare import units, units_pb2
from ledare.layout import cell_pb2, relaxed_rules
from ledare.layout import layout as layout_library
from ledare.layout.cell import Cell, EndPadOutcome, Instance, Shape
from ledare.layout.child_cells import ChildCell, ChildCells
from ledare.layout.devices import primitives
from ledare.layout.layout import Layout, Rect, no_end_pads, no_notch_fill
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.schematic import Block, Netlist, generator, inout


def _add(layout: Layout, layer: str, rect: Rect, net: str = "") -> None:
    """`rect` on `layer` of `net` written into `layout`'s cell, as a block
    draws a shape of its own."""
    layout.cell.add(layer, rect, net, cell_pb2.Shape.BLOCK)


def _via(
    layout: Layout,
    net: str,
    x: int,
    y: int,
    *,
    cuts: int = 1,
    along: str = "x",
    horizontal: dict[str, bool] | None = None,
) -> None:
    """A via of `net` from m1 to m2 at (x, y), `cuts` cuts in a row along
    `along`, its pads long along x on the conductors that `horizontal`
    says, written into `layout`'s cell as its routing's, as direct
    drawing drew one (`primitives.via`, `row_regions`)."""
    tech = layout.tech
    regions = primitives.row_regions(tech, "m1", "m2", cuts, along)
    for shape in primitives.via(
        tech, "m1", "m2", x, y, net, horizontal, regions=regions
    ):
        layout.cell.add(shape.layer, shape.rect, shape.net, cell_pb2.Shape.GENERATED)


def _open(layout: Layout, why: str) -> None:
    """Leaves every layer that the PDK fills open."""
    layout.leave_open(
        *(f.layer for f in layout.pdk.descriptor.verification.fill.layers), why=why
    )


def _children(child: Layout, pdk: pdk_lib.Pdk) -> ChildCells:
    """`child`'s finished cells, given to a parent as data, by the
    schematic generator and the parameters that made the child, 1 um, as
    the build gives a parent the cells that its child's layout action
    drew."""
    origin = child.schematic.origin
    assert origin is not None
    library = child.cell.library(pdk.name)
    return ChildCells(
        [ChildCell(origin.generator, origin.parameters, library, "the test's child")]
    )


def _placed(layout: Layout, name: str) -> Instance:
    """`layout`'s child `name` placed, its cell as given."""
    return layout.cell.place(
        name, layout.children.cell(name, layout.schematic.instance(name), layout.pdk)
    )


@generator(parameters=units_pb2.Length, ports=[inout("p", no_connect=True)])
def strip(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """A port and nothing else, whose layout is one m3 wire."""


def strip_layout(pdk: pdk_lib.Pdk) -> Layout:
    """An m3 wire 400 nm wide, wider than G13 widens a wire of the least
    width to, 3 um long, its pin, and a marker, which no rule of these
    holds, to give the cell its box, leaving every layer that the PDK
    fills open, so that its box may overlap another's; finished."""
    layout = Layout(strip(units.um(1), pdk), pdk)
    _open(layout, "a test's strips, whose boxes overlap")
    _add(layout, "res_mk", Rect(-1000, -1000, 1400, 4000))
    _add(layout, "m3", Rect(0, 0, 400, 3000), "p")
    layout.cell.pin("p", "m3", Rect(0, 0, 400, 500))
    layout.finish()
    return layout


@generator(parameters=units_pb2.Length, ports=[inout("a"), inout("b")])
def strips(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """Two strips on nets of their own."""
    netlist.add("X1", strip(units.um(1), pdk), p="a")
    netlist.add("X2", strip(units.um(1), pdk), p="b")


def strips_layout(gap: int, pdk: pdk_lib.Pdk) -> Layout:
    """The strips' wires `gap` nm apart, their boxes overlapping, the
    second's 2 um higher, so that the wires run side by side for 1 um, and
    the parent's pins on wires of its own over the strips' far ends;
    finished."""
    layout = Layout(strips(units.nm(gap), pdk), pdk, _children(strip_layout(pdk), pdk))
    first, second = _placed(layout, "X1"), _placed(layout, "X2")
    second.place(left=first.bbox.x0 + 400 + gap, bottom=first.bbox.y0 + 2000)
    for net, instance, y in (("a", first, 0), ("b", second, 2500)):
        # The wire stands 1 um inside the strip's marker.
        x0, y0 = instance.bbox.x0 + 1000, instance.bbox.y0 + 1000 + y
        rect = Rect(x0, y0, x0 + 400, y0 + 500)
        _add(layout, "m3", rect, net)
        layout.cell.pin(net, "m3", rect)
    layout.finish()
    return layout


@generator(parameters=units_pb2.Length, ports=[inout("p", no_connect=True)])
def landed(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """A port and nothing else, whose layout is a rail on a via."""


def landed_layout(pdk: pdk_lib.Pdk) -> Layout:
    """An m1 rail of p 500 nm wide, whose end lands on a via of two cuts up
    to m2, its pin at its far end, which keeps no end pad on m1 by the
    block's own statement (layout_test.py's
    test_g13_direct_via_end_pad_uses_existing_rail), and a marker, which no
    rule of these holds, to give the cell its box, leaving every layer that
    the PDK fills open; finished."""
    layout = Layout(landed(units.um(1), pdk), pdk)
    _open(layout, "a test's block, whose parent lands on its via")
    _add(layout, "res_mk", Rect(-2000, -2000, 2000, 2000))
    _add(layout, "m1", Rect(-1500, -250, 1500, 250), "p")
    layout.cell.pin("p", "m1", Rect(-1500, -250, -1000, 250))
    layout.state(no_end_pads("p", layers="m1", why="the block's"))
    _via(layout, "p", 1200, 0, cuts=2, along="x")
    layout.finish()
    return layout


@generator(parameters=units_pb2.Length, ports=[inout("p")])
def lands(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """The landed block, whose via its parent lands on."""
    netlist.add("X1", landed(units.um(1), pdk), p="p")


def lands_layout(pdk: pdk_lib.Pdk) -> Layout:
    """The block placed, and an m2 line of p 280 nm wide of the parent's
    own that ends on the block's via from the right, its pin at its far
    end; the parent states that p's m1, the block's metal alone, keeps no
    end pads; finished."""
    layout = Layout(lands(units.um(1), pdk), pdk, _children(landed_layout(pdk), pdk))
    placed = _placed(layout, "X1")
    cuts = [
        placed.transform.rect(s.rect) for s in placed.cell.shapes if s.layer == "via1"
    ]
    box = Rect.bounding(cuts)
    line = Rect(box.x0, box.cy - 140, box.x1 + 3000, box.cy + 140)
    _add(layout, "m2", line, "p")
    layout.cell.pin("p", "m2", Rect(line.x1 - 500, line.y0, line.x1, line.y1))
    layout.state(no_end_pads("p", layers="m1", why="the parent's"))
    layout.finish()
    return layout


@generator(parameters=units_pb2.Length, ports=[inout("p", no_connect=True)])
def railed(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """A port and nothing else, whose layout is a narrow rail."""


def railed_layout(pdk: pdk_lib.Pdk) -> Layout:
    """An m1 rail of p 440 nm wide, wider than a via's own landing, which
    so leaves its end an end, its pin at its far left end, whose right end
    its parent's via lands on, and a marker, which no rule of
    these holds, to give the cell its box, leaving every layer that the
    PDK fills open; finished."""
    layout = Layout(railed(units.um(1), pdk), pdk)
    _open(layout, "a test's block, whose parent's via lands on its rail")
    _add(layout, "res_mk", Rect(-2000, -2000, 2000, 2000))
    _add(layout, "m1", Rect(-1500, -220, 1340, 220), "p")
    layout.cell.pin("p", "m1", Rect(-1500, -220, -1000, 220))
    layout.finish()
    return layout


@generator(parameters=units_pb2.Length, ports=[inout("p")])
def rails(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """The railed block, on whose rail its parent's via lands."""
    netlist.add("X1", railed(units.um(1), pdk), p="p")


def _railed_via(block: Block, pdk: pdk_lib.Pdk) -> Layout:
    """`block`'s layout: the railed block placed, and a via of the
    parent's own from m1 to m2 on the end of the block's rail, its m1 pad
    along the rail, which so leaves the rail's end an end, its m2 line
    leading away to its pin."""
    layout = Layout(block, pdk, _children(railed_layout(pdk), pdk))
    _placed(layout, "X1")
    _via(layout, "p", 1200, 0, horizontal={"m1": True})
    line = Rect(1070, -140, 4000, 140)
    _add(layout, "m2", line, "p")
    layout.cell.pin("p", "m2", Rect(line.x1 - 500, line.y0, line.x1, line.y1))
    return layout


def rails_layout(pdk: pdk_lib.Pdk) -> Layout:
    """The parent's via on the block's rail (`_railed_via`); the parent
    states that p's m1 keeps no end pads; finished."""
    layout = _railed_via(rails(units.um(1), pdk), pdk)
    layout.state(no_end_pads("p", layers="m1", why="the parent's"))
    layout.finish()
    return layout


def mixed_rails_layout(pdk: pdk_lib.Pdk) -> Layout:
    """The parent's via on the block's rail (`_railed_via`), and a strip of
    p's m1 of the parent's own over the rail where the end-pad reading
    takes its line, 520 nm across, wider than the rail, so that both
    drawings draw the end; the parent states that p's m1 keeps no end
    pads; finished."""
    layout = _railed_via(rails(units.um(1), pdk), pdk)
    _add(layout, "m1", Rect(400, -260, 800, 260), "p")
    layout.state(no_end_pads("p", layers="m1", why="the parent's"))
    layout.finish()
    return layout


def filled_rails_layout(pdk: pdk_lib.Pdk) -> Layout:
    """The parent's via on the block's rail (`_railed_via`), and p's m1 of
    the parent's own above the rail's end, 230 nm from the rail and nearer
    the pad that its end takes, joined to the rail far from it, so that the
    pad leaves a notch that a fill closes; the parent states, alone, that
    p's m1 pads take no fill; finished."""
    layout = _railed_via(rails(units.um(1), pdk), pdk)
    _add(layout, "m1", Rect(-800, 0, -500, 730), "p")
    _add(layout, "m1", Rect(-800, 450, 1400, 730), "p")
    layout.state(no_notch_fill("p", layers="m1", why="the parent's fill"))
    layout.finish()
    return layout


@generator(parameters=units_pb2.Length, ports=[inout("p"), inout("q", no_connect=True)])
def crowded_rails(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """The railed block, on whose rail its parent's via lands, and a net q
    of the parent's own."""
    netlist.add("X1", railed(units.um(1), pdk), p="p")


def crowded_rails_layout(pdk: pdk_lib.Pdk) -> Layout:
    """The parent's via on the block's rail (`_railed_via`), and q's m1 wire
    above it, at m1's least space from the rail, too near for the pad that
    the rail's end takes; finished."""
    layout = _railed_via(crowded_rails(units.um(1), pdk), pdk)
    wire = Rect(500, 450, 2000, 730)
    _add(layout, "m1", wire, "q")
    layout.cell.pin("q", "m1", wire)
    layout.finish()
    return layout


class PlacedLandingTest(unittest.TestCase):
    def test_a_parent_explains_the_landing_that_it_draws_alone(self) -> None:
        """A parent's m2 lands on a placed block's via, whose m1 is the
        block's alone, and which the block keeps unpadded by its own
        statement: the parent's finishing reads the block's m1 end there,
        which it may pad where it has room, but its own statement of m1
        gives it no reason, as the parent draws no m1 there."""
        pdk = pdk_lib.load("gf180mcuD")
        cell = lands_layout(pdk).cell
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

    def _theirs(self, drawn: Callable[[pdk_lib.Pdk], Layout]) -> list[EndPadOutcome]:
        """The parent's outcomes at its via on m1, as `drawn` draws it on
        gf180mcuD."""
        pdk = pdk_lib.load("gf180mcuD")
        cell = drawn(pdk).cell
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
                cell = strips_layout(gap, pdk).cell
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
