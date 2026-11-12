"""Local lists compose spatial constraints without supplying a global order."""

import unittest

from ic.ledare.layout.routing.lowering.constraints import Constraints
from ic.ledare.layout.routing.lowering.metric import ConstraintError
from ic.ledare.layout.routing.orders import bottom_to_top, left_to_right, top_to_bottom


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
