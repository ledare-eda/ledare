"""Tests passive_shapes.py: what makes a resistor body a strip and a top
plate a plate, on gf180mcuD's layout rules, as the matching test and the
electromigration check both read them."""

from __future__ import annotations

import unittest

from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.passive_shapes import Plate, Strip, plates, strips
from ic.ledare.pdk import pdk as pdk_lib

RULES = pdk_lib.load("gf180mcuD").descriptor.layout

# A body 1 um wide and 5 um long, upright, without a net.
BODY = Shape("resistor", Rect(0, 0, 1000, 5000))


class StripsTest(unittest.TestCase):
    def test_heads_that_abut_the_body(self) -> None:
        """A head on each end of a body, touching it without overlapping,
        makes it a strip whose current runs between them."""
        shapes = [
            BODY,
            Shape("poly", Rect(0, -1000, 1000, 0), "b"),
            Shape("poly", Rect(0, 5000, 1000, 6000), "a"),
        ]
        self.assertEqual(strips(shapes, RULES), ([Strip(0, "y", (1,), (2,))], []))

    def test_a_head_that_overlaps_into_the_body(self) -> None:
        """A head that reaches into the body, past its end, is its head as
        one that only touches it is: what reaches the body's edge from
        outside along it is a head on that end."""
        shapes = [
            BODY,
            Shape("poly", Rect(0, -1000, 1000, 200), "b"),
            Shape("poly", Rect(0, 4800, 1000, 6000), "a"),
        ]
        self.assertEqual(strips(shapes, RULES), ([Strip(0, "y", (1,), (2,))], []))

    def test_several_heads_of_one_net_on_an_end(self) -> None:
        """Several shapes of one net on an end are its head together, the
        lowest by index first; of two nets, the body is no strip."""
        shapes = [
            BODY,
            Shape("poly", Rect(0, -1000, 500, 0), "b"),
            Shape("poly", Rect(500, -1000, 1000, 0), "b"),
            Shape("poly", Rect(0, 5000, 1000, 6000), "a"),
        ]
        self.assertEqual(strips(shapes, RULES), ([Strip(0, "y", (1, 2), (3,))], []))
        shapes[2] = Shape("poly", Rect(500, -1000, 1000, 0), "c")
        self.assertEqual(
            strips(shapes, RULES), ([], [(0, "heads of b and c on its lower end")])
        )

    def test_heads_not_on_two_opposite_ends(self) -> None:
        """Heads on one end alone, or on more than two sides, make no
        strip."""
        shapes = [BODY, Shape("poly", Rect(0, 5000, 1000, 6000), "a")]
        self.assertEqual(
            strips(shapes, RULES),
            ([], [(0, "heads on upper end, not on two opposite ends")]),
        )
        shapes = [
            BODY,
            Shape("poly", Rect(0, -1000, 1000, 0), "b"),
            Shape("poly", Rect(0, 5000, 1000, 6000), "a"),
            Shape("poly", Rect(1000, 2000, 2000, 3000), "a"),
        ]
        found, problems = strips(shapes, RULES)
        self.assertEqual(found, [])
        self.assertEqual(
            problems,
            [(0, "heads on right, lower end and upper end, not on two opposite ends")],
        )


class PlatesTest(unittest.TestCase):
    def test_a_top_plate_over_its_bottom_plate(self) -> None:
        """A top plate over bottom plates of one net is a plate; over two
        nets', or none, it isn't."""
        shapes = [
            Shape("capm", Rect(0, 0, 5000, 5000), "a"),
            Shape("m4", Rect(-600, -600, 2500, 5600), "b"),
            Shape("m4", Rect(2500, -600, 5600, 5600), "b"),
        ]
        self.assertEqual(plates(shapes, RULES), ([Plate(0, (1, 2))], []))
        shapes[2] = Shape("m4", Rect(2500, -600, 5600, 5600), "c")
        self.assertEqual(
            plates(shapes, RULES),
            ([], [(0, "over b and c m4 of a net, its bottom plate, not one")]),
        )


if __name__ == "__main__":
    unittest.main()
