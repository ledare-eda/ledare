"""Tests the lowering's requests and its decision as messages
(lowering.proto, messages.py) both ways: the hand-written drawing request of
testdata/drawing.txtpb, its first request and its decision with every field
of each message set, goes to its drawing and back to the same message and
bytes; every picture fixture's first request on both PDKs, as its lowering
asks it, goes to its message and back to an equal request, and back to the
same message, each shape's source with it; None and empty are told apart;
the way back refuses, naming the field, a message left unset that a record
requires, an enum UNSPECIFIED or unknown, a key or a member that comes
twice, a rectangle unset or empty and a shape's source unknown, and after
the field that holds it what the statements', the graph's and the rows' own
conversions refuse, and what the lowering would read wrongly or fail on: a
chosen option out of its choice's every way or left out, a choice with none,
a choice without options or cuts or with options of other cuts, a layer of
the arrays' rule without its gaps, native rows whose names or gaps' lists
don't hold together, and a drawing request's rows that aren't its first
request's (what the lowering reads as it is, which the records could hold
otherwise, requests_test takes and draws); and the way out refuses a word
that its enum doesn't hold. requests_test sends the decisions that its solves return, each field
filled between them, and their drawing requests through the messages too.
The blocks' first requests are
ic/framework_tests/lowering_messages_test.py's."""

from __future__ import annotations

import dataclasses
import re
import unittest
from collections.abc import Callable
from pathlib import Path
from typing import Any, cast
from unittest import mock

from google.protobuf import text_format

from ic.ledare.layout import cell_pb2
from ic.ledare.layout.routing.lowering import lowering_pb2, messages, passes
from ic.ledare.layout.routing.lowering.request import Circuit, Drawing, Request
from ic.ledare.layout.routing.lowering.results import (
    Clusters,
    CutChoice,
    Discovery,
    Found,
)
from ic.ledare.layout.routing.pictures import fixture_goldens

TEXTPROTO = Path(__file__).parent / "testdata" / "drawing.txtpb"


class _Stop(Exception):
    """Stops a drawing where it would lower (`_first`)."""


def _first(drawn: Callable[[], object]) -> Request:
    """The first request of the lowering that ``drawn`` asks, stopped
    there, before any solve."""
    found: list[Request] = []

    def first(request: Request) -> Any:
        found.append(request)
        raise _Stop

    with mock.patch.object(passes, "first", first):
        try:
            drawn()
        except _Stop:
            pass
    (request,) = found
    return request


def _written() -> lowering_pb2.Drawing:
    return text_format.Parse(TEXTPROTO.read_text(), lowering_pb2.Drawing())


