"""Tests the lowering's refusals of requests whose values pass a 64-bit
type where the program takes them (decisions/authored_routing.md, "The
lowering's requests and its results ... are messages ..."), each a request
that the program `lower` refuses as the request's (`lowered.result_of`): two
orders of fixed objects at either end of 64 bits that a review found, one
held whatever the coordinates and one that can't hold; frames side by side
whose shapes the rows' `facing` would compute past 64 bits, the review's two
requests; and a wire and the metal of its net beside it whose common extent
passes 64 bits, which a first request refuses as far as the decks' 32 bits,
as does the room that it needs. Each refusal of a value past
64 bits, on both sides of its boundary, is held by the tests of the crate
that refuses it (constraints_tests.rs, placing_tests.rs,
row_places_tests.rs, proofs_tests.rs and the like)."""

from __future__ import annotations

import unittest

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import cell_pb2
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.routing import graph_pb2, lowered
from ic.ledare.layout.routing.lowering import lowering_pb2
from ic.ledare.layout.rows import placed_pb2
from ic.ledare.pdk import pdk as pdks

MOST = 2**63 - 1
LEAST = -(2**63)


def _difference(reason: str, a: str, b: str, value: int, unit: str = "nm") -> str:
    return (
        f"{reason}: {b} - {a} >= {value} {unit}, past the 64 bits in which the "
        "solve holds a difference"
    )


def _orders(first: str, second: str) -> lowering_pb2.LoweringRequest:
    """An exported native pin and two fixed, layerless objects at either end
    of 64 bits, `first` ordered left of `second`, on sky130A."""
    m = lowering_pb2.Request()
    m.placed.SetInParent()
    m.completion = lowering_pb2.Request.RULE
    m.rules.CopyFrom(pdks.load("sky130A").descriptor)
    m.circuit.name = m.circuit.module.name = "review"
    m.circuit.module.kind = circuit_pb2.Module.MANUFACTURABLE
    m.circuit.module.ports.add(name="a", direction=3)
    m.graph.nodes.add().pin.CopyFrom(
        graph_pb2.Pin(name="p", source="p", native_area=graph_pb2.Pin.OFF)
    )
    m.graph.exports.add(net="a", segment="p")
    pin = m.pins.add(name="p").shape
    pin.layer, pin.net = "m1", "a"
    pin.rect.x0, pin.rect.y0, pin.rect.x1, pin.rect.y1 = -100, -100, 100, 100
    for name, x0, x1 in (
        ("A", LEAST + 1000, LEAST + 2000),
        ("B", MOST - 1999, MOST - 999),
    ):
        o = m.objects.objects.add(name=name)
        o.rect.x0, o.rect.y0, o.rect.x1, o.rect.y1 = x0, 0, x1, 100
    m.graph.orders.add(
        direction=graph_pb2.SpatialOrder.LEFT_TO_RIGHT, items=[first, second]
    )
    return lowering_pb2.LoweringRequest(first=m)


