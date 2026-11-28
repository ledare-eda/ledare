"""Tests single cuts stated at the routing's vias (`single_cuts`'s `at`)
by `Layout.state` of the Python's own drawing, on
`segment_cases.three_vias`: a statement after a lowering is refused, and a
lowering applied since a snapshot makes the snapshot stale. The
lowering's cases of the statements, the vias that they name and the names
that it or `finish` refuses, are the drawing's lowering cases'
(draw/lowering_cases/single_cut_vias_tests.rs; proposals/layout_in_rust.md,
step 17), and the options by which the bounds at a pin's window, an
access's envelope or a cell's edge read the pads of the choices that meet
there are held by the crate `via_rows`' tests."""

from __future__ import annotations

import unittest

from ledare.layout.layout import Layout, LayoutError, single_cuts
from ledare.layout.routing import segment_cases
from ledare.layout.routing.graph import Graph
from ledare.layout.routing.lowered import apply_lowering, lower
from ledare.pdk import pdk as pdks

PDKS = ("gf180mcuD", "sky130A")
WHY = "the test's subject"


def _lowered(name: str) -> Layout:
    """`three_vias` on PDK `name`, lowered."""
    prepared, graph = segment_cases.three_vias(pdks.load(name))
    apply_lowering(prepared.layout, graph, prepared.pins, prepared.objects)
    return prepared.layout


class NamedViasTest(unittest.TestCase):
    def test_stated_after_a_lowering_is_refused(self) -> None:
        # The lowering that drew the vias has made room at them already.
        for name in PDKS:
            with self.subTest(name):
                layout = _lowered(name)
                with self.assertRaisesRegex(
                    LayoutError,
                    r"state single cuts at vias before lowering the routing",
                ):
                    layout.state(single_cuts("link", at="vp", why=WHY))
                self.assertEqual(layout.single_cuts(), ())


class StaleSnapshotTest(unittest.TestCase):
    def test_a_lowering_applied_since_a_snapshot_makes_it_stale(self) -> None:
        """A lowering applied after a snapshot, even of an empty graph,
        makes the snapshot stale: the lowering's own result applies once,
        and a lowering on the earlier snapshot, which states there single
        cuts at vias that the layout refuses after that lowering, is
        refused."""
        prepared, _ = segment_cases.three_vias(pdks.load("gf180mcuD"))
        layout = prepared.layout
        empty = Graph(nodes=(), segments=())
        before = layout.snapshot()
        drawn = lower(layout.snapshot(), empty, {})
        layout.apply(drawn.routed)
        with self.assertRaisesRegex(LayoutError, "changed since the snapshot"):
            layout.apply(drawn.routed)
        late = single_cuts("link", at="vj", why=WHY)
        with self.assertRaisesRegex(LayoutError, "before lowering the routing"):
            layout.state(late)
        staged = lower(before.state(late), empty, {})
        with self.assertRaisesRegex(LayoutError, "changed since the snapshot"):
            layout.apply(staged.routed)


if __name__ == "__main__":
    unittest.main()