class MessagesTest(unittest.TestCase):
    def assert_request_both_ways(self, request: Request) -> None:
        """``request`` goes to its message and back to an equal request,
        and back to the same message, which holds each shape's source."""
        message = messages.message_of(request)
        back = messages.request_of_message(message)
        self.assertEqual(back, request)
        self.assertEqual(messages.message_of(back), message)

    def assert_drawing_both_ways(self, drawing: Drawing) -> None:
        message = messages.message_of(drawing)
        back = messages.drawing_of_message(message)
        self.assertEqual(back, drawing)
        self.assertEqual(messages.message_of(back), message)

    def test_the_textproto_goes_both_ways(self) -> None:
        message = _written()
        drawing = messages.drawing_of_message(message)
        again = messages.message_of(drawing)
        self.assertEqual(again, message)
        self.assertEqual(
            again.SerializeToString(deterministic=True),
            message.SerializeToString(deterministic=True),
        )
        first, decision = drawing.first, drawing.decision
        self.assertEqual(
            [s.source for s in first.placed.shapes[:2]],
            [cell_pb2.Shape.GENERATED, cell_pb2.Shape.BLOCK],
        )
        self.assertEqual(list(first.placed.pin_positions), ["b", "a"])
        self.assertEqual(first.completion, "reversed")
        self.assertEqual(decision.choices[0].options[1], (("via1", None),))
        self.assertEqual(
            (decision.choices[1].axis, decision.choices[1].line), (None, "y")
        )
        self.assertEqual(decision.choices[1].left_out, frozenset({"x", None}))
        found = decision.discovery.passes
        self.assertIsNone(found[0].clusters)
        self.assertIsNotNone(found[0].candidates)
        self.assertEqual(found[1].candidates, ((), ()))
        self.assertEqual(found[2], Found())

    def test_every_picture_fixtures_first_request_goes_both_ways(self) -> None:
        # Each fixture's first request as its lowering asks it, on both
        # PDKs, expanded and stopped where it would lower.
        requests = 0
        rows = objects = False
        for family in fixture_goldens.FAMILIES:
            for fixture in fixture_goldens.fixtures(family):
                for pdk in fixture_goldens.PDKS:
                    request = _first(lambda f=fixture, p=pdk: f.drawn(p))
                    with self.subTest(fixture=fixture.name, pdk=pdk):
                        self.assert_request_both_ways(request)
                    rows |= request.placed.native_rows is not None
                    objects |= bool(request.objects)
                    requests += 1
        self.assertGreater(requests, 0)
        self.assertTrue(rows)
        self.assertTrue(objects)

    def test_none_and_empty_are_told_apart(self) -> None:
        drawing = messages.drawing_of_message(_written())
        first = drawing.first
        for i, request in enumerate(
            (
                dataclasses.replace(first, objects=None),
                dataclasses.replace(first, objects={}),
                dataclasses.replace(
                    first,
                    placed=dataclasses.replace(
                        first.placed, extent=None, native_rows=None
                    ),
                ),
            )
        ):
            with self.subTest(request=i):
                self.assert_request_both_ways(request)
        self.assertNotEqual(
            messages.message_of(dataclasses.replace(first, objects=None)),
            messages.message_of(dataclasses.replace(first, objects={})),
        )
        found = Discovery(
            passes=(Found(clusters=Clusters()), Found(candidates=((), ())), Found())
        )
        decided = dataclasses.replace(drawing.decision, discovery=found)
        self.assert_drawing_both_ways(
            dataclasses.replace(drawing, decision=decided, extent=None)
        )
        passed = messages.message_of(decided).discovery.passes
        self.assertEqual(
            [(p.HasField("clusters"), p.HasField("candidates")) for p in passed],
            [(True, False), (False, True), (False, False)],
        )

    @staticmethod
    def what_the_lowering_would_misread(
        first: str, decision: str
    ) -> list[tuple[Callable[[lowering_pb2.Drawing], object], str]]:
        """Edits of the written drawing request that its records could
        hold but that the lowering would read wrongly or fail on, each with
        its refusal: indexes out of range, lists that must hold one or
        more, names that name nothing, and lists of another length than
        what they list."""
        placed = f"{first}.placed.native_rows"
        rect = cell_pb2.Rect(x0=0, y0=0, x1=10, y1=10)
        return [
            (
                lambda m: setattr(m.decision.chosen[0], "option", -1),
                f"{decision}.chosen: 'v''s option -1, where its every way has 3",
            ),
            (
                lambda m: setattr(m.decision.chosen[0], "option", 3),
                f"{decision}.chosen: 'v''s option 3, where its every way has 3",
            ),
            (
                lambda m: setattr(m.decision.chosen[0], "option", 1),
                f"{decision}.chosen: 'v''s option 1, y, a way that its options "
                "leave out",
            ),
            (
                lambda m: m.decision.chosen.__delitem__(1),
                f"{decision}.chosen: none for choice 'u'",
            ),
            (
                lambda m: m.decision.choices.add().CopyFrom(m.decision.choices[0]),
                f"{decision}.choices[2].name: 'v' comes twice",
            ),
            (
                lambda m: m.decision.choices[0].ClearField("options"),
                f"{decision}.choices[0].options: none, where a choice has one",
            ),
            (
                lambda m: m.decision.choices[0].options[0].ClearField("ways"),
                f"{decision}.choices[0].options[0].ways: none",
            ),
            (
                lambda m: setattr(
                    m.decision.choices[0].options[1].ways[0], "cut", "v2"
                ),
                f"{decision}.choices[0].options[1]: its cuts ['v2'], where the "
                "first option's are ['via1']",
            ),
            (
                lambda m: setattr(m.decision.clusters.pairs[0], "layer", "via3"),
                f"{decision}.clusters.pairs[0].layer: 'via3', of which gaps holds none",
            ),
            (
                lambda m: setattr(m.decision.clusters.before[0], "layer", "via2"),
                f"{decision}.clusters.before[0].layer: 'via2'",
            ),
            (
                lambda m: m.decision.discovery.passes[1].clusters.pairs.add(
                    layer="via1", vias=["u", "v"]
                ),
                f"{decision}.discovery.passes[1].clusters.pairs[0].layer: 'via1'",
            ),
            (
                lambda m: m.first.placed.ClearField("native_rows"),
                f"{placed}: unset, where a drawing request's first request places",
            ),
            (
                lambda m: setattr(m.native_rows.rows[0], "name", "lower"),
                "drawing.native_rows.rows: ['lower'], where the first request's "
                "are ['upper'], in their order",
            ),
            (
                lambda m: m.native_rows.owners.add(shape=3, row="upper"),
                "drawing.native_rows: owners: shape 3 of 0 shapes is none of them",
            ),
            (
                lambda m: m.first.placed.native_rows.shapes.add(
                    layer="m1", rect=rect, source=99
                ),
                f"{placed}: shapes[0].source: unknown value 99",
            ),
            (
                lambda m: (
                    m.first.placed.native_rows.frames.add(
                        name="f", rows=["upper"], envelope=rect, extent=rect
                    ),
                    setattr(m.first.placed.native_rows.rows[0], "frame", "left"),
                ),
                f"{placed}.rows[0].frame: 'left' names no frame",
            ),
            (
                lambda m: (
                    m.first.placed.native_rows.frames.add(
                        name="f", rows=["upper"], envelope=rect, extent=rect
                    ),
                    setattr(m.first.placed.native_rows.rows[0], "frame", "f"),
                    m.first.placed.native_rows.align.rows.rows.append("gone"),
                ),
                f"{placed}.align.rows[0]: 'gone' names no row",
            ),
            (
                lambda m: m.first.placed.native_rows.anchors.add(name="pa", row="no"),
                f"{placed}.anchors[0].row: 'no' names no row",
            ),
            (
                lambda m: m.first.placed.native_rows.reaches.add(
                    lower="upper", upper="gone", most=1
                ),
                f"{placed}.reaches[0]: 'gone' names no row",
            ),
            (
                lambda m: m.first.placed.native_rows.least.append(100),
                f"{placed}.least: holds 1, where the rows have 0 gaps",
            ),
            (
                lambda m: (
                    m.first.placed.native_rows.frames.add(
                        name="f", rows=["upper"], envelope=rect, extent=rect
                    ),
                    setattr(m.first.placed.native_rows.rows[0], "frame", "f"),
                    m.first.placed.native_rows.frame_gaps.add(nm=0),
                ),
                f"{placed}.frame_gaps: holds 1, where the rows have 0 gaps",
            ),
        ]

    def test_the_way_back_refuses_what_the_records_cant_hold(self) -> None:
        def edited(
            edit: Callable[[lowering_pb2.Drawing], object],
        ) -> lowering_pb2.Drawing:
            message = _written()
            edit(message)
            return message

        first = "drawing.first"
        decision = "drawing.decision"
        for edit, refused in (
            (lambda m: m.ClearField("decision"), "drawing.decision: unset"),
            (lambda m: m.ClearField("native_rows"), "drawing.native_rows: unset"),
            (lambda m: m.first.ClearField("graph"), f"{first}.graph: unset"),
            (lambda m: m.first.ClearField("rules"), f"{first}.rules: unset"),
            (
                lambda m: m.first.circuit.ClearField("module"),
                f"{first}.circuit.module: unset",
            ),
            (
                lambda m: m.decision.ClearField("clusters"),
                f"{decision}.clusters: unset",
            ),
            (
                lambda m: m.decision.crossings[0].ClearField("band"),
                f"{decision}.crossings[0].band: unset",
            ),
            (
                lambda m: setattr(m.first, "completion", 0),
                f"{first}.completion: unspecified",
            ),
            (
                lambda m: setattr(m.first, "completion", 7),
                f"{first}.completion: unknown value 7",
            ),
            (
                lambda m: setattr(m.first.circuit.edges[0], "edge", 0),
                f"{first}.circuit.edges[0].edge: unspecified",
            ),
            (
                lambda m: m.first.placed.abutting.__setitem__(1, 9),
                f"{first}.placed.abutting[1]: unknown value 9",
            ),
            (
                lambda m: setattr(m.decision.choices[0].options[0].ways[0], "way", 0),
                f"{decision}.choices[0].options[0].ways[0].way: unspecified",
            ),
            (
                lambda m: m.decision.choices[1].left_out.append(5),
                f"{decision}.choices[1].left_out[2]: unknown value 5",
            ),
            (
                lambda m: setattr(m.decision.orders[0], "direction", 0),
                f"{decision}.orders[0].direction: unspecified",
            ),
            (
                lambda m: m.first.pins.add().CopyFrom(m.first.pins[0]),
                f"{first}.pins: 'pa' comes twice",
            ),
            (
                lambda m: m.first.circuit.edges.add(port="a", edge=1),
                f"{first}.circuit.edges: 'a' comes twice",
            ),
            (
                lambda m: m.first.objects.objects.add().CopyFrom(
                    m.first.objects.objects[0]
                ),
                f"{first}.objects: 'row.upper' comes twice",
            ),
            (
                lambda m: m.decision.offsets.add(variable="$row.upper"),
                f"{decision}.offsets: '$row.upper' comes twice",
            ),
            (
                lambda m: m.decision.clusters.before.add().CopyFrom(
                    m.decision.clusters.before[0]
                ),
                f"{decision}.clusters.before: ('v', 'via1') comes twice",
            ),
            (
                lambda m: m.decision.stated.append("v"),
                f"{decision}.stated: 'v' comes twice",
            ),
            (
                lambda m: m.first.placed.abutting.append(1),
                f"{first}.placed.abutting: 'top' comes twice",
            ),
            (
                lambda m: setattr(m.first.placed.extent, "x1", -700),
                f"{first}.placed.extent: empty rectangle",
            ),
            (
                lambda m: setattr(m.extent, "y1", 1450),
                "drawing.extent: empty rectangle",
            ),
            (
                lambda m: m.first.placed.shapes[0].ClearField("rect"),
                f"{first}.placed.shapes[0].rect: unset",
            ),
            (
                lambda m: setattr(m.first.placed.shapes[0], "source", 9),
                f"{first}.placed.shapes[0].source: unknown value 9",
            ),
            (
                lambda m: m.first.pins[0].ClearField("shape"),
                f"{first}.pins[0].shape: unset",
            ),
            (
                lambda m: m.first.objects.objects[0].ClearField("rect"),
                f"{first}.objects.objects[0].rect: unset",
            ),
            (
                lambda m: m.first.stated[0].Clear(),
                f"{first}.stated[0]: statement: its kind is unset",
            ),
            (
                lambda m: setattr(m.first.graph.orders[0], "direction", 0),
                f"{first}.graph: graph.orders[0].direction: unspecified",
            ),
            (
                lambda m: m.first.placed.native_rows.align.SetInParent(),
                f"{first}.placed.native_rows: align is set, but is neither",
            ),
            *self.what_the_lowering_would_misread(first, decision),
        ):
            with self.subTest(refused=refused):
                with self.assertRaisesRegex(ValueError, re.escape(refused)):
                    messages.drawing_of_message(edited(edit))

    def test_a_word_that_its_enum_doesnt_hold_is_refused_on_the_way_out(
        self,
    ) -> None:
        drawing = messages.drawing_of_message(_written())
        first = drawing.first
        choice = CutChoice("v", (("v", frozenset({"via1"})),), ((("via1", "z"),),))
        for value, refused in (
            (dataclasses.replace(first, completion=cast(Any, "random")), "'random'"),
            (
                dataclasses.replace(
                    first,
                    circuit=Circuit(
                        first.circuit.name,
                        first.circuit.module,
                        {"a": cast(Any, "middle")},
                    ),
                ),
                "port 'a''s edge 'middle'",
            ),
            (
                dataclasses.replace(drawing.decision, choices=(choice,)),
                "choice 'v''s way 'z'",
            ),
        ):
            with self.subTest(refused=refused):
                with self.assertRaisesRegex(ValueError, re.escape(refused)):
                    messages.message_of(value)


if __name__ == "__main__":
    unittest.main()
