"""Tests the assembly's refusals of what raised a bare exception on a request
that decodes (proposals/lowering_in_rust.md, step 6): an access from a pin
of the routing whose landing names no node of the graph, which
`proofs.native_joints` read as a KeyError, now refused in the words of the
accesses' bounds, which come after it; and the two values that the
assembly gives the rules' `_core` in 64 bits (decisions/authored_routing.md,
"The lowering's requests and its results ... are messages ..."): a via's
regions, which a width's arrays past 64 bits take there, and a rail
window's middle. Each request is the hand-written drawing request's first
(testdata/drawing.txtpb), without its order, edited."""

from __future__ import annotations

import unittest
from pathlib import Path

from google.protobuf import text_format

from ic.ledare.layout.cell import Shape
from ic.ledare.layout.errors import LayoutError
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.routing import graph_pb2, lowered
from ic.ledare.layout.routing.lowering import graph_footprints, lowering_pb2
from ic.ledare.pdk import pdk as pdks

TESTDATA = Path(__file__).parent / "testdata"

MOST = 2**63 - 1


def _first(pdk: str = "sky130A") -> lowering_pb2.Request:
    drawing = text_format.Parse(
        (TESTDATA / "drawing.txtpb").read_text(), lowering_pb2.Drawing()
    )
    m = drawing.first
    m.rules.CopyFrom(pdks.load(pdk).descriptor)
    # Its order of rows that the request doesn't hold, which the assembly
    # refuses first.
    del m.graph.orders[:]
    return m


class AccessTest(unittest.TestCase):
    def test_an_access_that_lands_on_no_node_is_refused(self) -> None:
        for pdk in ("sky130A", "gf180mcuD"):
            m = _first(pdk)
            m.graph.accesses.add(
                name="acc", pin="pa", landing="nowhere", side=graph_pb2.NativeAccess.UP
            )
            result = lowered.result_of(lowering_pb2.LoweringRequest(first=m))
            with self.subTest(pdk=pdk):
                self.assertEqual(
                    result.failure.refused.kind, lowering_pb2.Refused.REQUEST
                )
                self.assertEqual(
                    result.failure.refused.text,
                    "acc: access needs a native pin, via and vertical side",
                )
        # An access from no pin of the routing is no joint, as before.
        m = _first()
        m.graph.accesses.add(
            name="acc", pin="nothing", landing="nowhere", side=graph_pb2.NativeAccess.UP
        )
        result = lowered.result_of(lowering_pb2.LoweringRequest(first=m))
        self.assertEqual(
            result.failure.refused.text,
            "acc: access needs a native pin, via and vertical side",
        )


class RulesTest(unittest.TestCase):
    def test_a_vias_regions(self) -> None:
        from ic.ledare.layout.routing.graph import Via

        via = Via("v", "m1", "m2")
        held = {"via1": Rect(-MOST - 1, -MOST - 1, MOST, MOST)}
        self.assertIs(graph_footprints._regions_held(via, held), held)
        # Each edge past 64 bits, the others within them.
        for past in (
            Rect(-MOST - 2, -5, 5, 5),
            Rect(-5, -MOST - 2, 5, 5),
            Rect(-5, -5, MOST + 1, 5),
            Rect(-5, -5, 5, MOST + 1),
        ):
            given = {"via1": Rect(-5, -5, 5, 5), "via2": past}
            with self.subTest(past=past), self.assertRaises(LayoutError) as caught:
                graph_footprints._regions_held(via, given)
            self.assertEqual(
                str(caught.exception),
                f"v: its via2 cuts' region {past}, past the 64 bits in which "
                "the rules take a rectangle",
            )

    def test_a_rail_windows_middle(self) -> None:
        # A pin that a choice's two cuts centre across its rail: its window
        # from the terminal's bottom to its top, less the pads' reach, whose
        # middle passes 64 bits where both edges stand near the top.
        from ic.ledare.layout.routing.lowering.reading import RowsHeld
        from ic.ledare.layout.tech import Tech
        from ic.ledare.pdk.pdk import Pdk

        tech = Tech(Pdk(pdks.load("sky130A").descriptor))
        held = RowsHeld(None, {}, {}, {}, {}, {}, {}, {}, [], [])
        terminal = Shape("m1", Rect(0, MOST - 1000, 100, MOST), "a")
        # Pads about the point: a middle within 64 bits. Pads far below it:
        # both edges of the window past them, and its middle.
        found = graph_footprints._window(
            tech, held, "p", terminal, [Rect(-5, -5, 5, 5)], True, ""
        )
        self.assertEqual(
            [d[:3] for d in found],
            [
                ("$zero", "p.x", 5),
                ("p.x", "$zero", -95),
                ("$zero", "p.y", MOST - 502),
                ("p.y", "$zero", -(MOST - 502)),
            ],
        )
        # A window whose two edges' sum is odd, its middle rounded down,
        # then to the grid; and one of no height, which isn't centred.
        for rect, pad, wanted in (
            (Rect(0, 0, 100, 99), Rect(-5, -5, 5, 5), (5, -95, 45, -45)),
            (Rect(0, 0, 100, 10), Rect(-3, -3, 3, 7), (3, -97, 3, -3)),
        ):
            found = graph_footprints._window(
                tech, held, "p", Shape("m1", rect, "a"), [pad], True, ""
            )
            with self.subTest(rect=rect):
                self.assertEqual(tuple(d[2] for d in found), wanted)
        far = Rect(-5, -(2**62) - 10, 5, -(2**62))
        middle = ((MOST - 1000 - far.y0) + (MOST - far.y1)) // 2
        with self.assertRaises(LayoutError) as caught:
            graph_footprints._window(tech, held, "p", terminal, [far], True, "")
        self.assertEqual(
            str(caught.exception),
            f"p: the middle of its native m1 pin window, {middle} nm, past the 64 "
            "bits in which the rules take a length",
        )


if __name__ == "__main__":
    unittest.main()
