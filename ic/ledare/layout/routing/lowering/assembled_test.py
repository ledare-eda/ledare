"""Tests the program's refusal of an access from a pin of the routing whose
landing names no node of the graph, on both PDKs, in the words of the
accesses' bounds, and of an access from no pin of the routing, as the
program's result (`lowered.result_of`). Each request is the hand-written
drawing request's first (testdata/drawing.txtpb), without its order,
edited. The assembly's refusals of the values that it gives the rules in 64
bits (decisions/authored_routing.md, "The lowering's requests and its
results ... are messages ..."), a via's regions and a rail window's middle,
are held by the crate `graph_footprints`' tests (graph_footprints_tests.rs)."""

from __future__ import annotations

import unittest
from pathlib import Path

from google.protobuf import text_format

from ic.ledare.layout.routing import graph_pb2, lowered
from ic.ledare.layout.routing.lowering import lowering_pb2
from ic.ledare.pdk import pdk as pdks

TESTDATA = Path(__file__).parent / "testdata"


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


if __name__ == "__main__":
    unittest.main()
