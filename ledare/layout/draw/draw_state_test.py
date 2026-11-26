"""The statements as the layout's own state holds them (`_core.DrawState`,
the crate `draw_state`), in Rust since proposals/layout_in_rust.md's step 5:
each call's statements stated in the order and the count that layout.py's
list and its `in` kept them, each the object stated, compared by `is`, then
`==`, as `in` compared them; the state's lock let go of whatever Python code
a comparison, a finalizer or a copy runs; and a statement that Rust makes,
of its typed record, equal to the one that it was. The calls are those that
every drawing step of the blocks' 59 layouts and of Ledare's 155 fixtures
made (testdata/harvested.txtpb, which a scratch probe harvested)."""

from __future__ import annotations

import copy
import dataclasses
import gc
import math
import pickle
import threading
import unittest
import weakref
from collections.abc import Callable
from pathlib import Path
from types import MappingProxyType
from typing import Any

from google.protobuf import text_format
from python.runfiles import runfiles

from ledare.circuit import circuit_pb2
from ledare.layout import _core, cell_pb2
from ledare.layout.cell import Cell, NamedCut, Shape
from ledare.layout.draw import harvested_pb2
from ledare.layout.geometry import Rect, Transform
from ledare.layout.layout import _Applying, _Finishing
from ledare.layout.rows import declarations_pb2, placement_pb2
from ledare.layout.rows.native import NativeRows
from ledare.layout.statements import (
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
    Sided,
    SingleCuts,
    Spaced,
    Stated,
    TwoCuts,
    Widened,
)
from ledare.layout.statements_messages import statement_of_message


def _harvested() -> harvested_pb2.Harvested:
    files = runfiles.Create()
    assert files is not None
    path = files.Rlocation("_main/ledare/layout/draw/testdata/harvested.txtpb")
    assert path is not None
    return text_format.Parse(Path(path).read_text(), harvested_pb2.Harvested())


def _given(value: object) -> Any:
    """`value` as a caller may give it, of another type than the field's."""
    return value


def _types(value: object) -> object:
    """The types of `value` and of its items, as `==` tells them apart."""
    if isinstance(value, (tuple, list, set, frozenset)):
        return (type(value), tuple(_types(item) for item in value))
    return type(value)


def _fields(statement: Stated) -> tuple[object, ...]:
    return tuple(
        _types(getattr(statement, f.name)) for f in dataclasses.fields(statement)
    )


# One statement of every kind, as the layouts state them, each tuple a
# tuple.
_EVERY_KIND: list[Any] = [
    Shielded("out", by="vss"),
    Cleared(("a", "b")),
    Alike((("r1", "r2"), ("r3", "r4")), why="matched"),
    Spaced(("a",), ("b",), 2),
    Widened(("a",), 400, ("m1", "m2")),
    SameMetal(("M1", "M2"), "equal"),
    SingleCuts(("a",), "why", ("v1",)),
    SingleCuts(("a",), "why", ()),
    TwoCuts(("v1",), "x"),
    CutChoices("auto"),
    LeastWidths(("a",), ("m1",), "why"),
    NoEndPads(("a",), ("m1",), "why", ("v1",)),
    NoNotchFill(("a",), (), "why"),
    LeastEndCaps(("a",), (), "why"),
    LeastEnclosures((), ("m2",), "why"),
    LeastSpaces(("a", "b"), ("m1",), "why"),
    NoMatchedEnclosures(("M1",), "why"),
    AllowUnrelatedConductors(("X1", "X2"), "why"),
    Ordered("a", "b", "above", ("m2",)),
    Sided("v1", "v2", "left of", "m1", None),
]

# Statements some of whose values are lists or sets, as a caller may give
# them, and which `Layout.state` takes.
_GIVEN_OTHERWISE: list[Any] = [
    Cleared(_given(["a", "b"])),
    Alike(_given([("r1", "r2"), ("r3", "r4")]), why="matched"),
    Spaced(_given(["a"]), ("b",), 2),
    SameMetal(_given(frozenset({"M1", "M2"})), "equal"),
]


class MadeTest(unittest.TestCase):
    """A statement that Rust makes, of its typed record (`DrawState.remade`):
    of its class, each field of the crate's values, a tuple where it holds
    many, and so equal to one stated with tuples, each field of its type."""

    def assert_made(self, statement: Stated) -> None:
        made = _core.DrawState.remade(statement)
        self.assertIs(type(made), type(statement))
        self.assertEqual(made, statement)
        self.assertEqual(_fields(made), _fields(statement))
        self.assertEqual(hash(made), hash(statement))

    def test_each_harvested_statement_is_made_equal(self) -> None:
        count = 0
        kinds = set()
        for drawing in _harvested().drawings:
            for call in drawing.calls:
                for message in call.statements:
                    statement = statement_of_message(message)
                    with self.subTest(drawing=drawing.label, statement=statement):
                        self.assert_made(statement)
                    count += 1
                    kinds.add(type(statement))
        self.assertGreater(count, 0)
        self.assertGreaterEqual(len(kinds), 12)

    def test_every_kind_is_made_equal(self) -> None:
        self.assertEqual(len({type(s) for s in _EVERY_KIND}), 19)
        for statement in _EVERY_KIND:
            with self.subTest(statement=statement):
                self.assert_made(statement)

    def test_a_list_or_a_set_is_made_a_tuple(self) -> None:
        for statement in _GIVEN_OTHERWISE:
            with self.subTest(statement=statement):
                made = _core.DrawState.remade(statement)
                self.assertIs(type(made), type(statement))
                for f in dataclasses.fields(made):
                    value = getattr(made, f.name)
                    given = getattr(statement, f.name)
                    if isinstance(given, (list, set, frozenset)):
                        self.assertIs(type(value), tuple)
                        self.assertEqual(sorted(value), sorted(given))


def _stated_as_python(calls: list[list[Any]]) -> list[Any]:
    """layout.py's list of statements after `calls`: each statement of each
    call appended where none in it is it or equals it."""
    stated: list[Any] = []
    for call in calls:
        for statement in call:
            if statement not in stated:
                stated.append(statement)
    return stated


class Never(tuple):
    """A tuple that equals nothing, itself among them, which `in` finds by
    identity alone."""

    def __eq__(self, other: object) -> bool:
        return False

    def __ne__(self, other: object) -> bool:
        return True

    __hash__ = tuple.__hash__


