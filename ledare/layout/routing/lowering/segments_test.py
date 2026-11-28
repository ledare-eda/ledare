"""graph.py's sugar on segment_cases' specimens: `path` expands to the same
graph, and the same cell, as the segments written by hand, the graph's
Python source builds it again, and a path names its segments and turns: the
Python's own, which step 17 deletes with graph.py's sugar. What the lowering
makes of the specimens and of pins alone, bends, branches, vias and spatial
edits, are the drawing's lowering cases'
(ledare/layout/draw/lowering_cases/segments_tests.rs)."""

from __future__ import annotations

import unittest
from collections.abc import Callable
from typing import cast

from ledare.layout.layout import LayoutError
from ledare.layout.routing import segment_cases as cases
from ledare.layout.routing.graph import Graph, Leg, Via, path
from ledare.pdk import pdk as pdks

KINDS: tuple[cases.Kind, ...] = ("bend", "transition", "branch", "dogleg")


class SegmentsTest(unittest.TestCase):
    def test_same_core_and_path_expansion_on_both_pdks(self) -> None:
        for pdk_name in ("sky130A", "gf180mcuD"):
            for kind in KINDS:
                with self.subTest(pdk=pdk_name, kind=kind):
                    pdk = pdks.load(pdk_name)
                    explicit = cases.build(pdk, kind)
                    sugar = cases.build(pdk, kind, sugar=True)
                    self.assertEqual(explicit.graph, sugar.graph)
                    self.assertEqual(explicit.cell.proto(), sugar.cell.proto())
                    namespace: dict[str, object] = {}
                    exec(explicit.graph.python(), namespace)
                    self.assertEqual(
                        cast(Callable[[], Graph], namespace["build"])(), explicit.graph
                    )
                    self.assertEqual(
                        sum(isinstance(n, Via) for n in explicit.graph.nodes),
                        2 if kind == "transition" else 0,
                    )

    def test_path_exposes_named_segments_and_turns(self) -> None:
        route = path(
            "signal",
            "a",
            "b",
            layer="m3",
            legs=[Leg("across", "right"), Leg("drop", "down")],
        )
        self.assertEqual(route.segment("drop"), "signal.drop")
        self.assertEqual(route.turn("across"), "signal.after_across")
        with self.assertRaisesRegex(LayoutError, "no turn"):
            route.turn("drop")


if __name__ == "__main__":
    unittest.main()
