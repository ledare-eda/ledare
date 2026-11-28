"""Tests the statement of a via's pads' side of an item's shapes (`side`,
`Sided`), as `Layout.state` reads it: its record and its text; a side of
the same via, layer and item stated otherwise, which `state` refuses, and
the same one again, which it takes; and one stated after the lowering that
draws its via, which it refuses, as the lowering has taken its pads' sides
(on `segment_cases.three_vias`). They go with `Layout`. How the lowering
reads and reports a side, and `finish`'s refusal of one whose via no
lowering's graph held, are held in Rust (routing/lowering/cases/sides.rs
and draw/lowering_cases/side_statements.rs); how it refuses what it can't
read, by the crate `passes`' tests (`a_side_...`); that the sides that
drawings report, stated back, draw the same, by the rows' cases'
`stated` (draw/lowering_cases/stated.rs)."""

from __future__ import annotations

import unittest

from ledare.layout.layout import LayoutError, Sided, side
from ledare.layout.routing import segment_cases
from ledare.layout.routing.lowered import apply_lowering
from ledare.pdk import pdk as pdks


class SideStatementTest(unittest.TestCase):
    def test_a_side_is_a_via_an_item_a_relation_and_a_layer(self) -> None:
        # Written as `side` states it, each by its repr; a relation of
        # none of the four, or a via named as its own item, refused.
        stated = side("vp", "w", "below", layer="m2")
        self.assertEqual(stated, Sided("vp", "w", "below", "m2"))
        self.assertEqual(str(stated), "side('vp', 'w', 'below', layer='m2')")
        placed = side("vp", "g", "below", layer="m2", shape=1)
        self.assertEqual(placed, Sided("vp", "g", "below", "m2", 1))
        self.assertEqual(str(placed), "side('vp', 'g', 'below', layer='m2', shape=1)")
        with self.assertRaisesRegex(LayoutError, "shape=-1: name the item's shape"):
            side("vp", "g", "below", layer="m2", shape=-1)
        with self.assertRaisesRegex(LayoutError, "relate the via's pads"):
            side("vp", "w", "beside", layer="m2")
        with self.assertRaisesRegex(LayoutError, "names vp twice"):
            side("vp", "vp", "below", layer="m2")

    def test_a_side_stated_otherwise_again_is_refused_and_the_same_one_taken(
        self,
    ) -> None:
        # One side of a via's pads on a layer of an item's shape: another
        # relation of the same four is refused, naming the first; the same
        # statement again is taken, as the lowering reads it once; and a
        # side of another layer, another item or another shape is another
        # side.
        prepared, _ = segment_cases.three_vias(pdks.load("sky130A"))
        layout = prepared.layout
        layout.state(side("vp", "w", "below", layer="m2"))
        with self.assertRaisesRegex(
            LayoutError,
            r"side\('vp', 'w', 'above', layer='m2'\): the side is stated "
            r"already, by side\('vp', 'w', 'below', layer='m2'\)",
        ):
            layout.state(side("vp", "w", "above", layer="m2"))
        layout.state(
            side("vp", "w", "below", layer="m2"),
            side("vp", "w", "above", layer="m1"),
            side("vp", "u", "above", layer="m2"),
            side("vp", "existing geometry", "below", layer="m2", shape=0),
            side("vp", "existing geometry", "above", layer="m2", shape=1),
        )

    def test_a_side_stated_after_its_lowering_is_refused(self) -> None:
        # The lowering that drew the vias has taken their pads' sides.
        prepared, graph = segment_cases.three_vias(pdks.load("sky130A"))
        layout = prepared.layout
        apply_lowering(layout, graph, prepared.pins, prepared.objects)
        with self.assertRaisesRegex(
            LayoutError,
            r"state the vias' pads' sides before lowering the routing",
        ):
            layout.state(side("vp", "w", "below", layer="m2"))


if __name__ == "__main__":
    unittest.main()
