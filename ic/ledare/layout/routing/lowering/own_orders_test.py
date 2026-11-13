"""What an order that the lowering completes keeps apart (`SpatialOrder.own`):
its two items' own shapes, a segment's but not its ends' pads, which the
proof keeps apart on their own, as it found the pair that lacked an order;
and how the draw pass holds an order that the layout states where the pass
before it completed that order (`held_orders`), as that pass held it."""

from __future__ import annotations

import unittest
from dataclasses import replace

from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import Layout, order
from ic.ledare.layout.routing import segment_cases
from ic.ledare.layout.routing.graph import Graph
from ic.ledare.layout.routing.lowered import lower, request_of
from ic.ledare.layout.routing.lowering.graph_rows import OrderSpaces, order_differences
from ic.ledare.layout.routing.lowering.open_orders import held_orders
from ic.ledare.layout.routing.lowering.placing import at
from ic.ledare.layout.routing.lowering.results import Clusters
from ic.ledare.layout.routing.lowering.spacings import Asked
from ic.ledare.layout.routing.orders import SpatialOrder
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdks


def spaces() -> OrderSpaces:
    # A wire "w" whose end node "n" has a pad wider than the wire, and a via
    # "v" of another net, as `_extents` gives them: the segment's footprints
    # its own and its ends'.
    wire = at("w", "w", Shape("m2", Rect(0, 0, 2000, 140), "a"), frozenset())
    pad = at("n", "n", Shape("m2", Rect(1800, -100, 2200, 400), "a"), frozenset())
    via = at("v", "v", Shape("m2", Rect(0, 0, 400, 400), "b"), frozenset())
    return OrderSpaces(
        Tech(pdks.load("sky130A")),
        {"w": [wire, pad], "n": [pad], "v": [via]},
        {"w": [wire]},
        {},
        {},
        0,
        Asked(),
        Clusters(),
        {},
        {},
    )


class OwnShapesTest(unittest.TestCase):
    def test_a_completed_order_keeps_a_segment_s_own_shapes_apart(self) -> None:
        # The wire below the via: as stated, its end's pad below the via
        # too; as completed, the wire alone.
        stated = SpatialOrder("bottom_to_top", ("w", "v"), layers=("m2",))
        for given, below in (
            (stated, {"w.y", "n.y"}),
            (replace(stated, own=True), {"w.y"}),
        ):
            with self.subTest(own=given.own):
                found = order_differences(spaces(), given, "order")
                self.assertEqual({high for high, *_ in found}, below)
                self.assertEqual({low for _, low, *_ in found}, {"v.y"})

    def test_an_order_of_a_node_or_an_object_is_alike_either_way(self) -> None:
        stated = SpatialOrder("left_to_right", ("n", "v"), layers=("m2",))
        self.assertEqual(
            order_differences(spaces(), replace(stated, own=True), "order"),
            order_differences(spaces(), stated, "order"),
        )


class HeldInTheDrawTest(unittest.TestCase):
    def test_a_stated_order_is_held_by_the_order_completed_of_its_side(
        self,
    ) -> None:
        # The draw pass holds the stated order where the graph has the
        # completed order of its side and layers, which holds what the pass
        # before it held; else the stated order stands on its own, every
        # shape of its items, as where the lowering completes no order.
        pdk = pdks.load("sky130A")
        layout = Layout(segment_cases.prepare(pdk, "bend").block, pdk)
        layout.state(order("w", "v", "below", layers="m2"))
        snapshot = layout.snapshot()
        request = request_of(snapshot, Graph((), ()), {})
        stated = SpatialOrder("bottom_to_top", ("w", "v"), layers=("m2",))
        completed = replace(stated, name="completed: w below v", own=True)
        for orders, held in (
            ((stated, completed), (stated,)),
            ((stated, replace(completed, layers=("m1", "m2"))), ()),
            ((stated, replace(completed, own=False)), ()),
            ((stated,), ()),
        ):
            with self.subTest(orders=orders):
                graph = Graph((), (), orders)
                self.assertEqual(held_orders(request, graph, completing=False), held)
                self.assertEqual(held_orders(request, graph), (stated,))


class LabelTest(unittest.TestCase):
    def test_a_label_changes_nothing_that_the_lowering_reports(self) -> None:
        # The dogleg's order of its spine and R1, stated by the layout too
        # (`order`), which the open orders hold at its stated side: matched
        # with the layout's statement whatever its label, so that the
        # lowering reports the same orders, and draws the same, labelled or
        # not.
        pdk = pdks.load("gf180mcuD")
        found = []
        for label in ("", "caption"):
            fixture = segment_cases.prepare(pdk, "dogleg")
            fixture.layout.state(order("link.spine", "R1", "left of"))
            spine = SpatialOrder("left_to_right", ("link.spine", "R1"), label=label)
            graph = replace(segment_cases.program("dogleg"), orders=(spine,))
            drawn = lower(
                fixture.layout.snapshot(), graph, fixture.pins, fixture.objects
            )
            found.append(
                ([(o.direction, o.items, o.name) for o in drawn.orders], drawn.shapes)
            )
        self.assertEqual(found[0], found[1])


if __name__ == "__main__":
    unittest.main()
