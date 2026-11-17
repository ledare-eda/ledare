"""A graph's within, from graph.py's record through its message to the
lowering's program and back as what it drew or refused: the dogleg's spine
held at a band's right end, its edge flush with the band's where the grid
reaches it and inside it where it doesn't, and withins of what holds no
shape of its own, of no object or of no name refused in the program's
words, by their labels. What a within states and refuses is held by the crates' tests
(graph_rows_relations_tests.rs, proofs_tests.rs, passes_tests.rs)."""

from __future__ import annotations

import re
import unittest
from dataclasses import replace

from ic.ledare.layout.errors import LayoutError
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.routing import segment_cases
from ic.ledare.layout.routing.graph import Within
from ic.ledare.layout.routing.lowered import lower
from ic.ledare.layout.routing.lowering import Object
from ic.ledare.pdk import pdk as pdks


class WithinTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdks.load("gf180mcuD")

    def spine(self, *withins: Within, band: Rect | None = None) -> Rect:
        """The dogleg's spine as drawn, its m1 wire up between R0 and R1,
        which its order keeps it between, with ``withins`` and an object
        ``band`` at ``band``."""
        fixture = segment_cases.prepare(self.pdk, "dogleg")
        objects = dict(fixture.objects)
        if band is not None:
            objects["band"] = Object(band)
        graph = replace(segment_cases.program("dogleg"), withins=withins)
        drawn = lower(fixture.layout.snapshot(), graph, fixture.pins, objects)
        (wire,) = (s.rect for o, s in drawn.shapes if o == "link.spine")
        return wire

    def test_a_spine_held_at_a_bands_right_end_stands_flush_with_it(self) -> None:
        fixture = segment_cases.prepare(self.pdk, "dogleg")
        grid = fixture.layout.tech.grid
        r0, r1 = fixture.objects["R0"].rect, fixture.objects["R1"].rect
        # Halfway between R0 and R1, down to the grid, a band from R0's
        # right edge whose own ends 2 nm short of the next grid step. The
        # spine's wire, its least width an even number of grid steps about
        # its point, which stands on the grid, has its right edge on the
        # grid: at the band's right end, the greatest grid step at or left
        # of the band's edge, ``middle``, flush but for those 2 nm short of
        # a step. Rounded out, it would stand a step past ``middle``, past
        # the band; held to the band's edge exactly, nowhere.
        middle = (r0.x1 + (r1.x0 - r0.x1) // 2) // grid * grid
        band = Rect(r0.x1, r0.y0, middle + grid - 2, r1.y1)
        held = Within("c", "link.spine", "band", "right", ("m1",))
        self.assertEqual(self.spine(held, band=band).x1, middle)
        # Unheld, the graph's order takes the spine as far left as R0's
        # order lets it, short of the middle.
        self.assertLess(self.spine(band=band).x1, middle)

    def test_a_within_of_no_items_own_shape_or_of_no_object_is_refused(self) -> None:
        # A turn of the dogleg's is a junction, whose shapes are the
        # wires' ends that meet there; R9 is no object; and a within needs a
        # name, which its rows name as their source. Each refusal names the
        # within by its label, else by its name.
        for within, refused in (
            (
                Within("c", "link.after_leave", "R0", label="c in R0"),
                "c in R0: link.after_leave is no via or segment of the graph, "
                "which a within holds",
            ),
            (
                Within("c", "link.spine", "R9"),
                "within c: R9 is no object of the placement",
            ),
            (
                Within("", "link.spine", "R0"),
                "within '': withins need nonempty names, which their rows name "
                "as their source",
            ),
        ):
            with self.subTest(refused=refused):
                with self.assertRaisesRegex(LayoutError, re.escape(refused)):
                    self.spine(within)


if __name__ == "__main__":
    unittest.main()
