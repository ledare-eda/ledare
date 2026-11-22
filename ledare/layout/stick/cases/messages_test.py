"""What every case on Stick hands the lowering goes to its message and back
(fixture_goldens.py's families, on each case's PDKs), as the leg "on every
fixture" of five tests held the pictures' fixtures (stick_blocks.md, 7f):
each case's graph as the drawing step lowers it (routing/graph_messages.py),
its rows as the placement gives them to the lowering and as the lowering's
caller reads them (rows_messages.py), its first request as its lowering
asks it and the statements that it holds (lowering/messages.py,
statements_messages.py), each stopped where it would solve; and what the
requests of a few cases drew (`Drawn`).

Usage: messages_test.py --diagram=<rlocation> ... --descriptors=<rlocation>
    --stick-declarations=<rlocation> --stick-expand=<rlocation>
    --stick-check=<rlocation> --pdk-descriptors=<rlocation>
"""

from __future__ import annotations

import sys
import unittest
from dataclasses import dataclass
from typing import Any
from unittest import mock

from ledare.layout import statements_messages
from ledare.layout.layout import NativeRows
from ledare.layout.routing import graph_messages, lowered
from ledare.layout.routing.graph import Graph
from ledare.layout.routing.lowered import apply_lowering, objects_of, rows_of
from ledare.layout.routing.lowering import messages, rows_messages
from ledare.layout.routing.lowering.request import Request
from ledare.layout.routing.lowering.results import Drawn
from ledare.layout.rows import placed_pb2
from ledare.layout.stick.cases import fixture_goldens
from ledare.layout.stick.cases.case_drawing import case, drawn, prepared
from tools.python import sharded_unittest

# A few cases whose drawings, every request's, go both ways: two of the
# widths', whose wires and pads are of many widths, the landings' track,
# and the frames' top, three frames side by side.
_DRAWN = (
    ("widths", "stacked_pads"),
    ("widths", "square"),
    ("landings", "track"),
    ("frames", "top gaps=auto"),
)


class _Stop(Exception):
    """Stops a lowering where it would solve (`_asked`)."""


@dataclass(frozen=True)
class Asked:
    """What a case hands the lowering: the graph, the rows as placed, and
    the first request, built and not solved."""

    graph: Graph
    native: NativeRows
    request: Request


def _asked(family: str, name: str, pdk: str) -> Asked:
    """The case ``name`` of ``family`` on ``pdk`` as the drawing step
    lowers it, stopped at its first request (`lowered.first`)."""
    layout, native, graph = prepared(family, name, pdk)
    found: list[Request] = []

    def first(request: Request, run: Any = None) -> Any:
        found.append(request)
        raise _Stop

    with mock.patch.object(lowered, "first", first):
        try:
            apply_lowering(layout, graph, native.pins, objects_of(native))
        except _Stop:
            pass
    (request,) = found
    return Asked(graph, native, request)


def _drawings(family: str, name: str, pdk: str) -> list[Drawn]:
    """What each request of the case's lowering drew, as the caller's side
    reads it from the program (`lowered.first`, `lowered.drawing`)."""
    found: list[Drawn] = []
    first, drawing = lowered.first, lowered.drawing

    def firsts(*args: Any, **kwargs: Any) -> Any:
        result = first(*args, **kwargs)
        if isinstance(result, Drawn):
            found.append(result)
        return result

    def drawings(*args: Any, **kwargs: Any) -> Any:
        result = drawing(*args, **kwargs)
        found.append(result)
        return result

    with (
        mock.patch.object(lowered, "first", firsts),
        mock.patch.object(lowered, "drawing", drawings),
    ):
        drawn(family, name, pdk)
    return found


