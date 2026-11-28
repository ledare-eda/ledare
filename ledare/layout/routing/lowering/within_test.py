"""A within by its points at an end or on layers, refused by the way there,
graph_messages.py's writer of the graph's message (`_within_message`),
before any request reaches the program: the Python's own, which step 17
deletes with the writer. The program's own refusal of those withins, of a
message whose within is set by its points after the way there, and what it
makes of the dogleg's withins, are the drawing's lowering cases'
(ledare/layout/draw/lowering_cases/within_tests.rs)."""

from __future__ import annotations

import unittest
from dataclasses import replace

from ledare.layout.errors import LayoutError
from ledare.layout.geometry import Rect
from ledare.layout.routing import segment_cases
from ledare.layout.routing.graph import Within
from ledare.layout.routing.lowered import lower
from ledare.layout.routing.lowering import Object
from ledare.pdk import pdk as pdks


class WithinTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdks.load("gf180mcuD")

    def test_the_way_there_refuses_a_within_by_its_points_at_an_end_or_on_layers(
        self,
    ) -> None:
        # The way there refuses each at the within's label as it writes the
        # graph's message: no request reaches the program.
        fixture = segment_cases.prepare(self.pdk, "dogleg")
        objects = dict(fixture.objects)
        objects["band"] = Object(Rect(0, 0, 1000, 1000))

        for held, refused in (
            (
                Within("c", "link.spine", "band", "left", label="the spine"),
                "the spine: a within by its points takes no end, left, as a point "
                "flush with band's left edge would put half of link.spine past it",
            ),
            (
                Within("c", "link.spine", "band", "right"),
                "within c: a within by its points takes no end, right, as a point "
                "flush with band's right edge would put half of link.spine past it",
            ),
            (
                Within("c", "link.spine", "band", layers=("m1",)),
                "within c: a within by its points names no layers, m1, as it holds "
                "no shape whose layer they would choose",
            ),
        ):
            graph = segment_cases.program("dogleg")
            with self.subTest(refused=refused):
                with self.assertRaises(LayoutError) as there:
                    lower(
                        fixture.layout.snapshot(),
                        replace(graph, withins=(replace(held, points=True),)),
                        fixture.pins,
                        objects,
                    )
                self.assertEqual(str(there.exception), refused)


if __name__ == "__main__":
    unittest.main()
