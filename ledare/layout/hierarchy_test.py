"""Tests of layouts of blocks of blocks: what a parent's checks find
between the cells that it places, which neither child's own check sees.
Its fixtures place their children by the cells' own `Cell.place`."""

from __future__ import annotations

import unittest

from ledare import units, units_pb2
from ledare.layout import child_cells, relaxed_rules
from ledare.layout import layout as layout_library
from ledare.layout.cell import Shape
from ledare.layout.layout import Layout, Rect, layout, no_end_pads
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


class DrawnLandingsTest(unittest.TestCase):
    def test_a_line_at_a_blocks_cut_is_the_cells_where_it_draws_it(self) -> None:
        """At a cut that a placed block X1 drew, the end-pad reading's two
        lines: the block's m1 along y, and the cell's own m1 along x, which
        stands at the station past the cut from which the reading takes it.
        The cell's line is its own, and the block's carries the block's
        path, so that no statement of the cell's covers it; at a cut of the
        cell's own, both are as read. By the metal alone, as the relaxed
        enclosures read a landing, the cell's m1 meets the cut, and both are
        its own; with its metal on m2 alone, neither is."""
        tech = Tech(pdk_lib.load("gf180mcuD"))
        cut = Shape("via1", Rect(-130, -130, 130, 130), "p")
        theirs = Shape("m1", Rect(-140, -1000, 140, 190), "p")
        ours = Shape("m1", Rect(-130, -140, 1000, 140), "p")
        admitted = {("via1", "p", cut.rect): "X1"}
        read = relaxed_rules.end_pad_candidates_at_cut

        def scopes(
            given: dict[tuple[str, str, Rect], str],
            own: list[Shape],
            directed: bool,
        ) -> list[tuple[str, str]]:
            landings = layout_library._drawn_landings(read, given, own, directed)
            return sorted(
                ("y" if line.rect.height > line.rect.width else "x", line.scope)
                for line, _ in landings(tech, cut, [cut, theirs, ours])
            )

        self.assertEqual(scopes(admitted, [ours], True), [("x", ""), ("y", "X1")])
        self.assertEqual(scopes({}, [ours], True), [("x", ""), ("y", "")])
        self.assertEqual(scopes(admitted, [ours], False), [("x", ""), ("y", "")])
        on_m2 = [Shape("m2", ours.rect, "p")]
        self.assertEqual(scopes(admitted, on_m2, False), [("x", "X1"), ("y", "X1")])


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
