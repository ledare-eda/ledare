"""Tests the program's refusal of a request whose spacing's `times` its least
spacing passes the 64 bits of a layout's lengths, 2^62 its own spaces, as
the program's result (`lowered.result_of`; decisions/authored_routing.md,
"The lowering's requests and its results ... are messages ..."). The
request is the hand-written drawing request's first
(testdata/drawing.txtpb), edited. The reading's refusals on both sides of
the bound, on both PDKs, are held by the crate `spacings`' tests
(spacings_tests.rs)."""

from __future__ import annotations

import unittest
from pathlib import Path

from google.protobuf import text_format

from ic.ledare.layout.routing import lowered
from ic.ledare.layout.routing.lowering import lowering_pb2
from ic.ledare.pdk import pdk as pdks

TESTDATA = Path(__file__).parent / "testdata"


def _first(pdk: str = "sky130A") -> lowering_pb2.Request:
    """The hand-written drawing request's first request, its rules `pdk`'s."""
    drawing = text_format.Parse(
        (TESTDATA / "drawing.txtpb").read_text(), lowering_pb2.Drawing()
    )
    first = drawing.first
    first.rules.CopyFrom(pdks.load(pdk).descriptor)
    return first


class SpacingTest(unittest.TestCase):
    def test_a_first_request_of_a_spacing_past_64_bits_is_refused(self) -> None:
        # Of the reading's spacing of x from vss, unfinished, 2^62 times.
        first = _first()
        first.placed.frozen = False
        first.circuit.module.netlist.nets[:] = ["x", "vss"]
        shape = first.placed.shapes.add(layer="m2", net="vss")
        shape.rect.x0, shape.rect.y0, shape.rect.x1, shape.rect.y1 = 2000, 0, 2400, 400
        first.graph.spacings.add(name="apart", a=["x"], b=["vss"], times=2**62)
        result = lowered.result_of(lowering_pb2.LoweringRequest(first=first))
        refused = result.failure.refused
        self.assertEqual(refused.kind, lowering_pb2.Refused.REQUEST)
        self.assertEqual(
            refused.text,
            f"spacing apart: times={2**62} times m2's least spacing, 0.14 um, is past "
            "the 64 bits of a layout's lengths",
        )


if __name__ == "__main__":
    unittest.main()