class OrderTest(unittest.TestCase):
    """The statements of each call stated in their order, each where none
    stated is it or equals it, the statement stated itself read back: as
    layout.py's list and its `in` kept them."""

    def assert_as_python(self, calls: list[list[Any]]) -> None:
        state = _core.DrawState()
        for call in calls:
            state.add(call)
        expected = _stated_as_python(calls)
        found = state.stated()
        self.assertEqual(len(found), len(expected))
        self.assertEqual(state.count(), len(expected))
        for a, b in zip(found, expected, strict=True):
            self.assertIs(a, b)

    def test_each_drawings_calls_are_stated_as_python_stated_them(self) -> None:
        drawings = _harvested().drawings
        self.assertGreater(len(drawings), 0)
        for drawing in drawings:
            calls = [
                [statement_of_message(m) for m in call.statements]
                for call in drawing.calls
            ]
            with self.subTest(drawing=drawing.label):
                self.assert_as_python(calls)

    def test_equal_statements_tuples_and_lists_bools_and_ints(self) -> None:
        a = Spaced(("a",), ("b",), 1)
        calls = [
            [a, Spaced(("a",), ("b",), True), Spaced(_given(["a"]), ("b",), 1)],
            [Cleared(("r",)), Cleared(_given(["r"])), Cleared(("r",))],
            [
                SameMetal(_given(frozenset({"M1", "M2"})), "full"),
                SameMetal(_given({"M2", "M1"}), "full"),
            ],
            _EVERY_KIND + _GIVEN_OTHERWISE,
            list(reversed(_EVERY_KIND + _GIVEN_OTHERWISE)),
        ]
        self.assert_as_python(calls)

    def test_a_statement_is_found_by_identity_first(self) -> None:
        """A field that equals nothing, itself among them: the statement
        stated again is it, and another of the same field equals it, as the
        dataclass's tuple of fields compares that field by identity first;
        and a NaN, shared, alike (!1218's review)."""
        never = Never(("a",))
        widths = LeastWidths(never, ("m1",), "why")
        nan = float("nan")
        spaced = Spaced(("a",), ("b",), _given(nan))
        self.assertTrue(math.isnan(spaced.times))
        calls = [
            [widths],
            [widths],
            [LeastWidths(never, ("m1",), "why")],
            [LeastWidths(Never(("a",)), ("m1",), "why")],
            [spaced, spaced, Spaced(("a",), ("b",), _given(nan))],
            [Spaced(("a",), ("b",), _given(float("nan")))],
        ]
        self.assert_as_python(calls)

    def test_a_call_taken_back_leaves_those_before_it(self) -> None:
        state = _core.DrawState()
        state.add([Cleared(("a",))])
        before = state.count()
        state.add([Cleared(("b",)), Cleared(("c",))])
        state.truncate(before)
        self.assertEqual(state.stated(), [Cleared(("a",))])

    def test_a_list_assigned_whole_keeps_a_statement_twice(self) -> None:
        state = _core.DrawState()
        a, again = Cleared(("a",)), Cleared(("a",))
        state.set([a, again])
        self.assertEqual(state.stated(), [a, again])
        state.add([Cleared(("a",))])
        self.assertEqual(state.count(), 2)

    def test_a_call_with_a_value_of_no_statements_class_states_none(self) -> None:
        """Every statement of a call is checked first: a call of a statement
        and a value of no statements.py class states neither, and compares
        nothing (!1218's review)."""
        compared: list[str] = []

        class Counted(tuple):
            def __eq__(self, other: object) -> bool:
                compared.append("eq")
                return False

            __hash__ = tuple.__hash__

        state = _core.DrawState()
        state.add([Cleared(_given(Counted(("a",))))])
        with self.assertRaises(TypeError) as raised:
            state.add([Cleared(_given(Counted(("b",)))), object()])
        self.assertIn("statements of statements.py's classes", str(raised.exception))
        self.assertEqual(state.count(), 1)
        self.assertEqual(compared, [])


class Holder:
    """An object that a statement holds, which may hold the state."""

    state: object = None


class LockTest(unittest.TestCase):
    """The state's lock is let go of whatever Python code runs: a
    comparison's, a finalizer's, a copy's; the state is sendable, and its
    cycles collected (!1218's review)."""

    def test_a_comparison_may_read_the_state(self) -> None:
        state = _core.DrawState()
        read: list[int] = []

        class Reading(tuple):
            def __eq__(self, other: object) -> bool:
                read.append(len(state.stated()) + state.count())
                return tuple.__eq__(self, other)

            __hash__ = tuple.__hash__

        first = Cleared(_given(Reading(("a",))))
        state.add([first])
        state.add([Cleared(_given(Reading(("a",))))])
        self.assertEqual(read, [2])
        self.assertEqual(state.count(), 1)

    def test_a_finalizer_may_read_the_state(self) -> None:
        state = _core.DrawState()
        read: list[int] = []

        class Final(tuple):
            def __del__(self) -> None:
                read.append(state.count())

        state.set([Cleared(_given(Final(("a",))))])
        state.set([Cleared(("b",))])
        state.add([Cleared(_given(Final(("c",))))])
        state.truncate(1)
        gc.collect()
        self.assertEqual(read, [1, 1])

    def test_the_state_goes_to_another_thread(self) -> None:
        state = _core.DrawState()
        state.add([Cleared(("a",))])
        found: list[object] = []

        def other() -> None:
            state.add([Cleared(("b",))])
            found.append(state.stated())

        thread = threading.Thread(target=other)
        thread.start()
        thread.join()
        self.assertEqual(found, [[Cleared(("a",)), Cleared(("b",))]])

    def test_a_copy_copies_each_statement_deeply(self) -> None:
        """A transaction's copy holds copies of the statements, so that a
        change through one is no change to the layout's, and a statement of
        the layout's stated again in the copy is not the copy's own."""
        state = _core.DrawState()
        nets = ["a"]
        widths = LeastWidths(_given(nets), ("m1",), "why")
        state.add([widths, Cleared(("r",))])
        copied = copy.deepcopy(state)
        mine = copied.stated()
        self.assertEqual(mine, state.stated())
        self.assertIsNot(mine[0], widths)
        # The layout's, stated again in the copy, equals the copy's own.
        copied.add([widths])
        self.assertEqual(copied.count(), 2)
        mine[0].nets.append("y")
        self.assertEqual(widths.nets, ["a"])
        self.assertEqual(state.stated()[0].nets, ["a"])

    def test_a_copy_of_a_cycle_through_the_state_reaches_the_copy(self) -> None:
        """A statement that holds what holds the state: a copy of the state,
        or of the statement first, copies each once, the copied statement
        holding what holds the copied state, as Python's `deepcopy` of the
        list did, where reading the fields of a copy that the cycle left
        half made raised (!1218's re-check)."""
        holder = Holder()
        state = _core.DrawState()
        statement = Cleared(_given((holder,)))
        state.add([statement])
        holder.state = state
        copied = copy.deepcopy(state)
        (mine,) = copied.stated()
        self.assertIsNot(mine, statement)
        self.assertIs(_given(mine.rows[0]).state, copied)
        first = copy.deepcopy(statement)
        (theirs,) = _given(first.rows[0]).state.stated()
        self.assertIs(theirs, first)
        self.assertEqual(state.stated(), [statement])

    def test_a_comparison_that_states_the_statement_finds_it_there(self) -> None:
        """A stated statement whose comparison states the one compared with
        it, once, and finds them unequal: the search reads the state as it
        stands at each step, as Python's `in` read the list, and finds the
        statement where the comparison put it, so that it is stated once,
        as Python's list kept it, not twice (!1218's re-check)."""
        candidate = Cleared(("b",))

        def scenario(
            append: Callable[[Any], None],
            add: Callable[[Any], None],
            read: Callable[[], list[Any]],
        ) -> list[Any]:
            once = [True]

            class Appending(tuple):
                def __eq__(self, other: object) -> bool:
                    if once and other == ("b",):
                        once.clear()
                        append(candidate)
                    return False

                def __ne__(self, other: object) -> bool:
                    return not self.__eq__(other)

                __hash__ = tuple.__hash__

            append(Cleared(_given(Appending(("a",)))))
            add(candidate)
            return read()

        python: list[Any] = []

        def python_add(statement: Any) -> None:
            if statement not in python:
                python.append(statement)

        expected = scenario(python.append, python_add, lambda: list(python))
        state = _core.DrawState()
        found = scenario(
            lambda statement: state.set([*state.stated(), statement]),
            lambda statement: state.add([statement]),
            state.stated,
        )
        self.assertEqual(len(expected), 2)
        self.assertEqual(len(found), len(expected))
        self.assertIs(found[1], candidate)
        self.assertIs(expected[1], candidate)

    def test_a_cycle_through_the_state_is_collected(self) -> None:
        holder = Holder()
        state = _core.DrawState()
        state.add([Cleared(_given((holder,)))])
        holder.state = state
        held = weakref.ref(holder)
        del holder, state
        gc.collect()
        self.assertIsNone(held())


