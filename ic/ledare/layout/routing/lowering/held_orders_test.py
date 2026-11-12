"""How the lowering holds an order that the layout states among the orders that
a picture leaves open (`_holding_orders`): where the pair's choice offers
it, its side and its layers alike, the choice's other relations are barred;
an order of another scope, narrower, broader or on every layer, stands on
its own, after the open orders, and bars none of the choice's relations,
which it would otherwise force on layers that it doesn't name, or keep apart
on fewer than it names."""

from __future__ import annotations

import unittest
from collections.abc import Sequence

from ic.ledare.layout.routing.lowering.open_orders import Opened, _holding_orders
from ic.ledare.layout.routing.orders import SpatialOrder

# The pair's candidate relations, as `_order_candidates` merges them.
LAYERS = ("via1", "m1", "m2")


def below(layers: Sequence[str] = LAYERS) -> SpatialOrder:
    return SpatialOrder("bottom_to_top", ("A", "B"), layers=tuple(layers))


def left_of(layers: Sequence[str] = LAYERS) -> SpatialOrder:
    return SpatialOrder("left_to_right", ("A", "B"), layers=tuple(layers))


class HoldingTest(unittest.TestCase):
    pair = (below(), left_of())
    # The pair as the solve's choice, a binary each.
    opened = Opened(choices=((("$z.below", below()), ("$z.left", left_of())),))

    def test_the_same_scope_bars_the_other_relation(self) -> None:
        # Its layers in another order, and "above" spelt the other way
        # round, are the same order.
        for own in (
            below(),
            below(LAYERS[::-1]),
            SpatialOrder("top_to_bottom", ("B", "A"), layers=LAYERS),
        ):
            with self.subTest(own=own):
                rows, late = _holding_orders(self.opened, [own], [], [self.pair])
                self.assertEqual([r.terms for r in rows], [(("$z.left", 1),)])
                self.assertEqual(late, [])

    def test_another_scope_stands_on_its_own(self) -> None:
        for layers in (("m1",), (*LAYERS, "m3"), ()):
            with self.subTest(layers=layers):
                own = below(layers)
                rows, late = _holding_orders(self.opened, [own], [], [self.pair])
                self.assertEqual(rows, [])
                self.assertEqual(late, [own])

    def test_a_pair_resolved_to_another_scope_stands_on_its_own(self) -> None:
        # Of one relation, stated by the open orders: the statement of
        # another scope stands beside it; of the same, it is that one.
        opened = Opened(stated=(below(),))
        for own, alone in ((below(("m1",)), True), (below(), False)):
            with self.subTest(own=own):
                _, late = _holding_orders(opened, [own], [below()], [])
                self.assertEqual(late, [own] if alone else [])


if __name__ == "__main__":
    unittest.main()
