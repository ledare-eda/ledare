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
request's, or whose decision gives an offset of a row or a frame that they
don't hold (what the lowering reads as it is, which the records could hold
otherwise, requests_test takes and draws), each the first that it meets,
and takes what the lowering reads no more of, each edit message_edits.py's;
and the way out refuses a word that its enum doesn't hold. requests_test
sends the decisions that its solves return, each field filled between them,
and their drawing requests through the messages too. The blocks' first
requests were framework_tests/lowering_messages_test.py's while layouts of
Python's lowered, until the last picture's port (proposals/stick_blocks.md,
step 7)."""

from __future__ import annotations

import dataclasses
import os
import re
import subprocess
import sys
import unittest
from collections.abc import Callable
from pathlib import Path
from typing import Any, cast
from unittest import mock

from google.protobuf import text_format

from ledare.layout import cell_pb2
from ledare.layout.routing import lowered
from ledare.layout.routing.lowering import (
    lowering_pb2,
    message_edits,
    messages,
)
from ledare.layout.routing.lowering.request import Circuit, Drawing, Request
from ledare.layout.routing.lowering.results import (
    Candidates,
    Clusters,
    CutChoice,
    DecidedLevels,
    Discovery,
    Found,
    Work,
)
from ledare.layout.routing.orders import SpatialOrder
from ledare.layout.routing.pictures import fixture_goldens

TEXTPROTO = Path(__file__).parent / "testdata" / "drawing.txtpb"


class _Stop(Exception):
    """Stops a drawing where it would lower (`_first`)."""


def _first(drawn: Callable[[], object]) -> Request:
    """The first request of the lowering that ``drawn`` asks, stopped
    there, before any solve."""
    found: list[Request] = []

    def first(request: Request, run: Any = None) -> Any:
        found.append(request)
        raise _Stop

    with mock.patch.object(lowered, "first", first):
        try:
            drawn()
        except _Stop:
            pass
    (request,) = found
    return request


# The written drawing request with its pair of the arrays' rule twice,
# decoded in a process of its own: the repr of the pair's vias' set, which
# str's hashes order, and the refusal.
_SEEDED = """
import sys
from google.protobuf import text_format
from ledare.layout.routing.lowering import lowering_pb2, messages
with open(sys.argv[1]) as f:
    message = text_format.Parse(f.read(), lowering_pb2.Drawing())
pairs = message.decision.clusters.pairs
pairs.add().CopyFrom(pairs[0])
print(repr(frozenset(pairs[0].vias)))
try:
    messages.drawing_of_message(message)
except ValueError as error:
    print(error)
"""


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
        assert found[0].candidates is not None
        # Its pair ruled out, pa left of pc, by its rows: pc.x - pa.x >= 20
        # steps, and pa.x - pc.x >= -12, which add up to 0 >= 8 steps.
        (ruled,) = found[0].candidates.ruled_out
        self.assertEqual(ruled.items, ("pa", "pc"))
        (relation,) = ruled.relations
        self.assertEqual(
            relation.order,
            SpatialOrder("left_to_right", ("pa", "pc"), own=True),
        )
        self.assertEqual(
            [(r.terms, r.lower, r.reason) for r in relation.conflict.rows],
            [
                ((("pc.x", 1), ("pa.x", -1)), 20, "pa left of pc"),
                ((("pa.x", 1), ("pc.x", -1)), -12, "pa at most 60 nm left of pc"),
            ],
        )
        self.assertEqual(relation.conflict.excess, 8)
        self.assertEqual(found[1].candidates, Candidates())
        self.assertEqual(found[2], Found(pass_="draw"))
        # The work as written, each pass by its pass, its units in all the
        # message's 2.875; and outside the decision's equality, as a
        # lowering with its choices stated spends otherwise and decides the
        # same.
        self.assertEqual(
            [(p.pass_, p.units) for p in decision.work.passes],
            [("single_cut", 0.75), ("decide", 2.125)],
        )
        self.assertEqual(decision.work.units, 2.875)
        self.assertEqual(decision, dataclasses.replace(decision, work=Work()))
        # The decide pass's levels as written, each its own value, and
        # within the decision's equality.
        self.assertEqual(decision.levels, DecidedLevels(12345, -678))
        self.assertNotEqual(
            decision, dataclasses.replace(decision, levels=DecidedLevels())
        )
        # Its point as written, each coordinate by its variable's name, in
        # its order, and within the decision's equality.
        self.assertEqual(
            list(decision.point.items()),
            [("$top", 2600), ("u.x", -150), ("u.y", 1800)],
        )
        self.assertNotEqual(decision, dataclasses.replace(decision, point={}))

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
            passes=(
                Found(clusters=Clusters(), pass_="single_cut"),
                Found(candidates=Candidates(), pass_="decide"),
                Found(pass_="draw"),
            )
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

    def test_the_way_back_refuses_what_the_records_cant_hold(self) -> None:
        for edit, refused in message_edits.refused("drawing.first", "drawing.decision"):
            with self.subTest(refused=refused):
                message = _written()
                edit(message)
                with self.assertRaisesRegex(ValueError, re.escape(refused)):
                    messages.drawing_of_message(message)

    def test_a_decisions_offsets_go_both_ways_by_name(self) -> None:
        # The written drawing with its rows in a frame, f, and the
        # decision's offset of f across, -4000 nm, below 0, beside the
        # row's, 1520 nm (message_edits.py's edit): each decoded by its
        # name, with its sign, and encoded back to the same message.
        message = _written()
        edit = dict(message_edits.taken())["a frame's offset, the rows standing in it"]
        edit(message)
        decision = messages.drawing_of_message(message).decision
        self.assertEqual(dict(decision.row_offsets), {"upper": 1520})
        self.assertEqual(dict(decision.frame_offsets), {"f": -4000})
        self.assertEqual(messages.message_of(decision), message.decision)

    def test_the_way_back_takes_what_the_lowering_reads_no_more_of(self) -> None:
        for name, edit in message_edits.taken():
            with self.subTest(name):
                message = _written()
                edit(message)
                messages.drawing_of_message(message)

    def test_a_pair_that_comes_twice_is_named_alike_under_any_hash_seed(
        self,
    ) -> None:
        # The written request with its pair of the arrays' rule twice,
        # decoded in processes of their own under two seeds of str's
        # hashes that order the pair's vias' set apart.
        def decoded(seed: str) -> list[str]:
            return subprocess.run(
                [sys.executable, "-c", _SEEDED, str(TEXTPROTO)],
                env=dict(
                    os.environ,
                    PYTHONPATH=os.pathsep.join(sys.path),
                    PYTHONHASHSEED=seed,
                ),
                check=True,
                capture_output=True,
                text=True,
            ).stdout.splitlines()

        (order, refused), (other, again) = decoded("0"), decoded("2")
        self.assertNotEqual(order, other)
        self.assertEqual(
            refused,
            "drawing.decision.clusters.pairs: ('via1', ['u', 'v']) comes twice",
        )
        self.assertEqual(again, refused)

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