class OwnTest(unittest.TestCase):
    """What the layout states of itself and what its routing lowerings
    brought, as the state holds them: each read a value of its own, in the
    order that Python's dicts and lists kept; each written whole, read by
    its exact type first, nothing changed where any of a call's is refused;
    and the layout's identity, its copy's its own."""

    def test_the_layouts_own_statements(self) -> None:
        state = _core.DrawState()
        self.assertEqual(state.abutting(), frozenset())
        state.abut(["top", "left", "top"])
        self.assertEqual(state.abutting(), frozenset({"top", "left"}))
        self.assertIs(type(state.abutting()), frozenset)
        state.set_positions({"b": 300, "a": -100})
        self.assertEqual(list(state.positions().items()), [("b", 300), ("a", -100)])
        state.positions()["c"] = 1
        self.assertEqual(state.positions(), {"b": 300, "a": -100})
        state.add_drawn("M2", 2)
        state.add_drawn("M1", 1)
        state.add_drawn("M2", 3)
        self.assertEqual(list(state.drawn().items()), [("M2", 5), ("M1", 1)])
        state.set_drawn("M2", 1)
        self.assertEqual(state.drawn(), {"M2": 1, "M1": 1})

    def test_what_is_refused_changes_nothing(self) -> None:
        state = _core.DrawState()
        state.abut(["top"])
        for wrong in (["middle"], [1], "top"):
            with self.assertRaises((TypeError, ValueError)):
                state.abut(_given(wrong))
        self.assertEqual(state.abutting(), frozenset({"top"}))
        for positions in ({"a": 1.5}, {1: 2}, [("a", 1)], {"a": True}, {"a": 2**64}):
            with self.assertRaises((TypeError, OverflowError)):
                state.set_positions(_given(positions))
        self.assertEqual(state.positions(), {})
        state.add_drawn("M1", 2**62)
        with self.assertRaises(OverflowError):
            state.add_drawn("M1", 2**62 + 2**62)
        self.assertEqual(state.drawn(), {"M1": 2**62})

    def test_what_a_lowering_brought_adds_up(self) -> None:
        state = _core.DrawState()
        cut = Shape("via1", Rect(0, 0, 260, 260), "a")
        named = NamedCut("v1", cut)
        to_edge = ("w", "top", cut)
        meeting = ("top", cut)
        order = Ordered("a", "b", "above", ("m2",))
        state.took_wires((to_edge,), (meeting,))
        state.took_cuts((("g", "no room"),))
        state.took_found(frozenset({"v1"}), (order,), (named,))
        state.reserve_pad(Rect(0, 0, 10, 10))
        state.took_wires((), ())
        state.took_cuts((("g", "matched"), ("h", "no room")))
        state.took_found(
            frozenset({"v1", "v2"}),
            (Ordered("a", "b", "above", ("m2",)), Ordered("c", "d", "below", ())),
            (),
        )
        self.assertEqual(state.lowerings(), 2)
        self.assertEqual(
            list(state.cuts_kept().items()), [("g", "matched"), ("h", "no room")]
        )
        self.assertEqual(state.vias_found(), {"v1", "v2"})
        self.assertIs(type(state.vias_found()), set)
        # The equal order once, as the set kept it.
        self.assertEqual(len(state.orders_found()), 2)
        self.assertIn(order, state.orders_found())
        (held,) = state.named_cuts()
        self.assertIs(held, named)
        self.assertIs(state.to_edges()[0], to_edge)
        self.assertIs(state.meeting()[0], meeting)
        self.assertEqual(state.reserved_pads(), [Rect(0, 0, 10, 10)])

    def test_a_refusal_changes_nothing(self) -> None:
        """Each value read by its exact type before anything of it is read,
        hashed, compared or changed, a TypeError naming the type otherwise
        (!1239's review): an int's look-alike's `__index__` never runs, nor
        does a look-alike statement's `__hash__` or `__eq__`."""
        state = _core.DrawState()
        state.took_cuts((("g", "kept"),))
        state.took_found(frozenset({"v"}), (), ())
        state.add_drawn("M1", 1)
        before = state.fields()
        ran: list[str] = []

        class Index:
            def __index__(self) -> int:
                ran.append("__index__")
                return 1

        class Text(str):
            def __eq__(self, other: object) -> bool:
                ran.append("__eq__")
                raise RuntimeError("compared")

            __hash__ = str.__hash__

        @dataclasses.dataclass(frozen=True)
        class LookAlike:
            first: str = "a"

            def __hash__(self) -> int:
                ran.append("__hash__")
                return 1

        for name, call in (
            ("a device not a str", lambda: state.add_drawn(_given(1), _given(Index()))),
            ("fingers not an int", lambda: state.add_drawn("M1", _given(Index()))),
            ("fingers a bool", lambda: state.set_drawn("M1", _given(True))),
            ("a cut not a pair", lambda: state.took_cuts(_given((("g",),)))),
            ("a cut's reason not a str", lambda: state.took_cuts(_given((("g", 1),)))),
            ("a pad not a Rect", lambda: state.reserve_pad(_given((0, 0, 1, 1)))),
            ("wires not a list", lambda: state.took_wires(_given("not a list"), ())),
        ):
            with self.subTest(name=name), self.assertRaises(TypeError):
                call()
        self.assertEqual(ran, [])
        self.assertEqual(state.fields(), before)
        # What a lowering found is written in turn, as `apply` wrote the
        # Python fields: a refusal of the vias leaves the count, and of an
        # order the count, the vias and the orders before it, as they did
        # (!1239's re-check); none of the caller's code runs.
        first = Ordered("a", "b", "above")
        for name, vias, orders, kept in (
            ("vias not a set", _given(["v1"]), (first,), ()),
            ("vias not strs", _given(frozenset({1})), (first,), ()),
            (
                "an order of another class",
                frozenset({"v"}),
                (first, _given(Alike((("r1", "r2"), ("r3", "r4")), why="w"))),
                (first,),
            ),
            (
                "an order not a statement",
                frozenset({"v"}),
                (first, _given(LookAlike())),
                (first,),
            ),
            (
                "an order's field not a str",
                frozenset({"v"}),
                (first, Ordered(_given(Text("a")), "b", "above")),
                (first,),
            ),
            (
                "an order's field unhashable",
                frozenset({"v"}),
                (first, Ordered("a", "b", "above", _given(["m2"]))),
                (first,),
            ),
        ):
            found = _core.DrawState()
            with self.subTest(name=name), self.assertRaises(TypeError):
                found.took_found(
                    vias, orders, (NamedCut("v", Shape("via1", Rect(0, 0, 1, 1))),)
                )
            self.assertEqual(found.lowerings(), 1, name)
            self.assertEqual(found.vias_found(), {"v"} if kept else set(), name)
            self.assertEqual(found.orders_found(), set(kept), name)
            self.assertEqual(found.named_cuts(), [], name)
        self.assertEqual(ran, [])

    def test_a_copy_has_an_identity_and_objects_of_its_own(self) -> None:
        state = _core.DrawState()
        other = _core.DrawState()
        self.assertNotEqual(state.identity(), other.identity())
        holder = Holder()
        state.abut(["left"])
        state.took_wires((), (("left", holder),))
        state.took_found(frozenset({"v"}), (), ())
        copied = copy.deepcopy(state)
        self.assertNotEqual(copied.identity(), state.identity())
        self.assertEqual(copied.abutting(), frozenset({"left"}))
        self.assertEqual(copied.vias_found(), {"v"})
        self.assertEqual(copied.lowerings(), state.lowerings())
        (meeting,) = copied.meeting()
        self.assertIsNot(meeting[1], holder)
        self.assertIsInstance(meeting[1], Holder)

    def test_a_cycle_through_what_it_holds_is_collected(self) -> None:
        holder = Holder()
        state = _core.DrawState()
        state.took_wires((), (("top", holder),))
        holder.state = state
        held = weakref.ref(holder)
        del holder, state
        gc.collect()
        self.assertIsNone(held())


