"""Tests shapes.py: the index and the disjoint sets that the check's parts
share; a cell that places others, flat, and the cells that it places; a
cell's diffusion, tap and poly regions; and its capacitors' plates."""

from __future__ import annotations

import unittest

from ic.ledare import units
from ic.ledare.layout.cell import Cell, Shape
from ic.ledare.layout.electromigration.shapes import (
    ElectromigrationError,
    Face,
    Flat,
    Index,
    Sets,
    cells,
    plates,
    regions,
)
from ic.ledare.layout.electromigration.testing import GF180, TECH, chain, chain_layout
from ic.ledare.layout.geometry import Rect


class IndexTest(unittest.TestCase):
    """The index of rectangles by the squares of a grid, and the disjoint
    sets."""

    def test_near_finds_the_rectangles_that_share_a_square(self) -> None:
        """What it finds near a rectangle is each that shares a square of
        the grid, 2 um a side, with it, overlapping or not, each once and in
        their order."""
        index = Index()
        index.add(0, Rect(0, 0, 100, 100))
        index.add(1, Rect(5000, 5000, 5100, 5100))
        # Over the corner of four squares.
        index.add(2, Rect(1900, 1900, 2100, 2100))
        self.assertEqual(index.near(Rect(0, 0, 10, 10)), [0, 2])
        self.assertEqual(index.near(Rect(2050, 2050, 2060, 2060)), [2])
        self.assertEqual(index.near(Rect(0, 0, 6000, 6000)), [0, 1, 2])
        self.assertEqual(index.near(Rect(9000, 9000, 9100, 9100)), [])

    def test_sets_join_at_their_least_member(self) -> None:
        sets = Sets()
        self.assertEqual([sets.new() for _ in range(4)], [0, 1, 2, 3])
        sets.union(3, 1)
        self.assertEqual([sets.find(i) for i in range(4)], [0, 1, 2, 1])
        sets.union(2, 3)
        sets.union(0, 2)
        self.assertEqual([sets.find(i) for i in range(4)], [0, 0, 0, 0])


class RegionsTest(unittest.TestCase):
    """A cell's diffusion, tap and poly regions."""

    def test_a_nets_touching_diffusion_and_taps_are_one_region(self) -> None:
        """Diffusion and taps of a net that touch along an edge are one
        region, named by its first shape; poly is apart from them, and its
        own touching shapes one region; a net's diffusion apart, another
        net's that touches it, and diffusion that touches it only at a
        corner are regions of their own; a shape without a net, or of
        metal, is in none."""
        shapes = [
            Shape("diff", Rect(0, 0, 1000, 1000), "a"),
            Shape("tap", Rect(1000, 0, 2000, 1000), "a"),
            Shape("diff", Rect(5000, 0, 6000, 1000), "a"),
            Shape("poly", Rect(0, 0, 1000, 1000), "a"),
            Shape("diff", Rect(2000, 0, 3000, 1000), "b"),
            Shape("diff", Rect(2000, 1000, 3000, 2000), "a"),
            Shape("diff", Rect(0, 1000, 1000, 2000)),
            Shape("m1", Rect(0, 0, 1000, 1000), "a"),
            Shape("poly", Rect(1000, 0, 1500, 1000), "a"),
        ]
        self.assertEqual(regions(shapes), {0: 0, 1: 0, 2: 2, 3: 3, 4: 4, 5: 5, 8: 3})


