"""Tests the reading's refusals of what no message holds, or of what raised a
bare exception, on a request that decodes (proposals/lowering_in_rust.md,
step 6): a spacing whose `times` its least spacing passes the 64 bits that
the snap to the grid holds, taken at the most and refused one grid step past
it on both PDKs, and refused at 2^62 its own spaces as the program's result;
a rail taller than 2^63 − 1 nm that a segment continues; and the frames'
first frame of no row, where the solve decides the frames. Each request is
the hand-written drawing request's first (testdata/drawing.txtpb), edited."""

from __future__ import annotations

import unittest
from pathlib import Path

from google.protobuf import text_format

from ic.ledare.layout.errors import LayoutError
from ic.ledare.layout.routing import graph_pb2, lowered
from ic.ledare.layout.routing.graph import Spacing
from ic.ledare.layout.routing.lowering import (
    lowering_pb2,
    messages,
    proofs,
    row_places,
)
from ic.ledare.layout.routing.lowering.spacings import spaces_asked
from ic.ledare.layout.rows import placed_pb2
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdks
from ic.ledare.pdk.pdk import Pdk

TESTDATA = Path(__file__).parent / "testdata"


def _first(pdk: str = "sky130A") -> lowering_pb2.Request:
    """The hand-written drawing request's first request, its rules `pdk`'s."""
    drawing = text_format.Parse(
        (TESTDATA / "drawing.txtpb").read_text(), lowering_pb2.Drawing()
    )
    first = drawing.first
    first.rules.CopyFrom(pdks.load(pdk).descriptor)
    return first


def _rows() -> placed_pb2.Rows:
    return text_format.Parse((TESTDATA / "rows.txtpb").read_text(), placed_pb2.Rows())


class SpacingTest(unittest.TestCase):
    def test_a_distance_past_64_bits_is_refused_at_its_first_metal(self) -> None:
        for pdk, space in (("sky130A", "0.14"), ("gf180mcuD", "0.28")):
            descriptor = pdks.load(pdk).descriptor
            # Each metal from m2 up of a least space of 5 nm: 5 nm times
            # `times` at the most that the snap holds, `(2**63 - 1) // 5 * 5`,
            # taken, and one grid step past it refused, at m2.
            edited = type(descriptor)()
            edited.CopyFrom(descriptor)
            for layer in edited.layout.layers:
                if layer.name in edited.layout.metals[1:]:
                    layer.min_space_nm = 5
            tech = Tech(Pdk(edited))
            most = (2**63 - 1) // 5 * 5
            self.assertEqual(tech.grid, 5)
            found = spaces_asked(tech, (Spacing("apart", ("a",), ("b",), most // 5),))
            self.assertEqual(
                {layer: least.distance for (_, layer), least in found.items()},
                dict.fromkeys(("m2", "m3", "m4", "m5"), most),
            )
            with self.assertRaisesRegex(
                LayoutError,
                rf"^spacing apart: times={most // 5 + 1} times m2's least spacing, "
                r"0.005 um, is past the 64 bits of a layout's lengths$",
            ):
                spaces_asked(tech, (Spacing("apart", ("a",), ("b",), most // 5 + 1),))
            with self.assertRaisesRegex(
                LayoutError,
                rf"^spacing apart: times={2**62} times m2's least spacing, {space} um, "
                r"is past the 64 bits of a layout's lengths$",
            ):
                spaces_asked(
                    Tech(Pdk(descriptor)), (Spacing("apart", ("a",), ("b",), 2**62),)
                )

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


class RailTest(unittest.TestCase):
    def test_a_rail_past_64_bits_is_refused_where_a_segment_continues_it(self) -> None:
        for low, high, refused in (
            (-170, 170, None),
            (
                -(2**63),
                2**63 - 6,
                "c: continues tap.rail, which is 1.84467e+16 um across it, past the "
                "64 bits of a wire's width",
            ),
        ):
            first = _first()
            rows = first.placed.native_rows
            rows.Clear()
            row = rows.rows.add(name="tap")
            row.envelope.x0, row.envelope.y0 = -1000, min(low, -200)
            row.envelope.x1, row.envelope.y1 = 1000, max(high, 200)
            row.rail.name = "tap.rail"
            row.rail.shape.layer, row.rail.shape.net = "m1", "vss"
            rect = row.rail.shape.rect
            rect.x0, rect.y0, rect.x1, rect.y1 = -1000, low, 1000, high
            row.rail.region.CopyFrom(rect)
            row.rail.kind = placed_pb2.Contact.RAIL
            first.pins.add(name="tap.rail").shape.CopyFrom(row.rail.shape)
            first.graph.nodes.append(
                graph_pb2.Node(
                    pin=graph_pb2.Pin(
                        name="r", source="tap.rail", native_area=graph_pb2.Pin.OFF
                    )
                )
            )
            first.graph.nodes.append(
                graph_pb2.Node(
                    boundary=graph_pb2.Boundary(
                        name="e", layer="m1", side=graph_pb2.Boundary.RIGHT
                    )
                )
            )
            first.graph.segments.add(
                name="c",
                layer="m1",
                start="r",
                end="e",
                direction=graph_pb2.Segment.RIGHT,
                continues=True,
            )
            request = messages.request_of_message(first)
            tech = Tech(Pdk(request.rules))
            with self.subTest(high=high):
                if refused is None:
                    checked = proofs.checked(
                        request,
                        request.graph,
                        request.pins,
                        request.objects or {},
                        tech=tech,
                    )
                    widths = {s.name: s.width for s in checked.graph.segments}
                    self.assertEqual(widths["c"], 340)
                    continue
                with self.assertRaises(LayoutError) as caught:
                    proofs.checked(
                        request,
                        request.graph,
                        request.pins,
                        request.objects or {},
                        tech=tech,
                    )
                self.assertEqual(str(caught.exception), refused)


class FramesTest(unittest.TestCase):
    def test_a_first_frame_of_no_row_is_refused_where_the_frames_are_free(self) -> None:
        rows = _rows()
        del rows.least[1:]
        del rows.stated[:]
        rows.rows[0].frame = "right"
        rows.frames[0].rows[:] = ["cc"]
        first = _first()
        first.placed.native_rows.CopyFrom(rows)
        placed = messages.request_of_message(first).placed.native_rows
        assert placed is not None
        self.assertEqual(
            row_places.free_rows(placed, False),
            (["$row.upper", "$row.cc", "$frame.left", "$frame.right"], []),
        )
        with self.assertRaises(LayoutError) as caught:
            row_places.free_rows(placed, True)
        self.assertEqual(
            str(caught.exception),
            "frame left holds no row, where the first frame's bottom row stays where "
            "it stands as the rows are placed again",
        )


if __name__ == "__main__":
    unittest.main()
