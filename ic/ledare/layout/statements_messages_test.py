"""Tests the layout's statements as messages (statements.proto,
statements_messages.py) both ways: a statement of every kind, each field set
and left at its default, goes to its message and back to an equal statement
and back to the same message; so does each relaxation of some nets on some
layers, its message holding them; so does a hand-written textproto of every
kind; so do the statements of every picture fixture on both PDKs, as their
lowering's request holds them; and the way back refuses an unset kind, an
enum UNSPECIFIED or unknown, naming the field, and a statement that
`Layout.state` refuses, in its words. The blocks' statements are
ic/framework_tests/statements_messages_test.py's."""

from __future__ import annotations

import re
import unittest
from collections.abc import Callable
from pathlib import Path
from typing import Any, cast
from unittest import mock

from google.protobuf import text_format

from ic.ledare.layout import statements_messages, statements_pb2
from ic.ledare.layout.routing.lowering import passes
from ic.ledare.layout.routing.pictures import fixture_goldens
from ic.ledare.layout.statements import (
    Alike,
    AllowUnrelatedConductors,
    Cleared,
    CutChoices,
    LeastEnclosures,
    LeastEndCaps,
    LeastSpaces,
    LeastWidths,
    NoEndPads,
    NoMatchedEnclosures,
    NoNotchFill,
    Ordered,
    SameMetal,
    Shielded,
    SingleCuts,
    Spaced,
    Stated,
    TwoCuts,
    Widened,
)

TEXTPROTO = Path(__file__).parent / "testdata" / "statements.txtpb"

# A statement of every kind, each field set and left at its default
# somewhere, as testdata/statements.txtpb holds them, in its order.
EVERY_KIND: tuple[Stated, ...] = (
    Shielded("clk", "vss"),
    Cleared(("pair", "load")),
    Alike(
        (("a", "b"), ("c", "d")),
        "the picture's declarations keep the gaps each other's images",
    ),
    Spaced(("clk",), ("outn", "outp"), 2),
    Widened(("vdd",), 600),
    Widened(("vss", "vdd"), 800, ("m2", "m3")),
    SameMetal(("M1", "M2"), "none"),
    SameMetal(("M3", "M4"), "equal"),
    SingleCuts(("vdd",), "the landing's pad stands too near"),
    SingleCuts(("x",), "a named via", ("via.E.sink1+3",)),
    LeastWidths(("clk",), ("m2",), "measured load"),
    NoEndPads(("clk",), ("m2",), "measured load"),
    NoNotchFill((), (), "the whole cell"),
    LeastEndCaps(("clk",), (), "every layer"),
    LeastEnclosures((), ("m1",), "every net"),
    LeastSpaces(("x",), ("poly", "diff"), "the rows"),
    NoMatchedEnclosures((), "every matched device"),
    NoMatchedEnclosures(("M1", "M2"), "the pair"),
    AllowUnrelatedConductors(("M1", "M2"), "the bus"),
    Ordered("w", "v", "below", ("m2",)),
    Ordered("a", "b", "left of"),
    Ordered("a", "b", "right of"),
    Ordered("a", "b", "above"),
    TwoCuts(("v", "u"), "x"),
    TwoCuts(("w",), "y"),
    CutChoices("auto"),
    CutChoices("heuristic"),
)


class _Stop(Exception):
    """Stops a drawing where it would lower (`_stated`)."""


def _stated(drawn: Callable[[], object]) -> tuple[Stated, ...]:
    """The statements of the first lowering that ``drawn`` asks, as its
    request holds them, stopped there, before any solve."""
    found: list[tuple[Stated, ...]] = []

    def first(request: Any) -> Any:
        found.append(request.stated)
        raise _Stop

    with mock.patch.object(passes, "first", first):
        try:
            drawn()
        except _Stop:
            pass
    (stated,) = found
    return stated