class PlatesTest(unittest.TestCase):
    """Where a MIM capacitor's current enters its plates."""

    def test_each_top_plate_and_the_bottom_plate_under_it(self) -> None:
        """A top plate faces the bottom plate over its own area: its face
        is keyed by its shape's index, and the bottom plate's under it, the
        first shape of the bottom plate's net there, past the cell's
        shapes, so that each top plate over a shared bottom plate has a
        face of its own there; a bottom plate under no top plate has none."""
        shapes = [
            Shape("m4", Rect(0, 0, 30000, 14000), "b"),
            Shape("capm", Rect(2000, 2000, 12000, 12000), "a1"),
            Shape("capm", Rect(16000, 2000, 26000, 12000), "a2"),
            Shape("m4", Rect(40000, 0, 50000, 10000), "c"),
        ]
        first, second = shapes[1].rect, shapes[2].rect
        self.assertEqual(
            plates(shapes, TECH),
            [
                (Face(1, 1, "capm", first), Face(5, 0, "m4", first)),
                (Face(2, 2, "capm", second), Face(6, 0, "m4", second)),
            ],
        )

    def test_a_top_plate_over_no_bottom_plate(self) -> None:
        with self.assertRaisesRegex(
            ElectromigrationError,
            r"the capacitor's top plate of a at \(0, 0\)-\(1, 1\) um is over no "
            "m4 of a net, its bottom plate, not one",
        ):
            plates([Shape("capm", Rect(0, 0, 1000, 1000), "a")], TECH)


class FlatTest(unittest.TestCase):
    """A cell that places others, as one."""

    def test_the_cells_placed_at_every_level(self) -> None:
        leaf = Cell("leaf")
        leaf.add("m1", Rect(0, 0, 100, 100), "a")
        leaf.freeze()
        middle = Cell("middle")
        middle.place("X3", leaf)
        middle.freeze()
        top = Cell("top")
        top.place("X1", middle)
        top.place("X2", leaf)
        top.freeze()
        self.assertEqual(
            [(path, cell.name) for path, cell in cells(top)],
            [("", "top"), ("X1", "middle"), ("X1/X3", "leaf"), ("X2", "leaf")],
        )

    def test_a_chain_flat(self) -> None:
        """The chain's cell flat: every shape of its stages where it is in
        the chain, on its net as the chain names it, a stage's port by the
        net that its instance joins it to, and held by its stage, on its
        net as the stage names it; the chain's own shapes held by none; and
        the chain's own pins."""
        drawn = chain_layout.draw(units.um(2), GF180)
        cell = drawn.cell
        flat = Flat.of(cell, drawn.schematic.package)
        self.assertIs(flat.hierarchy, cell)
        self.assertEqual(flat.cell.instances, [])
        self.assertEqual(flat.cell.pins, cell.pins)
        shapes = list(flat.cell.shapes)
        self.assertEqual(len(shapes), len(list(cell.flat())))
        self.assertEqual((len(flat.paths), len(flat.held)), (len(shapes),) * 2)
        self.assertEqual(set(flat.paths), {"", "X1", "X2"})
        nets: dict[tuple[str, str], set[str]] = {}
        for shape, path, (instance, net) in zip(shapes, flat.paths, flat.held):
            self.assertEqual(instance, path)
            nets.setdefault((instance, net), set()).add(shape.net)
        ports = {"a", "mid", "y", "vdd", "vss"}
        self.assertTrue(ports <= nets[("", "")] <= ports | {""})
        self.assertEqual(nets[("X1", "y")], {"mid"})
        self.assertEqual(nets[("X2", "a")], {"mid"})
        self.assertEqual(nets[("X2", "y")], {"y"})
        self.assertEqual(nets[("X1", "vdd")], {"vdd"})

    def test_a_cell_drawn_elsewhere(self) -> None:
        """A cell placed whose shapes the check doesn't know, drawn
        elsewhere, fails, rather than leaving its devices' currents out."""
        block = chain(units.um(2), GF180)
        parent = Cell(block.name)
        parent.place("X1", Cell.from_gds(block.blocks["X1"].name, b"", []))
        parent.freeze()
        with self.assertRaisesRegex(
            ElectromigrationError, r"has cells drawn elsewhere, .*: X1 \("
        ):
            Flat.of(parent, block.package)


if __name__ == "__main__":
    unittest.main()
