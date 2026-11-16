"""Spatial orders as a list gives them: their items copied, their axis and
edges, and their names and labels. How the lowering composes their
constraints is the crate `constraints`' tests'."""

import unittest
from collections.abc import Callable
from typing import cast

from ic.ledare.layout.routing.graph import Graph, Spacing, Width
from ic.ledare.layout.routing.orders import (
    SpatialOrder,
    bottom_to_top,
    left_to_right,
    top_to_bottom,
)


class OrdersTest(unittest.TestCase):
    def test_a_list_is_copied_and_gives_its_direction(self) -> None:
        items = ["C", "B", "A"]
        order = top_to_bottom(items)
        items.reverse()
        self.assertEqual(order.axis, "y")
        self.assertEqual(order.edges(), (("A", "B"), ("B", "C")))
        self.assertEqual(bottom_to_top(items).edges(), order.edges())
        self.assertEqual(left_to_right(["A", "B"]).axis, "x")

    def test_an_order_is_named_by_its_label_else_by_its_name(self) -> None:
        # The lowering's reasons quote a client's label as it is; without
        # one, ``order <name>``, whatever the name, and a nameless order by
        # its index among the graph's.
        labelled = SpatialOrder("left_to_right", ("a", "b"), "order.a.b", label="x")
        self.assertEqual(labelled.labelled(3), "x")
        named = SpatialOrder("left_to_right", ("a", "b"), "order.a.b")
        self.assertEqual(named.labelled(3), "order order.a.b")
        self.assertEqual(left_to_right(["a", "b"]).labelled(3), "orders[3]")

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

    def test_a_graphs_program_prints_a_label_only_where_it_is_set(self) -> None:
        unset = Graph(
            (),
            (),
            orders=(SpatialOrder("left_to_right", ("a", "b")),),
            spacings=(Spacing("s", ("a",), ("b",), 2),),
            widths=(Width("w", ("a",), 1000),),
        )
        self.assertNotIn("label", unset.python())
        labelled = Graph(
            (),
            (),
            orders=(SpatialOrder("left_to_right", ("a", "b"), "o", label="order o"),),
            spacings=(Spacing("s", ("a",), ("b",), 2, label="spacing s"),),
            widths=(Width("w", ("a",), 1000, label="width w"),),
        )
        for graph in (unset, labelled):
            namespace: dict[str, object] = {}
            exec(graph.python(), namespace)
            built = cast(Callable[[], Graph], namespace["build"])()
            self.assertEqual(built, graph)
            # The labels, which the graph's equality doesn't compare.
            self.assertEqual(
                [x.label for x in (*built.orders, *built.spacings, *built.widths)],
                [x.label for x in (*graph.orders, *graph.spacings, *graph.widths)],
            )


if __name__ == "__main__":
    unittest.main()