def _child() -> Cell:
    """A finished cell, to place."""
    child = Cell("child")
    child.freeze()
    return child


def _native(description: str = "rows") -> NativeRows:
    """Rows as placed, of nothing, read from a result message."""
    placed = placement_pb2.Placed(description=description)
    return NativeRows((), (), {}, (), {}, {}, description, {}, placed=placed)


class RowsTest(unittest.TestCase):
    """The native rows as placed and what placing them again needs, as the
    state holds them: each read a value of its own, each object in it the
    one given; each written whole, read by its exact type first, nothing
    changed where any of a call's is refused and none of the caller's code
    run; a copy sharing the rows and the messages, as `Layout._shared`
    shared them, and copying the instances, the cells and the dummies."""

    def test_a_new_state_has_no_rows(self) -> None:
        state = _core.DrawRows()
        self.assertIsNone(state.native_rows())
        self.assertEqual(state.native_at(), (0, 0, 0))
        self.assertEqual((state.before_rows(), state.after_rows()), ((), ()))
        self.assertEqual((state.descriptions(), state.dummies()), ([], []))
        for read in (
            state.row_libraries,
            state.row_modules,
            state.row_subcells,
            state.row_meets,
            state.candidate_meets,
            state.row_fill_groups,
            state.candidate_fill_groups,
            state.row_cells,
        ):
            self.assertEqual(read(), ())
        self.assertEqual(state.row_gap_sources(), ((), ()))
        self.assertEqual(state.candidate_gap_sources(), ((), ()))
        self.assertEqual(state.row_instances(), {})

    def test_each_field_reads_as_written(self) -> None:
        state = _core.DrawRows()
        rows = _native()
        state.set_native_rows(rows)
        self.assertIs(state.native_rows(), rows)
        state.set_native_rows(NativeRows((), (), {}, (), {}, {}, "", {}))
        self.assertIsNone(_given(state.native_rows()).placed)
        state.set_native_at(3, 7, 1)
        self.assertEqual(state.native_at(), (3, 7, 1))
        state.set_before_rows((0, 0, 0))
        state.set_after_rows([4, 1, 2])
        self.assertEqual(
            (state.before_rows(), state.after_rows()), ((0, 0, 0), (4, 1, 2))
        )
        state.describe("first")
        state.describe("second")
        state.redescribe(0, "again")
        self.assertEqual(state.descriptions(), ["again", "second"])
        state.descriptions().append("not stated")
        self.assertEqual(len(state.descriptions()), 2)
        dummies = (circuit_pb2.Mosfet(fingers=2), circuit_pb2.Mosfet(fingers=1))
        state.add_dummies(dummies[:1])
        state.add_dummies(list(dummies[1:]))
        self.assertEqual([id(d) for d in state.dummies()], [id(d) for d in dummies])
        library = cell_pb2.Library(top="child")
        module = circuit_pb2.Module(name="child")
        subcell = placement_pb2.Subcell()
        meet = declarations_pb2.Meet()
        group = declarations_pb2.FillGroup()
        for write, read, value in (
            (state.set_row_libraries, state.row_libraries, library),
            (state.set_row_modules, state.row_modules, module),
            (state.set_row_subcells, state.row_subcells, subcell),
            (state.set_row_meets, state.row_meets, meet),
            (state.set_candidate_meets, state.candidate_meets, meet),
            (state.set_row_fill_groups, state.row_fill_groups, group),
            (state.set_candidate_fill_groups, state.candidate_fill_groups, group),
        ):
            write([value])
            (found,) = read()
            self.assertIs(found, value)
            self.assertIs(type(read()), tuple)
        sources = ((("a", "b"), ()), ("c",))
        state.set_row_gap_sources(sources)
        state.set_candidate_gap_sources(([["d"]], []))
        self.assertEqual(state.row_gap_sources(), sources)
        self.assertEqual(state.candidate_gap_sources(), ((("d",),), ()))
        cell = Cell("top")
        second = cell.place("X2", _child())
        first = cell.place("X1", _child())
        state.set_row_instance("X2", second)
        state.set_row_instance("X1", second)
        state.set_row_instance("X1", first)
        self.assertEqual(list(state.row_instances()), ["X2", "X1"])
        self.assertIs(state.row_instances()["X1"], first)
        held = Holder()
        state.set_row_cells([held])
        self.assertIs(state.row_cells()[0], held)

    def test_a_refusal_changes_nothing(self) -> None:
        """Each value read by its exact type before anything of it is read:
        a look-alike's `__getattribute__` and an int's look-alike's
        `__index__` never run, and a message of another class, or a list
        that holds one among others, writes none."""
        state = _core.DrawRows()
        state.set_native_rows(_native())
        state.describe("rows")
        state.set_row_meets([declarations_pb2.Meet()])
        before = state.fields()
        ran: list[str] = []

        class Index:
            def __index__(self) -> int:
                ran.append("__index__")
                return 1

        @dataclasses.dataclass(frozen=True)
        class LookAlike:
            placed: object = None

            def __getattribute__(self, name: str) -> object:
                ran.append("__getattribute__")
                return object.__getattribute__(self, name)

        wrongly_placed = _native()
        object.__setattr__(wrongly_placed, "placed", circuit_pb2.Mosfet())
        meet = declarations_pb2.Meet()
        for name, call in (
            ("rows not NativeRows", lambda: state.set_native_rows(_given(LookAlike()))),
            ("placed not Placed", lambda: state.set_native_rows(wrongly_placed)),
            ("a place not an int", lambda: state.set_native_at(_given(Index()), 0, 0)),
            ("a place a bool", lambda: state.set_native_at(0, _given(True), 0)),
            ("counts not a sequence", lambda: state.set_before_rows(_given(3))),
            ("a count not an int", lambda: state.set_after_rows(_given((Index(),)))),
            ("a description not a str", lambda: state.describe(_given(1))),
            ("an index not an int", lambda: state.redescribe(_given(Index()), "x")),
            (
                "a dummy of another class",
                lambda: state.add_dummies(_given([circuit_pb2.Mosfet(), meet])),
            ),
            (
                "meets among others",
                lambda: state.set_row_meets(
                    _given([meet, declarations_pb2.FillGroup()])
                ),
            ),
            ("meets not a sequence", lambda: state.set_candidate_meets(_given(meet))),
            (
                "a library of another class",
                lambda: state.set_row_libraries(_given([circuit_pb2.Module()])),
            ),
            ("sources not a pair", lambda: state.set_row_gap_sources(_given(((),)))),
            (
                "a source not a str",
                lambda: state.set_candidate_gap_sources(_given(([[1]], []))),
            ),
            (
                "an instance not an Instance",
                lambda: state.set_row_instance("X1", _given(Holder())),
            ),
            ("cells not a sequence", lambda: state.set_row_cells(_given(Holder()))),
        ):
            with self.subTest(name=name), self.assertRaises(TypeError):
                call()
        with self.assertRaises(IndexError):
            state.redescribe(1, "none there")
        with self.assertRaises(OverflowError):
            state.set_native_at(-1, 0, 0)
        self.assertEqual(ran, [])
        self.assertEqual(state.fields(), before)

    def test_a_copy_shares_the_rows_and_copies_what_is_drawn(self) -> None:
        """A transaction's copy holds the rows as placed and the messages
        that it was given, as `Layout._shared` shared them, and copies of
        the instances, the cells that rows of cells placed and the dummies,
        the instances those of the copy of the cell that places them."""
        state = _core.DrawRows()
        rows = _native()
        meet = declarations_pb2.Meet()
        dummy = circuit_pb2.Mosfet(fingers=2)
        cell = Cell("top")
        instance = cell.place("X1", _child())
        held = Holder()
        state.set_native_rows(rows)
        state.set_row_meets([meet])
        state.add_dummies([dummy])
        state.set_row_instance("X1", instance)
        state.set_row_cells([held])
        state.set_row_gap_sources(((("a",),), ()))
        copied_cell, copied = copy.deepcopy((cell, state))
        self.assertIs(copied.native_rows(), rows)
        self.assertIs(copied.row_meets()[0], meet)
        (copied_dummy,) = copied.dummies()
        self.assertIsNot(copied_dummy, dummy)
        self.assertEqual(copied_dummy, dummy)
        self.assertIs(copied.row_instances()["X1"], copied_cell.instances[0])
        self.assertIsNot(copied.row_instances()["X1"], instance)
        self.assertIsNot(copied.row_cells()[0], held)
        self.assertIsInstance(copied.row_cells()[0], Holder)
        self.assertEqual(copied.row_gap_sources(), state.row_gap_sources())
        state.describe("only the layout's")
        self.assertEqual(copied.descriptions(), [])

    def test_a_cycle_through_the_rows_is_collected(self) -> None:
        holder = Holder()
        state = _core.DrawRows()
        state.set_row_cells([holder])
        holder.state = state
        held = weakref.ref(holder)
        del holder, state
        gc.collect()
        self.assertIsNone(held())

    def test_the_collector_sees_every_object_held(self) -> None:
        """Each field holding an object of its own, the collector finds each
        through the rows (`gc.get_referents` reads what they traverse), so
        that a cycle through any of them is collected (Sol's review of
        !1266, where only four fields were held)."""
        state = _core.DrawRows()
        cell = Cell("top")
        held: dict[str, object] = {
            "rows": _native(),
            "dummy": circuit_pb2.Mosfet(fingers=1),
            "library": cell_pb2.Library(top="child"),
            "module": circuit_pb2.Module(name="child"),
            "subcell": placement_pb2.Subcell(),
            "meet": declarations_pb2.Meet(),
            "candidate meet": declarations_pb2.Meet(),
            "fill group": declarations_pb2.FillGroup(),
            "candidate fill group": declarations_pb2.FillGroup(),
            "instance": cell.place("X1", _child()),
            "row cell": Holder(),
        }
        state.set_native_rows(held["rows"])
        state.add_dummies([held["dummy"]])
        state.set_row_libraries([held["library"]])
        state.set_row_modules([held["module"]])
        state.set_row_subcells([held["subcell"]])
        state.set_row_meets([held["meet"]])
        state.set_candidate_meets([held["candidate meet"]])
        state.set_row_fill_groups([held["fill group"]])
        state.set_candidate_fill_groups([held["candidate fill group"]])
        state.set_row_instance("X1", held["instance"])
        state.set_row_cells([held["row cell"]])
        seen = gc.get_referents(state)
        for name, value in held.items():
            with self.subTest(name=name):
                self.assertTrue(any(found is value for found in seen))
        self.assertEqual(len(seen), len(held))

    def test_a_description_is_written_as_a_list_assigns(self) -> None:
        """`redescribe` takes an index as a list's assignment took it: a
        negative one from the end, one past either end an IndexError, and
        one past an index-sized integer an IndexError, each in the list's
        words, nothing changed where it raises (Sol's review of !1266)."""
        written = ["first", "second", "third"]
        n = len(written)
        for index in (
            0,
            n - 1,
            -1,
            -n,
            -n - 1,
            n,
            2**63 - 1,
            2**63,
            2**64,
            -(2**63),
            -(2**64),
        ):
            state = _core.DrawRows()
            for description in written:
                state.describe(description)
            python = list(written)
            expected: object = None
            try:
                python[index] = "again"
            except IndexError as error:
                expected = str(error)
            found: object = None
            try:
                state.redescribe(index, "again")
            except IndexError as error:
                found = str(error)
            with self.subTest(index=index):
                self.assertEqual(found, expected)
                self.assertEqual(state.descriptions(), python)