class StatementsMessagesTest(unittest.TestCase):
    def assert_both_ways(self, statement: Stated) -> None:
        """``statement`` goes to its message and back to an equal statement
        of its class, and back to the same message."""
        message = statements_messages.message_of(statement)
        back = statements_messages.statement_of_message(message)
        self.assertEqual(back, statement)
        self.assertIs(type(back), type(statement))
        self.assertEqual(statements_messages.message_of(back), message)

    def test_a_statement_of_every_kind_goes_both_ways(self) -> None:
        kinds = {type(s) for s in EVERY_KIND}
        self.assertEqual(len(kinds), 18)
        for statement in EVERY_KIND:
            with self.subTest(statement=statement):
                self.assert_both_ways(statement)

    def test_each_relaxation_is_its_own_field(self) -> None:
        # The six relaxations share cell.proto's RelaxationStatement, told
        # apart by their field of the oneof.
        fields = {
            statements_messages.message_of(kind((), ("m1",), "w")).WhichOneof("kind")
            for kind in (
                LeastWidths,
                NoEndPads,
                NoNotchFill,
                LeastEndCaps,
                LeastEnclosures,
                LeastSpaces,
            )
        }
        self.assertEqual(len(fields), 6)

    def test_each_relaxation_keeps_its_nets_and_layers(self) -> None:
        # Each relaxation of some nets on some layers comes back of them, and
        # its message holds them in their order: none comes back of the whole
        # cell, of every net or of every layer.
        for kind in (
            LeastWidths,
            NoEndPads,
            NoNotchFill,
            LeastEndCaps,
            LeastEnclosures,
            LeastSpaces,
        ):
            statement = kind(("clk", "outp"), ("m2", "m1"), "measured load")
            with self.subTest(kind=kind.__name__):
                self.assert_both_ways(statement)
                message = statements_messages.message_of(statement)
                kind_field = message.WhichOneof("kind")
                assert kind_field is not None
                relaxed = getattr(message, kind_field)
                self.assertEqual(tuple(relaxed.nets), ("clk", "outp"))
                self.assertEqual(tuple(relaxed.layers), ("m2", "m1"))

    def test_the_textproto_goes_both_ways(self) -> None:
        message = text_format.Parse(TEXTPROTO.read_text(), statements_pb2.Statements())
        stated = tuple(
            statements_messages.statement_of_message(m) for m in message.statements
        )
        self.assertEqual(stated, EVERY_KIND)
        again = statements_pb2.Statements(
            statements=[statements_messages.message_of(s) for s in stated]
        )
        self.assertEqual(again, message)
        self.assertEqual(
            again.SerializeToString(deterministic=True),
            message.SerializeToString(deterministic=True),
        )

    def test_the_way_back_refuses_what_a_statement_cant_hold(self) -> None:
        def edited(
            statement: Stated, edit: Callable[[statements_pb2.Statement], object]
        ) -> statements_pb2.Statement:
            message = statements_messages.message_of(statement)
            edit(message)
            return message

        for message, refused in (
            (statements_pb2.Statement(), "statement: its kind is unset"),
            (
                edited(
                    SameMetal(("M1", "M2"), "none"),
                    lambda m: setattr(m.same_metal, "coverage", 0),
                ),
                "statement.same_metal.coverage: unspecified",
            ),
            (
                edited(
                    Ordered("a", "b", "below"),
                    lambda m: setattr(m.ordered, "relation", 0),
                ),
                "statement.ordered.relation: unspecified",
            ),
            (
                edited(
                    Ordered("a", "b", "below"),
                    lambda m: setattr(m.ordered, "relation", 9),
                ),
                "statement.ordered.relation: unknown value 9",
            ),
            (
                edited(TwoCuts(("v",), "x"), lambda m: setattr(m.two_cuts, "along", 0)),
                "statement.two_cuts.along: unspecified",
            ),
            (
                edited(CutChoices("auto"), lambda m: setattr(m.cut_choices, "mode", 0)),
                "statement.cut_choices.mode: unspecified",
            ),
            (
                edited(
                    SameMetal(("M1", "M2"), "none"),
                    lambda m: setattr(m.same_metal, "coverage", 5),
                ),
                "statement.same_metal.coverage: unknown value 5",
            ),
            (
                edited(TwoCuts(("v",), "x"), lambda m: setattr(m.two_cuts, "along", 3)),
                "statement.two_cuts.along: unknown value 3",
            ),
            (
                edited(CutChoices("auto"), lambda m: setattr(m.cut_choices, "mode", 4)),
                "statement.cut_choices.mode: unknown value 4",
            ),
        ):
            with self.subTest(refused=refused):
                with self.assertRaisesRegex(ValueError, re.escape(refused)):
                    statements_messages.statement_of_message(message)

    def test_the_way_back_refuses_as_layout_state_does(self) -> None:
        # A message that holds a statement that the API refuses is refused
        # in the API's words (`stated_problem`).
        for statement, refused in (
            (Shielded("vss", "vss"), "a net can't shield itself"),
            (Alike((("a", "b"),), "w"), "name two gaps or more"),
            (Alike((("a", "b"), ("c", "d")), " "), "say why"),
            (SingleCuts(("vdd",), ""), "single_cuts"),
            (Spaced(("clk",), ("clk",), 2), "clk is on both sides"),
        ):
            with self.subTest(statement=statement):
                with self.assertRaisesRegex(ValueError, re.escape(refused)):
                    statements_messages.statement_of_message(
                        statements_messages.message_of(statement)
                    )

    def test_a_word_that_its_enum_doesnt_hold_is_refused_on_the_way_out(
        self,
    ) -> None:
        for statement, refused in (
            (SameMetal(("M1",), "some"), "coverage 'some'"),
            (Ordered("a", "b", cast(Any, "beside")), "relation 'beside'"),
            (TwoCuts(("v",), "z"), "along 'z'"),
            (CutChoices("random"), "mode 'random'"),
        ):
            with self.subTest(refused=refused):
                with self.assertRaisesRegex(ValueError, refused):
                    statements_messages.message_of(statement)

    def test_every_picture_fixtures_statements_go_both_ways(self) -> None:
        # Each fixture's statements as its lowering's request holds them, on
        # both PDKs, expanded and stopped where it would lower.
        kinds: set[type] = set()
        for family in fixture_goldens.FAMILIES:
            for fixture in fixture_goldens.fixtures(family):
                for pdk in fixture_goldens.PDKS:
                    stated = _stated(lambda f=fixture, p=pdk: f.drawn(p))
                    for statement in stated:
                        with self.subTest(fixture=fixture.name, pdk=pdk):
                            self.assert_both_ways(statement)
                        kinds.add(type(statement))
        self.assertTrue(kinds)


if __name__ == "__main__":
    unittest.main()
