"""An order's label changes nothing that the lowering reports or draws: the
open orders match a layout's statement of an order whatever its label. What
an order that the lowering completes keeps apart (`SpatialOrder.own`) and
how the draw pass holds an order that the pass before it completed are held
by the crates' tests (proofs_tests.rs, open_orders_tests.rs)."""

from __future__ import annotations

import unittest
from dataclasses import replace

from ic.ledare.layout.layout import order
from ic.ledare.layout.routing import segment_cases
from ic.ledare.layout.routing.lowered import lower
from ic.ledare.layout.routing.orders import SpatialOrder
from ic.ledare.pdk import pdk as pdks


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
