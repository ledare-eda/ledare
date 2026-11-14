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
from dataclasses import replace

from ic.ledare.layout.routing.lowering.open_orders import (
    Opened,
    _holding_orders,
    held_as_drawn,
)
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
                rows, late, holding = _holding_orders(
                    self.opened, [own], [], [self.pair]
                )
                self.assertEqual([r.terms for r in rows], [(("$z.left", 1),)])
                self.assertEqual(late, [])
                # The solve holds it by the choice's relation of its side.
                self.assertEqual(holding, [below()])

    def test_a_choice_is_found_by_either_relations_pair(self) -> None:
        # Along a straight run, the relation names the run's end that faces
        # the other object, C, and across it the run's first, A
        # (`_facing_end`): a statement of the one along the run is held at
        # its side.
        along = SpatialOrder("left_to_right", ("C", "B"), layers=LAYERS)
        opened = Opened(choices=((("$z.below", below()), ("$z.left", along)),))
        rows, late, holding = _holding_orders(opened, [along], [], [(below(), along)])
        self.assertEqual([r.terms for r in rows], [(("$z.below", 1),)])
        self.assertEqual(late, [])
        self.assertEqual(holding, [along])

    def test_a_resolved_pair_is_found_by_either_relations_pair(self) -> None:
        # The pair resolved to its relation along the run, C left of B,
        # which names the run's end: a statement of the other relation,
        # across the run, by its first segment A, stands on its own, and a
        # statement of the resolved one bars nothing, as it holds.
        along = SpatialOrder("left_to_right", ("C", "B"), layers=LAYERS)
        opened = Opened(stated=(along,))
        for own, late in ((below(), [below()]), (along, [])):
            with self.subTest(own=own):
                rows, found, holding = _holding_orders(
                    opened, [own], [], [(below(), along)]
                )
                self.assertEqual(rows, [])
                self.assertEqual(found, late)
                # On its own, or by the relation that the pair resolved to.
                self.assertEqual(holding, late or [along])

    def test_another_scope_stands_on_its_own(self) -> None:
        for layers in (("m1",), (*LAYERS, "m3"), ()):
            with self.subTest(layers=layers):
                own = below(layers)
                rows, late, holding = _holding_orders(
                    self.opened, [own], [], [self.pair]
                )
                self.assertEqual(rows, [])
                self.assertEqual(late, [own])
                self.assertEqual(holding, [own])

    def test_a_pair_resolved_to_another_scope_stands_on_its_own(self) -> None:
        # Of one relation, stated by the open orders: the statement of
        # another scope stands beside it; of the same, it is that one.
        opened = Opened(stated=(below(),))
        for own, alone in ((below(("m1",)), True), (below(), False)):
            with self.subTest(own=own):
                _, late, holding = _holding_orders(opened, [own], [below()], [])
                self.assertEqual(late, [own] if alone else [])
                self.assertEqual(holding, [own] if alone else [below()])

    def test_a_pair_left_open_holds_it_by_nothing(self) -> None:
        # A pass that decides nothing leaves a pair of several relations
        # open, with no choice: its statement is left as it is open, and
        # held by no order.
        rows, late, holding = _holding_orders(Opened(), [below()], [], [self.pair])
        self.assertEqual((rows, late, holding), ([], [], [None]))

    def test_the_draw_pass_holds_by_the_same_order_alone(self) -> None:
        # As the draw pass finds a completed order that holds a statement
        # (`held_orders`): by the completion's relation where it is the same
        # order, its pair, side and layers alike, which keeps a wire's own
        # shapes apart; else the statement on its own, where the relation
        # names another element of the run, or none holds it.
        own = replace(below(), own=True, name="completed")
        along = SpatialOrder("left_to_right", ("C", "B"), layers=LAYERS, own=True)
        stated = SpatialOrder("left_to_right", ("A", "B"), layers=LAYERS)
        self.assertEqual(
            held_as_drawn([(below(), own), (stated, along), (left_of(), None)]),
            (own, stated, left_of()),
        )
        self.assertTrue(held_as_drawn([(below(), own)])[0].own)


if __name__ == "__main__":
    unittest.main()
