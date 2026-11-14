"""Tests the cell's edges' refusals of what raised a bare exception on a
request that decodes (proposals/lowering_in_rust.md, step 6): a frame of no
row, where frames stand side by side and the edges move with each frame's
top and bottom rows, which raised IndexError; a frame none of whose shapes
is drawn before the routing, where the cell abuts and the edge keeps their
margins; and an extent of the shapes drawn before the routing without any
shape, where the cell abuts, both a `max()` of nothing, a ValueError. Each
request is the hand-written drawing request's first
(testdata/drawing.txtpb), edited, its rows the hand-written ones
(testdata/rows.txtpb) where frames stand."""

from __future__ import annotations

import unittest
from pathlib import Path

from google.protobuf import text_format

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.errors import LayoutError
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.routing import graph_pb2
from ic.ledare.layout.routing.graph import Boundary
from ic.ledare.layout.routing.lowering import graph_rows, lowering_pb2, messages
from ic.ledare.layout.routing.lowering.constraints import Constraints
from ic.ledare.layout.routing.lowering.request import Request
from ic.ledare.layout.rows import placed_pb2
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdks
from ic.ledare.pdk.pdk import Pdk

TESTDATA = Path(__file__).parent / "testdata"

PDKS = ("sky130A", "gf180mcuD")


def _request(
    pdk: str,
    *,
    frames: bool = False,
    empty_frame: bool = False,
    undrawn: bool = False,
    shapes: bool = True,
) -> Request:
    """The hand-written first request on `pdk`, abutting at its top and its
    left, with a boundary on each side: its rows the hand-written ones where
    `frames`, with a third frame of no row where `empty_frame`, their shapes
    drawn but where `undrawn`; its shapes none but where `shapes`."""
    drawing = text_format.Parse(
        (TESTDATA / "drawing.txtpb").read_text(), lowering_pb2.Drawing()
    )
    m = drawing.first
    m.rules.CopyFrom(pdks.load(pdk).descriptor)
    kept = [s for s in m.stated if not s.HasField("two_cuts")]
    del m.stated[:]
    m.stated.extend(kept)
    placed = m.placed
    if frames:
        rows = text_format.Parse(
            (TESTDATA / "rows.txtpb").read_text(), placed_pb2.Rows()
        )
        # Two frames of a row each: no gap between rows.
        del rows.least[:]
        del rows.stated[:]
        if empty_frame:
            f = rows.frames.add(name="empty", offset=9000)
            f.envelope.x0, f.envelope.y0, f.envelope.x1, f.envelope.y1 = (
                8000,
                0,
                9000,
                100,
            )
            f.extent.CopyFrom(f.envelope)
            rows.frame_gaps.add(nm=0)
        placed.native_rows.CopyFrom(rows)
        if not undrawn:
            placed.shapes.extend(rows.shapes)
    if not shapes:
        del placed.shapes[:]
    del placed.abutting[:]
    placed.abutting.extend((circuit_pb2.Port.TOP, circuit_pb2.Port.LEFT))
    g = m.graph
    del g.nodes[:]
    del g.segments[:]
    del g.orders[:]
    for name, side in (
        ("bt", graph_pb2.Boundary.TOP),
        ("bb", graph_pb2.Boundary.BOTTOM),
        ("bl", graph_pb2.Boundary.LEFT),
    ):
        g.nodes.add().boundary.CopyFrom(
            graph_pb2.Boundary(name=name, layer="m2", side=side)
        )
    return messages.request_of_message(m)


def _edges(request: Request, *sides: str) -> Constraints:
    """The constraints that the cell's edges reached by the boundaries
    `sides` state of `request`, its rows and their offsets where it has
    native rows."""
    tech = Tech(Pdk(request.rules))
    rows = request.placed.native_rows
    rows_at = None
    if rows is not None:
        rows_at = {"$row." + r.name: r.offset for r in rows.rows}
        rows_at.update({"$frame." + f.name: f.offset for f in rows.frames})
    nodes = {n.name: n for n in request.graph.nodes}
    boundaries = [nodes[s] for s in sides]
    assert all(isinstance(b, Boundary) for b in boundaries)
    caps = {b: [Shape("m2", Rect(-70, -70, 70, 70), "n")] for b in nodes}
    constraints = Constraints(tech.grid, {})
    graph_rows.edges(
        request,
        constraints,
        caps,
        [b for b in boundaries if isinstance(b, Boundary)],
        rows,
        rows_at,
        tech=tech,
    )
    return constraints


class EdgesTest(unittest.TestCase):
    def test_the_requests_edges_hold_what_is_drawn(self) -> None:
        # As written, with frames and without, every edge holds.
        for pdk in PDKS:
            with self.subTest(pdk):
                plain = _edges(_request(pdk), "bt", "bl")
                framed = _edges(_request(pdk, frames=True), "bt", "bb", "bl")
                self.assertEqual(
                    [e.reason for e in plain.edges if e.reason.startswith("shapes")],
                    [
                        "shapes drawn before within the cell's left edge, by their "
                        "margins, as the cell abuts there",
                        "shapes drawn before within the cell's top edge, by their "
                        "margins, as the cell abuts there",
                    ],
                )
                self.assertEqual(
                    [e.before for e in framed.edges if e.after == "$top"][-2:],
                    ["$row.upper", "$row.cc"],
                )

    def test_a_frame_of_no_row_is_refused(self) -> None:
        for pdk in PDKS:
            for side in ("bt", "bb", "bl"):
                with self.subTest(pdk, side=side):
                    with self.assertRaisesRegex(
                        LayoutError,
                        r"^frame empty holds no row, where the cell's edges move "
                        r"with each frame's top and bottom rows$",
                    ):
                        _edges(_request(pdk, frames=True, empty_frame=True), side)

    def test_a_frame_whose_shapes_arent_drawn_is_refused_where_the_cell_abuts(
        self,
    ) -> None:
        for pdk in PDKS:
            with self.subTest(pdk):
                request = _request(pdk, frames=True, undrawn=True)
                with self.assertRaisesRegex(
                    LayoutError,
                    r"^frame right: none of its shapes is among those drawn before "
                    r"the routing, whose margins the cell's top edge keeps, as the "
                    r"cell abuts there$",
                ):
                    _edges(request, "bt")
                # Where the cell doesn't abut, the frame's extent holds it.
                _edges(request, "bb")

    def test_an_extent_without_shapes_is_refused_where_the_cell_abuts(self) -> None:
        for pdk in PDKS:
            with self.subTest(pdk):
                request = _request(pdk, shapes=False)
                self.assertIsNotNone(request.placed.extent)
                with self.assertRaisesRegex(
                    LayoutError,
                    r"^the request gives an extent of the shapes drawn before the "
                    r"routing but no shape, whose margins the cell's top edge keeps, "
                    r"as the cell abuts there$",
                ):
                    _edges(request, "bt")
                # Where the cell doesn't abut, the extent holds the edge.
                _edges(request, "bb")


if __name__ == "__main__":
    unittest.main()
