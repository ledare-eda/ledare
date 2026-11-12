"""How the order completion relates and names a straight run of several
segments: the candidates read the run as one footprint, which its first
segment owns, so it takes the relations that the picture draws between the
other object and the run's every end alike (`_run_relations`); and an
order's differences read the named segment's own, so an order along the
run names the run's end that faces the other object (`_facing_end`).
Across the run, and where the run comes after the other, the first segment
holds the run, and the order is as the picture relates it."""

from __future__ import annotations

import unittest
from typing import Literal

from ic.ledare.layout.routing.graph import Segment
from ic.ledare.layout.routing.lowering.open_orders import _facing_end, _run_relations
from ic.ledare.layout.routing.lowering.results import Lack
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
        given = SpatialOrder("left_to_right", ("h0", "y"), "picture: h0 left of y")
        self.assertEqual(_facing_end(given, ENDS).name, "picture: h2 left of y")


# What a picture draws of the run h0 to h2 on a line: y on a line above
# it, in h2's columns, right of h0, so that the run passes under it; z on a
# line above it, right of its end; and w, which it relates to h0 alone, as
# it draws no object h2.
DRAWN: dict[tuple[str, str], tuple[Direction, ...]] = {
    ("h0", "y"): ("bottom_to_top", "left_to_right"),
    ("h2", "y"): ("bottom_to_top",),
    ("h0", "z"): ("bottom_to_top", "left_to_right"),
    ("h2", "z"): ("bottom_to_top", "left_to_right"),
    ("h0", "w"): ("bottom_to_top", "left_to_right"),
}


def relations(lack: Lack) -> tuple[SpatialOrder, ...]:
    return tuple(
        order(d, lack.first, lack.second)
        for d in DRAWN.get((lack.first, lack.second), ())
    )


class RunRelationsTest(unittest.TestCase):
    def test_the_relations_of_the_run_s_every_end(self) -> None:
        # Its first segment is left of y, which the run passes under: by
        # line alone. Every end is left of z: both, as the first names them.
        # The picture relates w to h0 alone: as it relates h0.
        for other, drawn in (
            ("w", ("bottom_to_top", "left_to_right")),
            ("y", ("bottom_to_top",)),
            ("z", ("bottom_to_top", "left_to_right")),
        ):
            with self.subTest(other=other):
                found = _run_relations(Lack("h0", "m2", other, "m2"), relations, ENDS)
                self.assertEqual(tuple(o.direction for o in found), drawn)
                self.assertTrue(all(o.items == ("h0", other) for o in found))

    def test_a_pair_of_no_run_is_as_the_picture_relates_it(self) -> None:
        lack = Lack("h1", "m2", "y", "m2")
        self.assertEqual(
            _run_relations(lack, lambda _: (order("left_to_right", "h1", "y"),), ENDS),
            (order("left_to_right", "h1", "y"),),
        )


if __name__ == "__main__":
    unittest.main()
