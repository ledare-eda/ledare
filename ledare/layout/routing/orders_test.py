# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Spatial orders: their axis and edges, and their labels, which no
equality reads. How the lowering composes their constraints is the crate
`constraints`' tests'."""

import unittest

from ledare.layout.routing.graph import Spacing, Width
from ledare.layout.routing.orders import SpatialOrder


class OrdersTest(unittest.TestCase):
    def test_an_order_gives_its_axis_and_its_edges_upwards(self) -> None:
        order = SpatialOrder("top_to_bottom", ("C", "B", "A"))
        self.assertEqual(order.axis, "y")
        self.assertEqual(order.edges(), (("A", "B"), ("B", "C")))
        upwards = SpatialOrder("bottom_to_top", ("A", "B", "C"))
        self.assertEqual(upwards.edges(), order.edges())
        self.assertEqual(SpatialOrder("left_to_right", ("A", "B")).axis, "x")

    def test_a_label_shows_in_a_repr_only_where_it_is_set(self) -> None:
        # Each repr leaves an empty label out and keeps one that its client
        # sets, as `without_empty_label` writes it.
        for item, plain in (
            (
                SpatialOrder("left_to_right", ("a", "b")),
                "SpatialOrder(direction='left_to_right', items=('a', 'b'), name='', "
                "layers=(), own=False)",
            ),
            (
                Spacing("s", ("a",), ("b",), 2),
                "Spacing(name='s', a=('a',), b=('b',), times=2)",
            ),
            (
                Width("w", ("a",), 1000),
                "Width(name='w', nets=('a',), nm=1000, layers=())",
            ),
        ):
            with self.subTest(item=plain):
                self.assertEqual(repr(item), plain)
        self.assertEqual(
            repr(SpatialOrder("left_to_right", ("a", "b"), "o", label="order o")),
            "SpatialOrder(direction='left_to_right', items=('a', 'b'), name='o', "
            "layers=(), own=False, label='order o')",
        )
        self.assertEqual(
            repr(Spacing("s", ("a",), ("b",), 2, "spacing s")),
            "Spacing(name='s', a=('a',), b=('b',), times=2, label='spacing s')",
        )
        self.assertEqual(
            repr(Width("w", ("a",), 1000, label="width w")),
            "Width(name='w', nets=('a',), nm=1000, layers=(), label='width w')",
        )

    def test_a_label_takes_no_part_in_an_items_equality(self) -> None:
        # How a client writes an order, a spacing or a width, not what it
        # states: equal, and one key, with any label.
        for plain, labelled in (
            (
                SpatialOrder("left_to_right", ("a", "b")),
                SpatialOrder("left_to_right", ("a", "b"), label="caption"),
            ),
            (Spacing("s", ("a",), ("b",), 2), Spacing("s", ("a",), ("b",), 2, "x")),
            (Width("w", ("a",), 1000), Width("w", ("a",), 1000, label="x")),
        ):
            with self.subTest(plain=plain):
                self.assertEqual(plain, labelled)
                self.assertEqual(len({plain, labelled}), 1)


if __name__ == "__main__":
    unittest.main()