class _Counting(tuple):
    """A statement's value that counts its comparisons."""

    compared: list[int] = []

    def __eq__(self, other: object) -> bool:
        _Counting.compared.append(1)
        return tuple.__eq__(self, other)

    __hash__ = tuple.__hash__


class _Raising(tuple):
    """A statement's value whose comparison raises."""

    def __eq__(self, other: object) -> bool:
        raise RuntimeError("compared")

    __hash__ = tuple.__hash__


def _drawn() -> tuple[_core.DrawState, _core.DrawRows, Cell]:
    """A state, its rows and a cell with a shape, a pin and an instance."""
    state = _core.DrawState()
    rows = _core.DrawRows()
    rows.set_native_rows(_native())
    cell = Cell("top")
    cell.add("m1", Rect(0, 0, 100, 100), "a", cell_pb2.Shape.GENERATED)
    cell.pin("a", "m1", Rect(0, 0, 100, 100))
    cell.place("X1", _child())
    state.add([Cleared(("r",))])
    state.abut(["top"])
    state.set_positions({"b": 1, "a": 2})
    return state, rows, cell


class OriginTest(unittest.TestCase):
    """What a snapshot reads of the layout's state (`DrawState.origin`),
    compared as `_Origin.matches` compared it: the rows by identity, then
    the layout, what is drawn, the statements, the edges, the pins' places,
    whether finished and the lowerings, each object by `is`, then `==`."""

    def test_an_origin_matches_its_state_alone(self) -> None:
        state, rows, cell = _drawn()
        read = state.origin(rows, cell)
        self.assertTrue(read.matches(state.origin(rows, cell)))

        def shape_again(cell: Cell) -> None:
            s = cell.shapes[0]
            cell.shapes[0] = Shape(s.layer, s.rect, s.net, s.source)

        def transform_again(cell: Cell) -> None:
            t = cell.instances[0].transform
            cell.instances[0].transform = Transform(t.x, t.y, t.rotation, t.mirror)

        # Equal values, other objects: the same state, as `==` found them.
        for name, change in (
            ("a shape", shape_again),
            ("a transform", transform_again),
        ):
            state, rows, cell = _drawn()
            read = state.origin(rows, cell)
            change(cell)
            with self.subTest(name=name):
                self.assertTrue(read.matches(state.origin(rows, cell)))
        changes: list[
            tuple[str, Callable[[_core.DrawState, _core.DrawRows, Cell], object]]
        ] = [
            ("a shape drawn", lambda s, r, c: c.add("m2", Rect(0, 0, 1, 1), "a")),
            (
                "a shape replaced",
                lambda s, r, c: c.shapes.__setitem__(0, Shape("m2", Rect(0, 0, 1, 1))),
            ),
            ("a pin", lambda s, r, c: c.pin("b", "m1", Rect(0, 0, 1, 1))),
            ("an instance moved", lambda s, r, c: c.instances[0].move(0, 10)),
            ("a statement", lambda s, r, c: s.add([Cleared(("q",))])),
            ("an edge", lambda s, r, c: s.abut(["top", "left"])),
            ("a pin's place", lambda s, r, c: s.set_positions({"a": 2, "b": 3})),
            ("the rows", lambda s, r, c: r.set_native_rows(_native())),
            ("finished", lambda s, r, c: c.freeze()),
            ("a lowering", lambda s, r, c: s.took_found(frozenset(), (), ())),
        ]
        for name, change in changes:
            state, rows, cell = _drawn()
            read = state.origin(rows, cell)
            change(state, rows, cell)
            with self.subTest(name=name):
                self.assertFalse(read.matches(state.origin(rows, cell)))
        # The pins' places in another order are the same places.
        state, rows, cell = _drawn()
        read = state.origin(rows, cell)
        state.set_positions({"a": 2, "b": 1})
        self.assertTrue(read.matches(state.origin(rows, cell)))
        # Another layout's state, though it holds the same.
        other = copy.deepcopy(state)
        self.assertFalse(read.matches(other.origin(rows, cell)))

    def test_a_statement_is_compared_as_python_compared_it(self) -> None:
        """The same statement compared by `is` alone; an equal one by `==`,
        once; one whose `==` raises raises, as the tuple's comparison
        raised; none compared where the rows differ."""
        state, rows, cell = _drawn()
        held = Cleared(_given(_Counting(("x",))))
        state.set([held])
        read = state.origin(rows, cell)
        _Counting.compared.clear()
        self.assertTrue(read.matches(state.origin(rows, cell)))
        self.assertEqual(_Counting.compared, [])
        state.set([Cleared(_given(_Counting(("x",))))])
        self.assertTrue(read.matches(state.origin(rows, cell)))
        self.assertEqual(len(_Counting.compared), 1)
        state.set([Cleared(_given(_Raising(("x",))))])
        read = state.origin(rows, cell)
        state.set([Cleared(_given(_Raising(("x",))))])
        with self.assertRaisesRegex(RuntimeError, "compared"):
            read.matches(state.origin(rows, cell))
        # A statement more, after one whose comparison raises: CPython
        # compares the items that two tuples both hold before their counts,
        # so the comparison raises, as base's tuple did (Sol's review of
        # !1275).
        raising = Cleared(_given(_Raising(("x",))))
        state.set([Cleared(_given(_Raising(("x",)))), Cleared(("more",))])
        with self.assertRaisesRegex(RuntimeError, "compared"):
            _ = (raising,) == tuple(state.stated())
        state.set([raising])
        read = state.origin(rows, cell)
        state.set([Cleared(_given(_Raising(("x",)))), Cleared(("more",))])
        with self.assertRaisesRegex(RuntimeError, "compared"):
            read.matches(state.origin(rows, cell))
        rows.set_native_rows(_native())
        self.assertFalse(read.matches(state.origin(rows, cell)))

    def test_an_origin_is_copied_and_pickled_as_bases_was(self) -> None:
        """As base's `_Origin`, a frozen dataclass, was (the re-check of
        !1275): `copy.copy` holds the same objects; `copy.deepcopy` copies
        each with the memo, so that a copy beside the state's holds the
        copied state's statements; pickling gives an origin that matches;
        and rows of mapping proxies can't be copied deeply or pickled,
        unless the memo gives them, as a transaction's does."""
        state, rows, cell = _drawn()
        no_rows = _core.DrawRows()
        read = state.origin(no_rows, cell)
        now = state.origin(no_rows, cell)
        shallow = copy.copy(read)
        self.assertEqual(
            {id(o) for o in gc.get_referents(shallow)},
            {id(o) for o in gc.get_referents(read)},
        )
        for name, copied in (
            ("copy", shallow),
            ("deepcopy", copy.deepcopy(read)),
            ("pickle", pickle.loads(pickle.dumps(read))),
        ):
            with self.subTest(name=name):
                self.assertIsInstance(copied, _core.Origin)
                self.assertTrue(copied.matches(now))
        copied_state, copied_read = copy.deepcopy((state, read))
        (statement,) = copied_state.stated()
        self.assertIsNot(statement, state.stated()[0])
        self.assertTrue(any(o is statement for o in gc.get_referents(copied_read)))
        # Rows of mapping proxies, as the placement's are.
        proxied = NativeRows((), (), MappingProxyType({}), (), {}, {}, "", {})
        rows.set_native_rows(proxied)
        held = state.origin(rows, cell)
        for name, call in (
            ("deepcopy", lambda: copy.deepcopy(held)),
            ("pickle", lambda: pickle.dumps(held)),
        ):
            with (
                self.subTest(name=name),
                self.assertRaisesRegex(TypeError, "mappingproxy"),
            ):
                call()
        shared = copy.deepcopy(held, {id(proxied): proxied})
        self.assertTrue(shared.matches(state.origin(rows, cell)))
        with self.assertRaisesRegex(TypeError, "frozen must be a bool, not int"):
            _core.Origin.rebuilt(0, (), (), (), None, (), (), (), 1, 0)

    def test_an_origin_of_no_cell_is_refused(self) -> None:
        state = _core.DrawState()
        with self.assertRaisesRegex(TypeError, "cell must be a Cell, not list"):
            state.origin(_core.DrawRows(), _given([]))

    def test_a_cycle_through_an_origin_is_collected(self) -> None:
        holder = Holder()
        state, rows, cell = _drawn()
        state.set([Cleared(_given((holder,)))])
        holder.state = state.origin(rows, cell)
        held = weakref.ref(holder)
        del holder, state
        gc.collect()
        self.assertIsNone(held())