class ReviewTest(unittest.TestCase):
    def test_an_order_held_whatever_the_coordinates_is_refused(self) -> None:
        # Its distance, 4005 nm past -2^64, held whatever the coordinates, as
        # both objects are fixed: refused all the same.
        result = lowered.result_of(_orders("A", "B"))
        self.assertEqual(result.failure.refused.kind, lowering_pb2.Refused.REQUEST)
        # A's right edge and the grid's space less B's left edge, rounded up
        # to the grid.
        distance = (LEAST + 2000) + 5 - (MOST - 1999)
        self.assertEqual(
            result.failure.refused.text,
            _difference(
                "orders[0]: A left of B", "$zero", "$zero", -(-distance // 5) * 5
            ),
        )

    def test_an_order_that_cant_hold_is_refused(self) -> None:
        result = lowered.result_of(_orders("B", "A"))
        self.assertEqual(result.failure.refused.kind, lowering_pb2.Refused.REQUEST)
        distance = (MOST - 999) + 5 - (LEAST + 1000)
        self.assertEqual(
            result.failure.refused.text,
            _difference(
                "orders[0]: B left of A", "$zero", "$zero", -(-distance // 5) * 5
            ),
        )


_WHY = "frames left and right: their shapes apart by the rules between them"


def _frames_rows() -> placed_pb2.Rows:
    """Two frames side by side, left and right, each of one row of its
    name, 100 nm square, and an m1 shape that the row owns, which the
    review's requests start from, aligned at their tops, their gap free."""
    rows = placed_pb2.Rows()
    for name, x in (("left", 0), ("right", 1000)):
        r = rows.rows.add(name=name, frame=name)
        _rect(r.envelope, x, 0, x + 100, 100)
        f = rows.frames.add(name=name, rows=[name], offset=x)
        _rect(f.envelope, x, 0, x + 100, 100)
        f.extent.CopyFrom(f.envelope)
        s = f.shapes.add(layer="m1", net=name)
        s.rect.CopyFrom(f.envelope)
        rows.owners.add(shape=len(rows.shapes), row=name)
        rows.shapes.add().CopyFrom(s)
    rows.frame_gaps.add(at_least=0)
    rows.align.side = placed_pb2.Align.TOP
    return rows


def _rect(target: cell_pb2.Rect, x0: int, y0: int, x1: int, y1: int) -> None:
    target.x0, target.y0, target.x1, target.y1 = x0, y0, x1, y1


def _frames_request(rows: placed_pb2.Rows) -> lowering_pb2.LoweringRequest:
    """A first request of ``rows`` alone, on sky130A."""
    m = lowering_pb2.Request()
    m.completion = lowering_pb2.Request.RULE
    m.rules.CopyFrom(pdks.load("sky130A").descriptor)
    m.circuit.name = m.circuit.module.name = "probe"
    m.graph.SetInParent()
    m.placed.native_rows.CopyFrom(rows)
    return lowering_pb2.LoweringRequest(first=m)


class FramesTest(unittest.TestCase):
    """Frames side by side whose shapes the rows' `facing` would compute past
    64 bits (row_places.rs's `readable`, `within_reach`), refused before it
    takes them: the review's two requests."""

    def test_the_reviews_requests_are_refused(self) -> None:
        across = _frames_rows()
        for s in (across.frames[0].shapes[0], across.shapes[0]):
            _rect(s.rect, MOST - 200, 0, MOST - 100, 100)
        edge = _frames_rows()
        r = edge.rows[1]
        r.offset = MOST - 1002
        _rect(r.envelope, 1000, MOST - 1002, 1100, MOST - 902)
        edge.frames[1].envelope.CopyFrom(r.envelope)
        edge.frames[1].extent.CopyFrom(r.envelope)
        del edge.owners[1:]
        e = edge.edges.add(shape=1)
        e.bottom.row = e.top.row = "right"
        e.bottom.above, e.top.above = 2000, 2100
        for rows, said in (
            (
                across,
                f"{_WHY}: {MOST + 40} nm across, as far as the rules between their "
                "shapes reach, past the 64 bits in which the rules take a distance",
            ),
            (
                edge,
                f"{_WHY}: frame right's shape 0, on m1, has an edge at "
                f"{MOST - 1002 + 2000} nm where the rows stand, past the 64 bits in "
                "which the rules take a coordinate",
            ),
        ):
            result = lowered.result_of(_frames_request(rows))
            self.assertEqual(result.failure.refused.kind, lowering_pb2.Refused.REQUEST)
            self.assertEqual(result.failure.refused.text, said)


def _tall_request(height: int, transposed: bool) -> lowering_pb2.Request:
    """A review's request on sky130A: a wire up m1 from pin p to pin q,
    ``height`` nm either side of the origin, beside metal of its net drawn
    before the routing 100 nm to its right, joined to both pins, whose
    common extent with the wire passes 64 bits where ``height`` passes
    2^62; ``transposed``, a wire to the right and the metal above it."""
    m = lowering_pb2.Request()
    m.completion = lowering_pb2.Request.RULE
    m.rules.CopyFrom(pdks.load("sky130A").descriptor)
    m.circuit.name = m.circuit.module.name = "review"
    m.circuit.module.kind = circuit_pb2.Module.MANUFACTURABLE
    m.circuit.module.ports.add(name="x", direction=circuit_pb2.Port.INOUT)
    m.circuit.module.netlist.nets.append("x")

    def at(target: cell_pb2.Rect, x0: int, y0: int, x1: int, y1: int) -> None:
        if transposed:
            x0, y0, x1, y1 = y0, x0, y1, x1
        _rect(target, x0, y0, x1, y1)

    h = height
    for r in ((240, -h, 380, h), (0, -h, 380, -h + 140), (0, h - 140, 380, h)):
        s = m.placed.shapes.add(layer="m1", net="x")
        at(s.rect, *r)
    at(m.placed.extent, 0, -h, 380, h)
    for name, (y0, y1) in (("p", (-h, -h + 140)), ("q", (h - 140, h))):
        pin = m.pins.add(name=name)
        pin.shape.layer, pin.shape.net = "m1", "x"
        at(pin.shape.rect, 0, y0, 140, y1)
        m.graph.nodes.add().pin.CopyFrom(
            graph_pb2.Pin(name=name, source=name, native_area=graph_pb2.Pin.OFF)
        )
    m.graph.segments.add(
        name="wire",
        layer="m1",
        start="p",
        end="q",
        direction=graph_pb2.Segment.RIGHT if transposed else graph_pb2.Segment.UP,
    )
    m.objects.SetInParent()
    return m


class FillsAndProofTest(unittest.TestCase):
    """A review's request, whose gap's extent passes 64 bits, which the proof
    takes as far as the decks' 32 bits."""

    def test_a_gap_whose_extent_passes_64_bits(self) -> None:
        # The review's: a wire and the metal of its net beside it 100 nm
        # away, along y and along x, their common extent 2^63 - 8 nm long,
        # within 64 bits, and 1000 nm longer, past them, which the proof
        # takes exactly (proofs.rs's `unfilled`) as far as the decks' 32 bits,
        # which a first request refuses, and so does the room that it needs,
        # whose crossings' discovery meets the refusal in the same single-cut
        # pass, which ends it (decisions/authored_routing.md, "A room's
        # search and its builds go on only past a conflict of the
        # constraints, ..."), where it went on to no room.
        for height in ((2**62 // 5) * 5, (2**62 // 5) * 5 + 500):
            for transposed in (False, True):
                wire = (
                    Rect(-height, 0, height, 140)
                    if transposed
                    else Rect(0, -height, 140, height)
                )
                message = _tall_request(height, transposed)
                with self.subTest(height=height, transposed=transposed):
                    for entry, request in (
                        ("first", lowering_pb2.LoweringRequest(first=message)),
                        (
                            "needed_room",
                            lowering_pb2.LoweringRequest(needed_room=message),
                        ),
                    ):
                        found = lowered.result_of(request)
                        self.assertEqual(
                            found.failure.refused.kind,
                            lowering_pb2.Refused.REQUEST,
                            entry,
                        )
                        self.assertEqual(
                            found.failure.refused.text,
                            f"m1 (x): {wire}, with the rules' 140 nm around it, past "
                            "the 32 bits in which the decks take a coordinate",
                            entry,
                        )


if __name__ == "__main__":
    unittest.main()
