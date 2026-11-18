"""A graph's within, from graph.py's record through its message to the
lowering's program and back as what it drew or refused: the dogleg's spine
held at a band's right end, its edge flush with the band's where the grid
reaches it and inside it where it doesn't, and by its points within a band
narrower than its wire, as its turn, a junction, is by its point on each
PDK; withins of what holds no shape of its own, of no object or of no name
refused in the program's words, by their labels; and
one by its points at an end or on layers refused in the same words by the
program as by the way there. What a within states and refuses is held by
the crates' tests (graph_rows_relations_tests.rs, proofs_tests.rs,
passes_tests.rs)."""

from __future__ import annotations

import re
import unittest
from dataclasses import replace

from ic.ledare.layout.errors import LayoutError
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.routing import segment_cases
from ic.ledare.layout.routing.graph import Within
from ic.ledare.layout.routing.lowered import first, lower, request_of, result_of
from ic.ledare.layout.routing.lowering import Object, lowering_pb2
from ic.ledare.pdk import pdk as pdks


class WithinTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdks.load("gf180mcuD")

    def spine(
        self, *withins: Within, band: Rect | None = None, pdk: pdks.Pdk | None = None
    ) -> Rect:
        """The dogleg's spine as drawn on ``pdk``, this case's where None,
        its m1 wire up between R0 and R1, which its order keeps it between,
        with ``withins`` and an object ``band`` at ``band``."""
        fixture = segment_cases.prepare(pdk or self.pdk, "dogleg")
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

    def test_a_spine_held_by_its_points_stands_its_wire_past_a_narrower_band(
        self,
    ) -> None:
        # A band 100 nm wide, from 50 nm left of the middle between R0 and
        # R1, down to the grid, narrower than the spine's m1 wire. Held by
        # its points, the spine's x stands within the band, and the graph's
        # order takes it as low as the band lets it, at its left edge, a
        # grid step: the wire about it stands half its width past the edge.
        # Unheld, the spine stands left of the band (the case above).
        fixture = segment_cases.prepare(self.pdk, "dogleg")
        grid = fixture.layout.tech.grid
        r0, r1 = fixture.objects["R0"].rect, fixture.objects["R1"].rect
        middle = (r0.x1 + (r1.x0 - r0.x1) // 2) // grid * grid
        band = Rect(middle - 50, r0.y0, middle + 50, r1.y1)
        wire = self.spine(Within("c", "link.spine", "band", points=True), band=band)
        self.assertGreater(wire.x1 - wire.x0, band.x1 - band.x0)
        self.assertEqual((wire.x0 + wire.x1) // 2, band.x0)
        self.assertLess(self.spine(band=band).x1, band.x0)

    def test_a_turn_held_by_its_point_stands_within_a_band_on_each_pdk(
        self,
    ) -> None:
        # The dogleg's turn after its leave, link.after_leave, a junction,
        # where its spine starts up: held by its point within a band 100 nm
        # wide, from 50 nm left of the middle between R0 and R1, down to
        # the grid, as the spine is above. The junction's x is the spine's,
        # the middle of its wire, which the graph's order takes as low as
        # the band lets it, its left edge, a grid step. Unheld, the spine
        # stands left of the band.
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=name):
                pdk = pdks.load(name)
                fixture = segment_cases.prepare(pdk, "dogleg")
                grid = fixture.layout.tech.grid
                r0, r1 = fixture.objects["R0"].rect, fixture.objects["R1"].rect
                middle = (r0.x1 + (r1.x0 - r0.x1) // 2) // grid * grid
                band = Rect(middle - 50, r0.y0, middle + 50, r1.y1)
                held = Within("c", "link.after_leave", "band", points=True)
                wire = self.spine(held, band=band, pdk=pdk)
                self.assertEqual((wire.x0 + wire.x1) // 2, band.x0)
                self.assertLess(self.spine(band=band, pdk=pdk).x1, band.x0)

    def test_a_within_by_its_points_at_an_end_or_on_layers_is_refused_alike(
        self,
    ) -> None:
        # The program refuses each as the way there does, in the same
        # words, at the within's label (graph_messages.py's
        # `_within_message`, proofs.rs's `withins_checked`): the program
        # reads a message whose within is set by its points after the way
        # there, which took it of the item's shapes.
        fixture = segment_cases.prepare(self.pdk, "dogleg")
        objects = dict(fixture.objects)
        objects["band"] = Object(Rect(0, 0, 1000, 1000))

        def by_points(
            message: lowering_pb2.LoweringRequest,
        ) -> lowering_pb2.Result:
            for within in message.first.graph.withins:
                within.points = True
            return result_of(message)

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
            graph = replace(segment_cases.program("dogleg"), withins=(held,))
            with self.subTest(refused=refused):
                with self.assertRaises(LayoutError) as there:
                    lower(
                        fixture.layout.snapshot(),
                        replace(graph, withins=(replace(held, points=True),)),
                        fixture.pins,
                        objects,
                    )
                self.assertEqual(str(there.exception), refused)
                request = request_of(
                    fixture.layout.snapshot(), graph, fixture.pins, objects
                )
                with self.assertRaises(LayoutError) as program:
                    first(request, by_points)
                self.assertEqual(str(program.exception), refused)

    def test_a_within_of_no_items_own_shape_or_of_no_object_is_refused(self) -> None:
        # A turn of the dogleg's is a junction, whose shapes are the
        # wires' ends that meet there, so a within holds it by its point
        # alone; a pin, by its point too, is none of what a within holds;
        # R9 is no object; and a within needs a name, which its rows name as
        # their source. Each refusal names the within by its label, else by
        # its name.
        for within, refused in (
            (
                Within("c", "link.after_leave", "R0", label="c in R0"),
                "c in R0: link.after_leave is a junction, which only a within by "
                "its points holds, as its shapes are those of the vias and the "
                "wires' ends that stand at it",
            ),
            (
                Within("c", "a", "R0", points=True),
                "within c: a is no via, junction or segment of the graph, which a "
                "within by its points holds",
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