def _python_staged(
    stated: tuple[Any, ...], staged: tuple[Any, ...], statements: tuple[Any, ...]
) -> tuple[tuple[Any, ...], tuple[Any, ...]]:
    """`Snapshot.state`'s staging as Python's list and its `in` made it."""
    found, added = list(stated), list(staged)
    for statement in statements:
        if statement not in found:
            found.append(statement)
            added.append(statement)
    return tuple(found), tuple(added)


class StagedTest(unittest.TestCase):
    """A snapshot's statements staged (`_core.staged`) as Python's list and
    its `in` staged them: each that none stated is or equals added to both,
    in its order, the objects themselves."""

    def test_statements_are_staged_as_pythons_in_staged_them(self) -> None:
        stated = (_EVERY_KIND[0], _EVERY_KIND[1])
        staged = (_EVERY_KIND[1],)
        given = (
            *_EVERY_KIND,
            *_GIVEN_OTHERWISE,
            Cleared(("a", "b")),
            _EVERY_KIND[3],
            _EVERY_KIND[3],
        )
        found = _core.staged(stated, staged, given)
        expected = _python_staged(stated, staged, given)
        self.assertEqual(found, expected)
        for mine, theirs in zip(
            found[0] + found[1], expected[0] + expected[1], strict=True
        ):
            self.assertIs(mine, theirs)
        self.assertEqual(_core.staged((), (), ()), ((), ()))

    def test_a_comparison_that_raises_raises(self) -> None:
        stated = (Cleared(_given(_Raising(("x",)))),)
        with self.assertRaisesRegex(RuntimeError, "compared"):
            _core.staged(stated, (), (Cleared(_given(_Raising(("x",)))),))