class MessagesTest(unittest.TestCase):
    """A family's cases, each lowered and stopped where it would solve."""

    family: str
    asked: dict[tuple[str, str], Asked]

    @classmethod
    def setUpClass(cls) -> None:
        cls.asked = {
            (f.name, pdk): _asked(cls.family, f.name, pdk)
            for f in fixture_goldens.fixtures(cls.family)
            for pdk in f.pdks
        }

    def test_every_cases_graph_goes_both_ways(self) -> None:
        # Each case's graph as the drawing step hands it to the lowering
        # goes to its message and back to an equal graph, its labels too,
        # which no equality reads, and back to the same message.
        self.assertTrue(self.asked)
        for (name, pdk), asked in self.asked.items():
            with self.subTest(case=name, pdk=pdk):
                message = graph_messages.message_of(asked.graph)
                back = graph_messages.graph_of_message(message)
                self.assertEqual(back, asked.graph)
                self.assertEqual(repr(back), repr(asked.graph))
                self.assertEqual(graph_messages.message_of(back), message)

    def test_every_cases_rows(self) -> None:
        # The rows that the placement gives the lowering (its result's
        # `ledare.rows.Rows`) are the lowering's rows of its placement as
        # the caller reads them (`lowered.rows_of`), and come back from
        # their message as they were, every mapping in its order.
        for (name, pdk), asked in self.asked.items():
            with self.subTest(case=name, pdk=pdk):
                rows = rows_of(asked.native)
                assert asked.native.placed is not None
                message = rows_messages.message_of(rows)
                self.assertEqual(
                    asked.native.placed.rows.SerializeToString(),
                    message.SerializeToString(),
                )
                back = rows_messages.rows_of_message(
                    placed_pb2.Rows.FromString(message.SerializeToString())
                )
                self.assertEqual(back, rows)
                for field in ("pins", "objects", "anchors", "owners", "edges"):
                    ours, theirs = getattr(back, field), getattr(rows, field)
                    self.assertEqual(list(ours.items()), list(theirs.items()), field)

    def test_every_cases_first_request_goes_both_ways(self) -> None:
        # Each case's first request as its lowering asks it goes to its
        # message and back to an equal request, and back to the same
        # message, which holds each shape's source; some of them hold rows
        # and objects.
        rows = objects = False
        for (name, pdk), asked in self.asked.items():
            with self.subTest(case=name, pdk=pdk):
                message = messages.message_of(asked.request)
                back = messages.request_of_message(message)
                self.assertEqual(back, asked.request)
                self.assertEqual(messages.message_of(back), message)
            rows |= asked.request.placed.native_rows is not None
            objects |= bool(asked.request.objects)
        self.assertTrue(rows)
        self.assertTrue(objects)

    def test_every_cases_statements_go_both_ways(self) -> None:
        # Each case's statements as its lowering's request holds them go to
        # their messages and back to equal statements of their classes.
        for (name, pdk), asked in self.asked.items():
            for statement in asked.request.stated:
                with self.subTest(case=name, pdk=pdk, statement=str(statement)):
                    message = statements_messages.message_of(statement)
                    back = statements_messages.statement_of_message(message)
                    self.assertEqual(back, statement)
                    self.assertIs(type(back), type(statement))
                    self.assertEqual(statements_messages.message_of(back), message)


class DrawnTest(unittest.TestCase):
    def test_a_few_cases_drawings_go_both_ways(self) -> None:
        # What each request of each case's lowering drew goes to its
        # message and back to an equal record, and back to the same
        # message.
        count = 0
        for family, name in _DRAWN:
            for pdk in case(family, name).pdks:
                for i, d in enumerate(_drawings(family, name, pdk)):
                    with self.subTest(case=name, pdk=pdk, drawn=i):
                        message = messages.message_of(d)
                        again = messages.drawn_of_message(message)
                        self.assertEqual(again, d)
                        self.assertEqual(messages.message_of(again), message)
                    count += 1
        self.assertGreater(count, 0)


for _family in fixture_goldens.FAMILIES:
    _name = "Messages_" + _family
    globals()[_name] = type(_name, (MessagesTest,), {"family": _family})
del MessagesTest

if __name__ == "__main__":
    rest = fixture_goldens.configured(sys.argv[1:])
    sharded_unittest.main(argv=[sys.argv[0], *rest])
