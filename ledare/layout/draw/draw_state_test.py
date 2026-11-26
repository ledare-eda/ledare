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
import threading
import unittest
import weakref
from collections.abc import Callable
from pathlib import Path
from typing import Any

from google.protobuf import text_format
from python.runfiles import runfiles

from ledare.layout import _core
from ledare.layout.cell import NamedCut, Shape
from ledare.layout.draw import harvested_pb2
from ledare.layout.geometry import Rect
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