class ApplyTest(unittest.TestCase):
    """`apply`'s steps (`_core.apply`) run in the crate's order, each a
    method of the steps given, the first that raises stopping the rest; and
    `Layout.apply`'s steps (`_Applying`) are each of them."""

    STEPS = (
        "unchanged",
        "staged",
        "least_rows",
        "rows_again",
        "shapes",
        "pins",
        "wires",
        "kept",
        "cuts_kept",
        "choices",
        "found",
        "reserved_pads",
    )

    def test_the_steps_run_in_order(self) -> None:
        ran: list[str] = []

        class Steps:
            def __getattr__(self, name: str) -> Callable[[], None]:
                return lambda: ran.append(name)

        _core.apply(Steps())
        self.assertEqual(tuple(ran), self.STEPS)
        for name in self.STEPS:
            self.assertTrue(callable(getattr(_Applying, name)), name)

    def test_a_step_that_raises_stops_the_rest(self) -> None:
        for k, failing in enumerate(self.STEPS):
            ran: list[str] = []

            class Steps:
                def __getattr__(self, name: str) -> Callable[[], None]:
                    def step() -> None:
                        ran.append(name)
                        if name == failing:
                            raise ValueError(name)

                    return step

            with (
                self.subTest(step=failing),
                self.assertRaisesRegex(ValueError, failing),
            ):
                _core.apply(Steps())
            self.assertEqual(tuple(ran), self.STEPS[: k + 1])


_CHECKS = (
    ("owned", ()),
    ("cells", ()),
    ("excluded_areas", ()),
    ("crowded", ()),
    ("unringed_junctions", ("forward_biased",)),
    ("latchup_marks", ("forward_biased", "latchup_mark")),
    ("second_rings", ("forward_biased", "second_ring")),
    ("near_taps", ("second_ring", "latchup_mark", "draws_mark")),
    ("coincident_cuts", ()),
    ("relax", ("relaxed",)),
    ("ports_pinned", ()),
    ("instances_placed", ()),
    ("fingers", ()),
    ("pins_on_metal", ()),
    ("off_grid", ()),
    ("unexcluded", ()),
    ("blocks_fill", ()),
    ("intervening", ("intervening",)),
    ("plates", ("no_straddle",)),
    ("wide_stubs", ("wide_stubs",)),
    ("unfound_names", ()),
    ("unreached", ("block",)),
    ("short_of_edges", ()),
    ("misplaced", ("block",)),
    ("abutment", ("abutting",)),
    ("rows_techniques", ("native_rows",)),
    ("stated_techniques", ("native_rows", "stated")),
    ("spaced", ("spaced",)),
    ("widened", ("widened",)),
    ("covered", ("same_metal",)),
    ("unstated_partials", ()),
    ("dummy_switches", ("switches",)),
)
_RECORDS = (
    "named_dummies",
    "turned",
    "single_cuts",
    "guard_rings",
    "tap_rows",
    "transistor_rows",
    "least_widths",
    "no_matched_enclosures",
    "allow_unrelated_conductors",
    "partial_same_metal",
    "gaps_alike",
    "no_end_pads",
    "least_rows",
    "named_cuts",
    "abutting",
    "flatten",
    "well_nets",
    "freeze",
)


