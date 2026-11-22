"""derived_gaps.py's `orders_within`, which `compared` asks whether the
drawing at stated gaps took an order that the drawing at derived gaps
didn't (`Compared.same_orders`), on orders written by hand: a lowering may
report one pair and relation more than once, on different layers, and each
of its scopes counts, whatever the order of the records."""

from __future__ import annotations

import unittest

from ledare.layout.routing.derived_gaps import orders_within
from ledare.layout.statements import Ordered


def below(*layers: str) -> Ordered:
    return Ordered("a", "b", "below", layers)


class OrdersWithinTest(unittest.TestCase):
    def test_an_order_within_any_scope_of_its_pair(self) -> None:
        # The last record of the pair is the narrower scope: the wider
        # one still holds the order taken.
        among = [below("m2", "m3"), below("m2")]
        self.assertTrue(orders_within([below("m2", "m3")], among))
        self.assertTrue(orders_within([below("m2", "m3")], among[::-1]))

    def test_an_order_on_a_layer_that_no_scope_holds(self) -> None:
        # m4 is new, though the pair's last record, m3, is held.
        among = [below("m2"), below("m3")]
        for taken in ([below("m4"), below("m3")], [below("m3"), below("m4")]):
            with self.subTest(taken=taken):
                self.assertFalse(orders_within(taken, among))
                self.assertFalse(orders_within(taken, among[::-1]))

    def test_an_empty_scope_holds_every_layer(self) -> None:
        self.assertTrue(orders_within([below("m4")], [below("m2"), below()]))
        self.assertTrue(orders_within([below()], [below()]))
        # Every layer isn't within some of them.
        self.assertFalse(orders_within([below()], [below("m2", "m3")]))

    def test_another_pair_or_relation_is_another_order(self) -> None:
        among = [below("m2")]
        self.assertFalse(orders_within([Ordered("b", "a", "below", ("m2",))], among))
        self.assertFalse(orders_within([Ordered("a", "b", "above", ("m2",))], among))
        self.assertTrue(orders_within([], among))


if __name__ == "__main__":
    unittest.main()
