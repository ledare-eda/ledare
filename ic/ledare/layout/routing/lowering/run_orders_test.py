"""How the order completion names a straight run of several segments: the
candidates read the run as one footprint, which its first segment owns, and
the completion offers the run's relations, each keeping the whole run apart
from the other object; an order's differences read the named segment's own,
so an order along the run names the run's end that faces the other object
(`_facing_end`). Across the run, and where the run comes after the other,
the first segment holds the run."""

from __future__ import annotations

import unittest
from typing import Literal

from ic.ledare.layout.routing.graph import Segment
from ic.ledare.layout.routing.lowering.open_orders import _facing_end
from ic.ledare.layout.routing.orders import SpatialOrder

# Two runs of three segments, each by its first's name, as `straight_runs`
# gives them: right and up.
ENDS = {
    "h0": Segment("h2", "m2", "b", "c", "right"),
    "v0": Segment("v2", "m3", "e", "f", "up"),
}


Direction = Literal["left_to_right", "bottom_to_top", "top_to_bottom"]


def order(direction: Direction, *items: str) -> SpatialOrder:
    return SpatialOrder(direction, items, layers=("m2",))


class FacingEndTest(unittest.TestCase):
    def test_a_run_before_the_other_along_it_is_named_by_its_last(self) -> None:
        for given, named in (
            (order("left_to_right", "h0", "y"), ("h2", "y")),
            (order("bottom_to_top", "v0", "y"), ("v2", "y")),
            # "Above" spelt the other way round: the run is still below.
            (order("top_to_bottom", "y", "v0"), ("y", "v2")),
        ):
            with self.subTest(order=given):
                found = _facing_end(given, ENDS)
                self.assertEqual(found.items, named)
                self.assertEqual(
                    (found.direction, found.layers), (given.direction, given.layers)
                )

    def test_otherwise_the_order_is_as_given(self) -> None:
        for given in (
            # After the other: its first faces it.
            order("left_to_right", "y", "h0"),
            order("top_to_bottom", "v0", "y"),
            # Across the run.
            order("bottom_to_top", "h0", "y"),
            order("left_to_right", "v0", "y"),
            # A segment that ends no run of several.
            order("left_to_right", "h1", "y"),
        ):
            with self.subTest(order=given):
                self.assertIs(_facing_end(given, ENDS), given)

    def test_its_name_names_the_run_s_last_too(self) -> None:
        given = SpatialOrder("left_to_right", ("h0", "y"), "completed: h0 left of y")
        self.assertEqual(_facing_end(given, ENDS).name, "completed: h2 left of y")


if __name__ == "__main__":
    unittest.main()