class _Logged:
    """`finish`'s steps that log what they are asked: each fact holding
    where `facts` names it, each step finding the problems that `found`
    gives it."""

    def __init__(
        self, facts: set[str], found: dict[str, list[Any]] | None = None
    ) -> None:
        self.facts = facts
        self.found = found or {}
        self.log: list[str] = []

    def __getattr__(self, name: str) -> Callable[..., Any]:
        if name.startswith("has_"):

            def fact() -> object:
                self.log.append(name)
                return name[4:] in self.facts

            return fact

        def step() -> object:
            self.log.append(name)
            return self.found.get(name, [])

        return step

    def description(self) -> str:
        self.log.append("description")
        return "rows here"

    def refuse(self, text: str) -> None:
        raise ValueError(text)


class FinishTest(unittest.TestCase):
    """`Layout.finish`'s order (`_core.finish`, draw/'s `finish_order`):
    each check where its facts hold, read in turn when it is reached; the
    problems kept in their order; connectivity only where none was found;
    the refusal in `finish`'s words; then the records; and `_Finishing`
    holding each step and fact."""

    def test_every_fact_runs_every_check_then_the_records(self) -> None:
        facts = {fact for _, needed in _CHECKS for fact in needed}
        steps = _Logged(facts)
        _core.finish("cell", steps)
        expected: list[str] = []
        for step, needed in _CHECKS:
            expected += [f"has_{fact}" for fact in needed]
            expected.append(step)
        expected += ["connectivity", *_RECORDS]
        self.assertEqual(steps.log, expected)

    def test_no_fact_runs_the_checks_that_always_run(self) -> None:
        steps = _Logged(set())
        _core.finish("cell", steps)
        ran = [s for s in steps.log if not s.startswith("has_")]
        always = [step for step, needed in _CHECKS if not needed]
        self.assertEqual(ran, [*always, "connectivity", *_RECORDS])
        # Each condition's first fact alone, read where its check stands.
        read = [s for s in steps.log if s.startswith("has_")]
        self.assertEqual(read, [f"has_{needed[0]}" for _, needed in _CHECKS if needed])

    def test_problems_refuse_the_layout_in_finishs_words(self) -> None:
        steps = _Logged(
            set(),
            {"ports_pinned": ["port a has no pin"], "fingers": ["M1 off", "M2 off"]},
        )
        with self.assertRaises(ValueError) as raised:
            _core.finish("inv", steps)
        self.assertEqual(
            str(raised.exception),
            "inv:\n  port a has no pin\n  M1 off\n  M2 off\n\nRows:\nrows here",
        )
        self.assertNotIn("connectivity", steps.log)
        self.assertEqual(steps.log[-1], "description")
        self.assertFalse(set(_RECORDS) & set(steps.log))

    def test_a_lone_surrogate_reaches_the_refusal(self) -> None:
        """A problem, a name and a description that hold a lone surrogate,
        which no Rust `str` can: the refusal's words are Python's join of
        them (Sol's review of !1286)."""

        class Lone(_Logged):
            def description(self) -> str:
                return "rows\ud800"

        steps = Lone(set(), {"pins_on_metal": ["pin a at m1\ud800"]})
        with self.assertRaises(ValueError) as raised:
            _core.finish("in\ud800", steps)
        self.assertEqual(
            str(raised.exception), "in\ud800:\n  pin a at m1\ud800\n\nRows:\nrows\ud800"
        )

    def test_a_step_that_raises_stops_the_rest(self) -> None:
        class Raising(_Logged):
            def coincident_cuts(self) -> list[str]:
                self.log.append("coincident_cuts")
                raise RuntimeError("two cuts")

        steps = Raising(set())
        with self.assertRaisesRegex(RuntimeError, "two cuts"):
            _core.finish("cell", steps)
        self.assertEqual(steps.log[-1], "coincident_cuts")
        self.assertNotIn("relax", steps.log)

    def test_values_of_other_types_are_refused(self) -> None:
        for name, found, words in (
            (
                "a fact not a bool",
                {"has": 1},
                "has_forward_biased must give a bool, not int",
            ),
            (
                "problems not a list",
                {"step": "x"},
                "owned must be a list or a tuple, not str",
            ),
            (
                "a problem not a str",
                {"problem": [1]},
                "a problem must be a str, not int",
            ),
        ):

            class Given(_Logged):
                def has_forward_biased(self) -> object:
                    return found.get("has", False)

                def owned(self) -> object:
                    if "step" in found:
                        return found["step"]
                    return found.get("problem", [])

            with self.subTest(name=name), self.assertRaisesRegex(TypeError, words):
                _core.finish("cell", Given(set()))

    def test_finishing_has_each_step_and_fact(self) -> None:
        names = {step for step, _ in _CHECKS} | {"connectivity", *_RECORDS}
        names |= {f"has_{fact}" for _, needed in _CHECKS for fact in needed}
        names |= {"description", "refuse"}
        for name in sorted(names):
            self.assertTrue(callable(getattr(_Finishing, name, None)), name)


def _in_small_stack(run: Callable[[], object], size: int) -> list[object]:
    """What `run` gives or raises, in a thread of a stack of `size` bytes."""
    found: list[object] = []

    def target() -> None:
        try:
            found.append(run())
        except Exception as error:  # noqa: BLE001
            found.append(type(error))

    threading.stack_size(size)
    try:
        thread = threading.Thread(target=target)
        thread.start()
        thread.join()
    finally:
        threading.stack_size(0)
    return found


def _nested(depth: int) -> tuple[object, ...]:
    nested: tuple[object, ...] = ()
    for _ in range(depth):
        nested = (nested,)
    return nested


class DepthTest(unittest.TestCase):
    """A value nested past the keys' depth has no key, and is read in no
    recursion as deep as it, stated or compared: its comparison is Python's
    own, which raises where Python's `in` raised."""

    def test_a_deep_value_is_stated_in_no_deep_recursion(self) -> None:
        deep = Cleared(_given(_nested(100_000)))

        def stated() -> object:
            state = _core.DrawState()
            state.add([deep])
            return state.count()

        self.assertEqual(_in_small_stack(stated, 256 * 1024), [1])

    def test_a_deep_value_is_compared_as_pythons_in_compared_it(self) -> None:
        """A second statement as deep, of no key, compared with the first
        by Python's `==` on a stack where Python's own comparison runs, with
        the same outcome: this guards the state's walk against a native
        recursion over the value's depth, which a comparison of the values
        in Rust would make (9163e376d failed it only as its state was
        unsendable)."""
        first = Cleared(_given(_nested(100_000)))
        second = Cleared(_given(_nested(100_000)))
        state = _core.DrawState()
        state.add([first])

        def python() -> object:
            return second in [first]

        def stated() -> object:
            state.add([second])
            return state.count() == 1

        size = 16 * 1024 * 1024
        expected = _in_small_stack(python, size)
        self.assertEqual(_in_small_stack(stated, size), expected)
        self.assertEqual(state.count(), 1)


if __name__ == "__main__":
    unittest.main()
