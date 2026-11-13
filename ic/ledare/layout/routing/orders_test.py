"""Local lists compose spatial constraints without supplying a global order."""

import unittest
from collections.abc import Callable
from typing import cast

from ic.ledare.layout.routing.graph import Graph, Spacing, Width
from ic.ledare.layout.routing.lowering.constraints import Constraints
from ic.ledare.layout.routing.lowering.metric import ConstraintError
from ic.ledare.layout.routing.orders import (
    SpatialOrder,
    bottom_to_top,
    left_to_right,
    top_to_bottom,
)


class OrdersTest(unittest.TestCase):
    def test_list_copy_direction_and_transitivity(self) -> None:
        items = ["C", "B", "A"]
        order = top_to_bottom(items)
        items.reverse()
        self.assertEqual(order.axis, "y")
        self.assertEqual(order.edges(), (("A", "B"), ("B", "C")))
        self.assertEqual(bottom_to_top(items).edges(), order.edges())
        c = Constraints(1)
        for a, b in order.edges():
            c.add(a, b, 1, "vertical list")
        self.assertEqual(c.bound("A", "C"), 2)
        self.assertIsNone(c.bound("C", "A"))

    def test_one_edge_per_pair_keeps_the_largest_distance(self) -> None:
        c = Constraints(2)
        c.add("A", "B", 3, "first shape")
        c.add("A", "B", 7, "wider shape")
        c.add("A", "B", 5, "narrower shape")
        c.add("A", "B", 7, "as wide, later")
        c.add("B", "A", -9, "other way")
        self.assertEqual(
            [(e.before, e.after, e.distance, e.reason) for e in c.edges],
            [("A", "B", 8, "wider shape"), ("B", "A", -8, "other way")],
        )
        self.assertEqual(c.bound("A", "B"), 8)

    def test_independent_lists_do_not_choose_between_their_members(self) -> None:
        c = Constraints(1)
        for order in (left_to_right(["A", "B"]), left_to_right(["C", "D"])):
            self.assertEqual(order.axis, "x")
            for a, b in order.edges():
                c.add(a, b, 1, "horizontal list")
        self.assertEqual(c.bound("A", "B"), 1)
        self.assertEqual(c.bound("C", "D"), 1)
        self.assertIsNone(c.bound("B", "C"))
        self.assertIsNone(c.bound("D", "A"))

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

    def test_contradictory_local_lists_keep_their_names(self) -> None:
        c = Constraints(1)
        for name, items in (("upper", ["A", "B", "C"]), ("lower", ["C", "A"])):
            for a, b in left_to_right(items).edges():
                c.add(a, b, 1, name)
        with self.assertRaisesRegex(
            ConstraintError, "contradictory geometry"
        ) as caught:
            c.solve()
        self.assertIn("upper", str(caught.exception))
        self.assertIn("lower", str(caught.exception))


if __name__ == "__main__":
    unittest.main()
