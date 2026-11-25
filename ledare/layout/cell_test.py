"""Tests building cells, their hierarchy, and their data form."""

from __future__ import annotations

import copy
import gc
import inspect
import pickle
import sys
import unittest
import unittest.mock
import weakref
from collections.abc import Callable
from typing import Any, cast

from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2, turned
from ledare.layout.cell import (
    Cell,
    CellError,
    Edge,
    EndPadOutcome,
    G13Line,
    G13Outcome,
    GapsAlikeStatement,
    Instance,
    OpenLayersStatement,
    Pin,
    RelaxationStatement,
    Shape,
    Shapes,
    TurnedDeviceRecord,
    from_library,
)
from ledare.layout.geometry import Rect, Transform
from ledare.pdk import pdk as pdk_lib


class _Marker:
    """An object whose weak reference tells when it is collected."""


class _Layer(str):
    """A str of a subclass, which may hold a reference back."""

    back: object = None


class _Unprintable:
    """A value whose repr raises, as a refusal must not call it."""

    def __repr__(self) -> str:
        raise RuntimeError("no repr")


class _SubCell(Cell):
    """A subclass of `Cell`, which an instance's cell and parent aren't."""


def _refusal(call: Any) -> BaseException:
    """The error that `call` raises."""
    try:
        call()
    except Exception as error:
        return error
    raise AssertionError("no error")


class ShapeAndPinTest(unittest.TestCase):
    """What `Shape` and `Pin` keep of the frozen dataclasses that they
    replace: their fields and defaults, an equality, hash and `repr` without
    what drew them, `replace`, copies and matching."""

    def test_fields_and_defaults(self) -> None:
        shape = Shape("m1", Rect(0, 0, 1, 1))
        self.assertEqual(
            (shape.layer, shape.rect, shape.net, shape.source),
            ("m1", Rect(0, 0, 1, 1), "", cell_pb2.Shape.UNKNOWN),
        )
        self.assertEqual((shape.relaxed_strip, shape.scope), (False, ""))
        named = Shape(
            layer="m2",
            rect=Rect(0, 0, 2, 2),
            net="a",
            source=cell_pb2.Shape.BLOCK,
            relaxed_strip=True,
            scope="X1",
        )
        self.assertEqual(
            (named.layer, named.net, named.source, named.relaxed_strip, named.scope),
            ("m2", "a", cell_pb2.Shape.BLOCK, True, "X1"),
        )
        pin = Pin("a", "m1", Rect(0, 0, 1, 1))
        self.assertEqual((pin.net, pin.layer, pin.scope), ("a", "m1", ""))
        # The very objects given.
        rect = Rect(0, 0, 3, 3)
        self.assertIs(Shape("m1", rect).rect, rect)

    def test_what_drew_it_is_out_of_its_equality_hash_and_repr(self) -> None:
        a = Shape("m1", Rect(0, 0, 1, 1), "n", cell_pb2.Shape.BLOCK, scope="X1")
        b = Shape("m1", Rect(0, 0, 1, 1), "n", cell_pb2.Shape.GENERATED)
        self.assertEqual(a, b)
        self.assertEqual(hash(a), hash(b))
        self.assertEqual(
            repr(a),
            "Shape(layer='m1', rect=Rect(x0=0, y0=0, x1=1, y1=1), net='n', "
            "source=2, relaxed_strip=False)",
        )
        self.assertNotEqual(a, a.replace(relaxed_strip=True))
        self.assertNotEqual(a, a.replace(net="m"))
        p = Pin("n", "m1", Rect(0, 0, 1, 1), "X1")
        self.assertEqual(p, Pin("n", "m1", Rect(0, 0, 1, 1)))
        self.assertEqual(
            repr(p), "Pin(net='n', layer='m1', rect=Rect(x0=0, y0=0, x1=1, y1=1))"
        )
        self.assertNotEqual(p, p.replace(layer="m2"))
        other: object = (a.layer, a.rect, a.net, a.relaxed_strip)
        self.assertNotEqual(a, other)

    def test_hashes_are_their_compared_fields_tuples(self) -> None:
        for layer, net, strip in (("m1", "", False), ("µ", "X1/a b", True)):
            for rect in (Rect(-1, -1, 0, 0), Rect(-(2**63), 0, 2**63 - 1, 2**61 - 1)):
                shape = Shape(layer, rect, net, relaxed_strip=strip)
                pin = Pin(net, layer, rect)
                with self.subTest(shape=shape):
                    self.assertEqual(hash(shape), hash((layer, rect, net, strip)))
                    self.assertEqual(hash(pin), hash((net, layer, rect)))

    def test_replace_changes_the_fields_given(self) -> None:
        shape = Shape("m1", Rect(0, 0, 1, 1), "n", 1, True, "X1")
        moved = shape.replace(rect=Rect(5, 5, 6, 6), scope="")
        self.assertEqual(
            (moved.layer, moved.rect, moved.net, moved.source, moved.relaxed_strip),
            ("m1", Rect(5, 5, 6, 6), "n", 1, True),
        )
        self.assertEqual((moved.scope, shape.scope), ("", "X1"))
        pin = Pin("n", "m1", Rect(0, 0, 1, 1), "X1").replace(net="o")
        self.assertEqual((pin.net, pin.scope), ("o", "X1"))

    def test_transformed_keeps_all_but_the_rectangle(self) -> None:
        shape = Shape("m1", Rect(0, 0, 10, 20), "n", 2, True, "X1")
        turned_shape = shape.transformed(Transform(5, 0, 90))
        self.assertEqual(turned_shape.rect, Rect(-15, 0, 5, 10))
        self.assertEqual(
            (turned_shape.source, turned_shape.relaxed_strip, turned_shape.scope),
            (2, True, "X1"),
        )
        pin = Pin("n", "m1", Rect(0, 0, 10, 20), "X1").transformed(
            Transform(mirror=True)
        )
        self.assertEqual((pin.rect, pin.scope), (Rect(0, -20, 10, 0), "X1"))

    def test_none_is_no_str_of_theirs(self) -> None:
        # Refused, never taken for the default "" (or for a field that
        # `replace` keeps), as a dataclass held None as given.
        rect = Rect(0, 0, 1, 1)
        none: Any = None
        for made in (
            lambda: Shape("m1", rect, none),
            lambda: Shape("m1", rect, "a", scope=none),
            lambda: Shape(none, rect),
            lambda: Pin("a", "m1", rect, none),
            lambda: Pin(none, "m1", rect),
            lambda: Shape("m1", rect).replace(net=none),
            lambda: Shape("m1", rect).replace(rect=none),
            lambda: Shape("m1", rect).replace(source=none),
            lambda: Pin("a", "m1", rect).replace(scope=none),
        ):
            with self.assertRaises(TypeError):
                made()

    def test_signatures_give_the_defaults(self) -> None:
        self.assertEqual(
            str(inspect.signature(Shape)),
            "(layer, rect, net='', source=0, relaxed_strip=False, scope='')",
        )
        self.assertEqual(str(inspect.signature(Pin)), "(net, layer, rect, scope='')")
        self.assertEqual(
            str(inspect.signature(Transform)), "(x=0, y=0, rotation=0, mirror=False)"
        )

    def test_a_str_subclass_is_held_as_its_str_and_no_cycle_outlives_gc(self) -> None:
        # A str of a subclass could refer back to the value that holds it,
        # a cycle that these types, which the collector doesn't traverse,
        # would keep: they hold its exact str.
        layer = _Layer("m1")
        shape = Shape(layer, Rect(0, 0, 1, 1), _Layer("a"), scope=_Layer("X1"))
        pin = Pin(_Layer("a"), layer, Rect(0, 0, 1, 1), _Layer("X1"))
        for held in (
            shape.layer,
            shape.net,
            shape.scope,
            pin.net,
            pin.layer,
            pin.scope,
        ):
            self.assertIs(type(held), str)
        self.assertEqual((shape.layer, shape.net, shape.scope), ("m1", "a", "X1"))
        self.assertIs(type(shape.replace(net=_Layer("b")).net), str)
        self.assertIs(type(pin.replace(layer=_Layer("m2")).layer), str)
        # A cycle through the str given, its values and an object that
        # tells when it goes: collected.
        marker = _Marker()
        layer.back = (shape, pin, marker)
        gone = weakref.ref(marker)
        del layer, shape, pin, marker
        gc.collect()
        self.assertIsNone(gone())

    def test_frozen_copied_and_matched(self) -> None:
        shape = Shape("m1", Rect(0, 0, 1, 1), "n", 2, True, "X1")
        with self.assertRaises(AttributeError):
            setattr(shape, "net", "o")
        for copied in (
            copy.copy(shape),
            copy.deepcopy(shape),
            pickle.loads(pickle.dumps(shape)),
        ):
            self.assertEqual(copied, shape)
            self.assertEqual((copied.source, copied.scope), (2, "X1"))
            self.assertIsNot(copied, shape)
        pin = Pin("n", "m1", Rect(0, 0, 1, 1), "X1")
        self.assertEqual(pickle.loads(pickle.dumps(pin)).scope, "X1")
        match shape:
            case Shape(layer, rect, net=net, scope=scope):
                self.assertEqual(
                    (layer, rect, net, scope), ("m1", Rect(0, 0, 1, 1), "n", "X1")
                )
            case _:
                self.fail("no match")
        match pin:
            case Pin(net, layer, rect, scope):
                self.assertEqual((net, layer, scope), ("n", "m1", "X1"))
            case _:
                self.fail("no match")
        self.assertEqual(
            (Shape.__module__, Pin.__module__), ("ledare.layout.cell",) * 2
        )


def _leaf(name: str = "leaf", width: int = 100) -> Cell:
    """A finished cell with a shape on "m1" of net a, a well, and a pin."""
    cell = Cell(name)
    cell.add("m1", Rect(0, 0, width, 50), "a")
    cell.add("nwell", Rect(-10, -10, 20, 20))
    cell.pin("a", "m1", Rect(0, 0, 20, 50))
    cell.freeze()
    return cell


def _hierarchy() -> tuple[Cell, Cell, Cell]:
    """top places mid twice, and mid places leaf once."""
    leaf = _leaf()
    mid = Cell("mid")
    mid.add("m2", Rect(0, 0, 10, 10), "b")
    mid.place("X3", leaf).orient(90).move(1000, 0)
    mid.pin("b", "m2", Rect(0, 0, 10, 10))
    mid.freeze()
    top = Cell("top")
    top.add("m3", Rect(5, 5, 15, 15), "c")
    top.place("X1", mid).move(0, 5000)
    top.place("X2", mid).orient(180, mirror=True).move(-300, 0)
    top.pin("c", "m3", Rect(5, 5, 15, 15))
    top.freeze()
    return top, mid, leaf


class BuildingTest(unittest.TestCase):
    def test_a_finished_cell_cant_change(self) -> None:
        cell = Cell("a")
        shape = cell.add("m1", Rect(0, 0, 10, 10), "n")
        self.assertEqual(shape, Shape("m1", Rect(0, 0, 10, 10), "n"))
        instance = cell.place("X1", _leaf())
        self.assertFalse(cell.frozen)
        cell.freeze()
        self.assertTrue(cell.frozen)
        changes = {
            "add": lambda: cell.add("m1", Rect(0, 0, 1, 1)),
            "place": lambda: cell.place("X2", _leaf()),
            "pin": lambda: cell.pin("n", "m1", Rect(0, 0, 1, 1)),
            "move": lambda: instance.move(1, 1),
            "orient": lambda: instance.orient(90),
            "place an instance": lambda: instance.place(left=0),
        }
        for name, change in changes.items():
            with self.subTest(name):
                with self.assertRaisesRegex(
                    CellError, "a is finished and can't change"
                ):
                    change()
        self.assertEqual(len(cell.shapes), 1)
        self.assertEqual(instance.transform, Transform())

    def test_placed_cells_must_be_finished(self) -> None:
        with self.assertRaisesRegex(CellError, "b must be finished before"):
            Cell("a").place("X1", Cell("b"))

    def test_instance_names_are_unique(self) -> None:
        cell = Cell("a")
        cell.place("X1", _leaf())
        with self.assertRaisesRegex(CellError, "a already has an instance X1"):
            cell.place("X1", _leaf("other"))

    def test_an_empty_cell_has_no_bbox(self) -> None:
        with self.assertRaisesRegex(CellError, "e is empty"):
            _ = Cell("e").bbox

    def test_bbox_includes_pins_and_instances(self) -> None:
        cell = Cell("a")
        cell.add("m1", Rect(0, 0, 10, 10), "n")
        cell.pin("n", "m2", Rect(-20, 0, -10, 10))
        self.assertEqual(cell.bbox, Rect(-20, 0, 10, 10))
        # The leaf's box is (-10, -10)-(100, 50).
        cell.place("X1", _leaf()).move(0, 1000)
        self.assertEqual(cell.bbox, Rect(-20, 0, 100, 1050))


class InstanceTest(unittest.TestCase):
    def setUp(self) -> None:
        self.cell = Cell("a")
        # The leaf's box is (-10, -10)-(100, 50).
        self.instance = self.cell.place("X1", _leaf())

    def test_move_adds_up(self) -> None:
        self.instance.move(10, 20).move(-5, 5)
        self.assertEqual(self.instance.transform, Transform(5, 25))
        self.assertEqual(self.instance.bbox, Rect(-5, 15, 105, 75))

    def test_orient_turns_about_the_cells_origin_and_keeps_the_position(self) -> None:
        self.instance.move(1000, 0).orient(90)
        self.assertEqual(self.instance.transform, Transform(1000, 0, 90))
        self.assertEqual(self.instance.bbox, Rect(950, -10, 1010, 100))
        # Orienting again replaces the orientation.
        self.instance.orient(0, mirror=True)
        self.assertEqual(self.instance.transform, Transform(1000, 0, 0, True))
        self.assertEqual(self.instance.bbox, Rect(990, -50, 1100, 10))

    def test_place_moves_the_bbox_edges(self) -> None:
        self.instance.place(left=0, bottom=0)
        self.assertEqual(self.instance.bbox, Rect(0, 0, 110, 60))
        self.instance.place(right=0, top=-100)
        self.assertEqual(self.instance.bbox, Rect(-110, -160, 0, -100))
        # Left and bottom win over right and top.
        self.instance.place(left=5, right=1000, bottom=5, top=1000)
        self.assertEqual(self.instance.bbox, Rect(5, 5, 115, 65))
        self.instance.orient(270).place(left=0, top=0)
        self.assertEqual(self.instance.bbox, Rect(0, -110, 60, 0))

    def test_pins_are_where_the_instance_is(self) -> None:
        self.instance.orient(180).move(500, 500)
        expected = Pin("a", "m1", Rect(480, 450, 500, 500))
        self.assertEqual(self.instance.pins(), [expected])
        self.assertEqual(self.instance.pins("a"), [expected])
        self.assertEqual(self.instance.pins("b"), [])
        self.assertEqual(self.instance.pin("a"), expected)

    def test_pin_needs_exactly_one(self) -> None:
        with self.assertRaisesRegex(CellError, r"X1 \(leaf\) has 0 pins of 'b'"):
            self.instance.pin("b")
        two = Cell("two")
        two.add("m1", Rect(0, 0, 10, 10), "a")
        two.pin("a", "m1", Rect(0, 0, 5, 5))
        two.pin("a", "m1", Rect(5, 5, 10, 10))
        two.freeze()
        with self.assertRaisesRegex(CellError, r"X2 \(two\) has 2 pins of 'a'"):
            self.cell.place("X2", two).pin("a")

    def test_its_fields_are_exactly_of_their_types(self) -> None:
        leaf = _leaf()
        instance = self.instance
        refused: list[tuple[str, Any]] = [
            (
                "an Instance's name must be a str, not _Unprintable",
                lambda: Instance(cast(Any, _Unprintable()), leaf, self.cell),
            ),
            (
                "an Instance's cell must be a Cell, not _Unprintable",
                lambda: Instance("X2", cast(Any, _Unprintable()), self.cell),
            ),
            (
                "an Instance's cell must be a Cell, not _SubCell",
                lambda: Instance("X2", _SubCell("sub"), self.cell),
            ),
            (
                "an Instance's parent must be a Cell, not NoneType",
                lambda: Instance("X2", leaf, cast(Any, None)),
            ),
            (
                "an Instance's name must be a str, not _Unprintable",
                lambda: setattr(instance, "name", _Unprintable()),
            ),
            (
                "an Instance's cell must be a Cell, not _Unprintable",
                lambda: setattr(instance, "cell", _Unprintable()),
            ),
            (
                "an Instance's transform must be a Transform, not _Unprintable",
                lambda: setattr(instance, "transform", _Unprintable()),
            ),
            (
                "net must be a str or None, not int",
                lambda: instance.pins(cast(Any, 1)),
            ),
            (
                "net must be a str, not NoneType",
                lambda: instance.pin(cast(Any, None)),
            ),
            (
                "net must be a str, not _Layer",
                lambda: instance.pin(_Layer("a")),
            ),
        ]
        for words, call in refused:
            with self.subTest(words=words):
                with self.assertRaises(TypeError) as raised:
                    call()
                self.assertEqual(str(raised.exception), words)
        # A str of a subclass is held as its exact str, as a `Shape`'s is.
        instance.name = _Layer("X9")
        self.assertIs(type(instance.name), str)
        self.assertEqual(instance.name, "X9")
        self.assertIs(instance.cell, self.instance.cell)
        self.assertIs(instance.transform, instance.transform)
        self.assertIs(instance._parent, self.cell)

    def test_a_tuple_of_pins_is_read_into_the_cells_pins(self) -> None:
        leaf = Cell("leaf")
        leaf.pins = (Pin("a", "m1", Rect(0, 0, 5, 5)),)
        leaf.freeze()
        instance = self.cell.place("X2", leaf)
        self.assertEqual(instance.pins("a"), [Pin("a", "m1", Rect(0, 0, 5, 5))])

    def test_moves_check_the_parent_before_their_arguments(self) -> None:
        # As the Python's did: the cell that it is placed in first, then the
        # transform's own refusal of an argument.
        self.cell.freeze()
        for move in (
            lambda: self.instance.move(cast(Any, 1.5), 0),
            lambda: self.instance.orient(cast(Any, None)),
            lambda: self.instance.place(left=cast(Any, 1.5)),
        ):
            with self.assertRaisesRegex(CellError, "a is finished and can't change"):
                move()

    def test_moves_refuse_their_arguments_as_the_transform_does(self) -> None:
        instance = self.instance
        # The transform's own words, of the calls that the instance's moves
        # make of it.
        moved, turned, unturned = (
            _refusal(lambda: Transform().moved(cast(Any, 1.5), 0)),
            _refusal(lambda: Transform(0, 0, cast(Any, None))),
            _refusal(lambda: Transform(0, 0, 45)),
        )
        refused: list[tuple[BaseException, Any]] = [
            (moved, lambda: instance.move(cast(Any, 1.5), 0)),
            (moved, lambda: instance.place(left=cast(Any, 0.5))),
            (turned, lambda: instance.orient(cast(Any, None))),
            (unturned, lambda: instance.orient(45)),
        ]
        for error, call in refused:
            with self.subTest(words=str(error)):
                with self.assertRaises(type(error)) as raised:
                    call()
                self.assertEqual(str(raised.exception), str(error))
        self.assertEqual(instance.transform, Transform())
        # A bool is an int, as the transform takes it.
        instance.move(True, 0).place(bottom=5)
        self.assertEqual(instance.transform, Transform(1, 15))

    def test_it_is_its_own_object(self) -> None:
        with self.assertRaises(TypeError):
            type("SubInstance", (cast(Any, Instance),), {})
        with self.assertRaises(AttributeError):
            cast(Any, self.instance).other = 1
        words = (
            "an Instance can't be pickled or copied shallowly: copy it whole with "
            "copy.deepcopy"
        )
        for refused in (
            lambda: pickle.dumps(self.instance),
            lambda: copy.copy(self.instance),
        ):
            with self.assertRaises(TypeError) as raised:
                refused()
            self.assertEqual(str(raised.exception), words)
        with self.assertRaises(TypeError):
            weakref.ref(self.instance)
        same = self.cell.place("X2", self.instance.cell)
        self.assertNotEqual(self.instance, same)
        self.assertEqual(self.instance, self.instance)
        self.assertEqual(hash(self.instance), object.__hash__(self.instance))
        self.assertEqual(Instance.__module__, "ledare.layout.cell")
        self.assertEqual(str(inspect.signature(Instance)), "(name, cell, parent)")

    def test_a_deep_copy_holds_one_copy_of_each_instance(self) -> None:
        cell, instance = self.cell, self.instance
        # Through the cell that places it first, and through itself first.
        for copied, (cell_copy, instance_copy) in (
            ("cell first", copy.deepcopy((cell, instance))),
            ("instance first", copy.deepcopy((instance, cell))[::-1]),
        ):
            with self.subTest(copied):
                assert isinstance(cell_copy, Cell)
                assert isinstance(instance_copy, Instance)
                self.assertIsNot(instance_copy, instance)
                self.assertIs(cell_copy.instances[0], instance_copy)
                self.assertIs(instance_copy._parent, cell_copy)
                self.assertIsNot(instance_copy.cell, instance.cell)
                self.assertEqual(instance_copy.cell.shapes, instance.cell.shapes)
                self.assertIsNot(instance_copy.transform, instance.transform)
                self.assertEqual(instance_copy.transform, instance.transform)
                self.assertEqual(instance_copy.name, "X1")
        # A transform that two instances share is one copy's; a cell that the
        # memo holds, as `Layout._fork` shares its children's, is kept.
        other = cell.place("X2", instance.cell)
        other.transform = instance.transform
        memo: dict[int, object] = {id(instance.cell): instance.cell}
        cell_copy = copy.deepcopy(cell, memo)
        first, second = cell_copy.instances
        self.assertIs(first.transform, second.transform)
        self.assertIs(first.cell, instance.cell)
        self.assertIs(second.cell, instance.cell)

    def test_a_deep_copy_keeps_its_names_value(self) -> None:
        # A str's identity is no one's to keep: the copy's name is the
        # instance's value, not a memo's stand-in for that str.
        name = self.instance.name
        stand_in = "Y1"
        copied, named = copy.deepcopy((self.instance, name), {id(name): stand_in})
        self.assertIs(named, stand_in)
        self.assertEqual(copied.name, "X1")

    def test_what_a_setter_replaces_is_dropped_after(self) -> None:
        # A cell that only the instance held, dropped by its setter, runs a
        # weak reference's callback, which reads the instance.
        read: list[str] = []
        old = _leaf("old")
        instance = self.cell.place("X2", old)
        watched = weakref.ref(old, lambda _: read.append(instance.cell.name))
        del old
        instance.cell = _leaf("new")
        self.assertIsNone(watched())
        self.assertEqual(read, ["new"])

    def test_a_cell_and_its_instances_are_collected(self) -> None:
        # A cell that places an instance, which refers back to it, is a cycle
        # that the collector finds through the instance.
        cell = Cell("cycle")
        cell.place("X1", _leaf())
        collected = weakref.ref(cell)
        del cell
        gc.collect()
        self.assertIsNone(collected())


def _outcome(call: Callable[[], object]) -> tuple[str, object, object]:
    """What `call` gives, or the type and words of what it raises."""
    try:
        return ("value", call(), None)
    except Exception as error:
        return ("error", type(error), str(error))


class ListTest(unittest.TestCase):
    """A cell's lists, each operation that they have done on one and on a
    list of the same items: the same answer or error, in the same words,
    and the same items after, the same objects."""

    def setUp(self) -> None:
        self.items = [Shape("m1", Rect(i, 0, i + 1, 1), f"n{i}") for i in range(5)]

    def _ids(self, value: object) -> object:
        """`value` with each item named by its position among the items, by
        identity, so that a copy of one is told from it."""
        if isinstance(value, (list, Shapes)):
            return ("items", [self._ids(item) for item in value])
        for at, item in enumerate(self.items):
            if value is item:
                return ("item", at)
        if isinstance(value, Shape):
            return ("other", repr(value))
        return value

    def _alike(self, operate: Callable[[Any], object]) -> None:
        cell = Cell("a")
        cell.shapes = list(self.items)
        mine = _outcome(lambda: operate(cell.shapes))
        listed = list(self.items)
        theirs = _outcome(lambda: operate(listed))
        if type(theirs[1]) is list:
            # A new built-in list, as a list's slice and copies are.
            self.assertIs(type(mine[1]), list)
            self.assertIsNot(mine[1], cell.shapes)
        self.assertEqual(
            (mine[0], self._ids(mine[1]), mine[2]),
            (theirs[0], self._ids(theirs[1]), theirs[2]),
        )
        self.assertEqual(self._ids(cell.shapes), self._ids(listed))

    def test_each_operation_is_a_lists(self) -> None:
        items = self.items
        other = Shape("m9", Rect(0, 0, 1, 1))

        def setting(index: object, value: object) -> Callable[[Any], object]:
            return lambda s: s.__setitem__(index, value)

        def deleting(index: object) -> Callable[[Any], object]:
            return lambda s: s.__delitem__(index)

        def appending_while_iterating(s: Any) -> object:
            met = []
            for item in s:
                met.append(item)
                if len(met) == 1:
                    s.append(items[4])
            return met

        def exhausted(s: Any) -> object:
            iterated = iter(s)
            list(iterated)
            s.append(items[0])
            return list(iterated)

        def added(s: Any) -> object:
            s += [items[0], items[1]]
            return None

        def unpacked(s: Any) -> object:
            first, *rest = s
            return [first, *rest[1:]]

        class _Index:
            def __index__(self) -> int:
                return 3

        class _Hinted:
            """Items whose length hint is `hint`, or raises it."""

            def __init__(self, hint: object) -> None:
                self.hint = hint

            def __iter__(self) -> Any:
                return iter(items[:2])

            def __length_hint__(self) -> int:
                if isinstance(self.hint, Exception):
                    raise self.hint
                return cast(int, self.hint)

        operations: dict[str, Callable[[Any], object]] = {
            "len": len,
            "bool": bool,
            "in": lambda s: items[2] in s,
            "in, equal": lambda s: Shape("m1", Rect(2, 0, 3, 1), "n2") in s,
            "not in": lambda s: other in s,
            "== a list": lambda s: s == list(items),
            "== shorter": lambda s: s == items[:4],
            "== another item": lambda s: s == [*items[:4], other],
            "== a tuple": lambda s: s == tuple(items),
            "a list ==": lambda s: list(items) == s,
            "!=": lambda s: s != list(items),
            "repr": repr,
            "[0]": lambda s: s[0],
            "[-1]": lambda s: s[-1],
            "[4]": lambda s: s[4],
            "[5]": lambda s: s[5],
            "[-6]": lambda s: s[-6],
            "[True]": lambda s: s[True],
            "[__index__]": lambda s: s[_Index()],
            "[1.5]": lambda s: s[1.5],
            "[2**70]": lambda s: s[2**70],
            "['a']": lambda s: s["a"],
            "[1:3]": lambda s: s[1:3],
            "[::-1]": lambda s: s[::-1],
            "[::2]": lambda s: s[::2],
            "[3:1]": lambda s: s[3:1],
            "[-2:]": lambda s: s[-2:],
            "[:100]": lambda s: s[:100],
            "[2**70:]": lambda s: s[2**70 :],
            "[::0]": lambda s: s[::0],
            "set [0]": setting(0, items[4]),
            "set [-1]": setting(-1, items[0]),
            "set [5]": setting(5, items[0]),
            "set [1:3], more": setting(slice(1, 3), [items[0]] * 3),
            "set [1:3], fewer": setting(slice(1, 3), [items[0]]),
            "set [1:3], none": setting(slice(1, 3), []),
            "set [5:2], inserted": setting(slice(5, 2), [items[0]]),
            "set [-100:1]": setting(slice(-100, 1), (items[3],)),
            "set [::2]": setting(slice(None, None, 2), [items[4]] * 3),
            "set [::2], too few": setting(slice(None, None, 2), [items[4]]),
            "set [1:2], not iterable": setting(slice(1, 2), 5),
            "set [::2], not iterable": setting(slice(None, None, 2), 5),
            "set [:], itself": lambda s: s.__setitem__(slice(None), s),
            "set [1:2], a generator": lambda s: s.__setitem__(
                slice(1, 2), (i for i in items[3:])
            ),
            "del [0]": deleting(0),
            "del [-1]": deleting(-1),
            "del [5]": deleting(5),
            "del [1:3]": deleting(slice(1, 3)),
            "del [::2]": deleting(slice(None, None, 2)),
            "del [::-2]": deleting(slice(None, None, -2)),
            "del [3:1]": deleting(slice(3, 1)),
            "append": lambda s: s.append(items[1]),
            "extend, a list": lambda s: s.extend([items[0], items[2]]),
            "extend, a generator": lambda s: s.extend(i for i in items[:2]),
            "extend, itself": lambda s: s.extend(s),
            "extend, not iterable": lambda s: s.extend(5),
            "extend, a raising length hint": lambda s: s.extend(
                _Hinted(ValueError("no hint"))
            ),
            "extend, a huge length hint": lambda s: s.extend(_Hinted(sys.maxsize)),
            "+=, a raising length hint": lambda s: s.__iadd__(
                _Hinted(ValueError("no hint"))
            ),
            "set [1:2], a raising length hint": setting(
                slice(1, 2), _Hinted(ValueError("no hint"))
            ),
            "[a Shape]": lambda s: s[other],
            "set [a Shape]": setting(other, items[0]),
            "del [a Shape]": deleting(other),
            "+=": added,
            "remove": lambda s: s.remove(items[3]),
            "remove, equal": lambda s: s.remove(Shape("m1", Rect(3, 0, 4, 1), "n3")),
            "remove, absent": lambda s: s.remove(other),
            "appended while iterated": appending_while_iterating,
            "exhausted": exhausted,
            "sorted": lambda s: sorted(s, key=lambda shape: -shape.rect.x0),
            "unpacked": unpacked,
            "list": list,
            "enumerate": lambda s: [item for _, item in enumerate(s)],
        }
        for name, operate in operations.items():
            with self.subTest(name):
                self._alike(operate)

    def test_each_item_is_exactly_of_its_kind(self) -> None:
        cell = Cell("a")
        cell.shapes = list(self.items)
        shapes = cell.shapes
        refused: list[tuple[str, Callable[[], object]]] = [
            (
                "a Cell's shapes must be Shapes, not str",
                lambda: shapes.append(cast(Any, "x")),
            ),
            (
                "a Cell's shapes must be Shapes, not _Unprintable",
                lambda: shapes.extend([self.items[0], cast(Any, _Unprintable())]),
            ),
            (
                "a Cell's shapes must be Shapes, not int",
                lambda: shapes.__setitem__(0, 1),
            ),
            (
                "a Cell's shapes must be Shapes, not str",
                lambda: shapes.__setitem__(slice(0, 1), ["x"]),
            ),
            (
                "a Cell's pins must be Pins, not Shape",
                lambda: cell.pins.append(cast(Any, self.items[0])),
            ),
            (
                "a Cell's instances must be Instances, not str",
                lambda: cell.instances.append(cast(Any, "X1")),
            ),
            (
                "a Cell's shapes must be a list or a tuple, not _Unprintable",
                lambda: setattr(cell, "shapes", _Unprintable()),
            ),
            (
                "a Cell's shapes must be Shapes, not _Unprintable",
                lambda: setattr(cell, "shapes", [_Unprintable()]),
            ),
            (
                "a Cell's shapes must be a list or a tuple, not generator",
                lambda: setattr(cell, "shapes", (s for s in self.items)),
            ),
            (
                "a Cell's shapes must be a list or a tuple, not Pins",
                lambda: setattr(cell, "shapes", cell.pins),
            ),
            (
                "a Cell's instances must be a list or a tuple, not _Unprintable",
                lambda: setattr(cell, "instances", _Unprintable()),
            ),
            (
                "a Cell's instances must be Instances, not str",
                lambda: setattr(cell, "instances", ["XC"]),
            ),
            (
                "a Cell's pins must be a list or a tuple, not generator",
                lambda: setattr(cell, "pins", (p for p in ())),
            ),
            (
                "a Cell's pins must be Pins, not str",
                lambda: setattr(cell, "pins", ["a"]),
            ),
        ]
        for words, call in refused:
            with self.subTest(words=words):
                with self.assertRaises(TypeError) as raised:
                    call()
                self.assertEqual(str(raised.exception), words)
        # A refusal changes nothing.
        self.assertIs(cell.shapes, shapes)
        self.assertEqual(self._ids(shapes), self._ids(self.items))

    def test_a_list_is_held_as_the_cells_field_was(self) -> None:
        cell = Cell("a")
        named = cell.shapes
        self.assertIs(cell.shapes, named)
        cell.add("m1", Rect(0, 0, 1, 1))
        named.append(self.items[0])
        self.assertEqual(len(cell.shapes), 2)
        self.assertIs(cell.shapes[1], self.items[0])
        self.assertIs(cell.shapes[1], cell.shapes[1])
        # A list assigned is read into a new one: a later change to it isn't
        # the cell's, and a name for the old one keeps the old one.
        given = list(self.items)
        cell.shapes = given
        given.append(self.items[0])
        self.assertEqual(len(cell.shapes), 5)
        self.assertEqual(len(named), 2)
        # A list of the kind is shared, as a list assigned was.
        other = Cell("b")
        other.shapes = cell.shapes
        self.assertIs(other.shapes, cell.shapes)
        # `+=` extends it in place, as a list's did (which ty refuses of a
        # cell's list, as its stub can't give the list back).
        before = cell.shapes
        cast(Any, cell).shapes += [self.items[1]]
        self.assertIs(cell.shapes, before)
        self.assertEqual(len(other.shapes), 6)
        # A finished cell's lists change, as its lists did.
        cell.freeze()
        cell.shapes.append(self.items[2])
        self.assertEqual(len(cell.shapes), 7)

    def test_a_list_has_a_lists_operations_alone(self) -> None:
        shapes = Cell("a").shapes
        for name in (
            "insert",
            "pop",
            "clear",
            "index",
            "count",
            "sort",
            "reverse",
            "copy",
        ):
            with self.subTest(name):
                self.assertFalse(hasattr(shapes, name))
        for refused in (
            lambda: cast(Any, shapes) + [],
            lambda: cast(Any, shapes) * 2,
            lambda: cast(Any, shapes) < [],
        ):
            with self.assertRaises(TypeError):
                refused()
        with self.assertRaisesRegex(TypeError, "^unhashable type: 'Shapes'$"):
            hash(shapes)
        self.assertNotIsInstance(shapes, list)
        self.assertEqual(type(shapes).__module__, "ledare.layout.cell")
        with self.assertRaises(TypeError):
            type("SubShapes", (cast(Any, Shapes),), {})

    def test_a_deep_copy_copies_the_cell_whole(self) -> None:
        leaf = _leaf()
        top = Cell("top")
        top.add("m1", Rect(0, 0, 10, 10), "a")
        instance = top.place("X1", leaf)
        top.pin("a", "m1", Rect(0, 0, 5, 5))
        top.turned = [TurnedDeviceRecord("C1", 90)]
        sharing = Cell("sharing")
        sharing.shapes = top.shapes
        top.freeze()
        copied, sharing_copy = copy.deepcopy((top, sharing))
        assert isinstance(copied, Cell)
        self.assertIs(type(copied), Cell)
        self.assertTrue(copied.frozen)
        self.assertEqual(copied.name, "top")
        self.assertIsNot(copied.shapes, top.shapes)
        self.assertEqual(copied.shapes, top.shapes)
        self.assertIsNot(copied.shapes[0], top.shapes[0])
        self.assertIs(sharing_copy.shapes, copied.shapes)
        self.assertEqual(copied.pins, top.pins)
        self.assertIs(copied.instances[0]._parent, copied)
        self.assertIsNot(copied.instances[0], instance)
        self.assertIsNot(copied.instances[0].cell, leaf)
        self.assertEqual(copied.turned, top.turned)
        self.assertIsNot(copied.turned, top.turned)
        self.assertEqual(copied.fingerprint(), top.fingerprint())

    def test_its_name_is_a_str(self) -> None:
        with self.assertRaises(TypeError) as raised:
            Cell(cast(Any, 1))
        self.assertEqual(str(raised.exception), "a Cell's name must be a str, not int")
        cell = Cell(_Layer("a"))
        self.assertIs(type(cell.name), str)
        with self.assertRaises(TypeError) as raised:
            cell.name = cast(Any, None)
        self.assertEqual(
            str(raised.exception), "a Cell's name must be a str, not NoneType"
        )
        with self.assertRaises(TypeError) as raised:
            cell.place("X1", cast(Any, _Unprintable()))
        self.assertEqual(str(raised.exception), "cell must be a Cell, not _Unprintable")

    def test_an_empty_list_makes_room_as_a_list_does(self) -> None:
        # A list makes room for what a length hint says, a MemoryError where
        # it can't, unless the hint and its length overflow together.
        class _Huge:
            def __iter__(self) -> Any:
                return iter(())

            def __length_hint__(self) -> int:
                return sys.maxsize

        with self.assertRaises(MemoryError):
            [].extend(_Huge())
        shapes = Cell("a").shapes
        with self.assertRaises(MemoryError):
            shapes.extend(cast(Any, _Huge()))
        self.assertEqual(len(shapes), 0)

    def test_a_lists_repr_is_python_text(self) -> None:
        # A lone surrogate, which UTF-8 holds none of, stays as a list's
        # `repr` writes it.
        odd = [Shape("\udcff", Rect(0, 0, 1, 1)), Pin("\udcff", "m1", Rect(0, 0, 1, 1))]
        cell = Cell("a")
        cell.shapes = [cast(Shape, odd[0])]
        cell.pins = [cast(Pin, odd[1])]
        self.assertEqual(repr(cell.shapes), repr([odd[0]]))
        self.assertEqual(repr(cell.pins), repr([odd[1]]))
        self.assertEqual(repr(Cell("b").instances), "[]")

    def test_place_reads_its_name_before_comparing_it(self) -> None:
        class _Comparing(str):
            """A name whose `==` no comparison may call."""

            def __eq__(self, other: object) -> bool:
                raise AssertionError("compared")

            __hash__ = str.__hash__

        cell = Cell("a")
        cell.place("X1", _leaf())
        placed = cell.place(_Comparing("X2"), _leaf())
        self.assertIs(type(placed.name), str)
        with self.assertRaisesRegex(CellError, "^a already has an instance X2$"):
            cell.place(_Comparing("X2"), _leaf())
        with self.assertRaises(TypeError) as raised:
            cell.place(cast(Any, 2), _leaf())
        self.assertEqual(
            str(raised.exception), "an Instance's name must be a str, not int"
        )

    def test_a_subclass_keeps_its_state_in_its_dict(self) -> None:
        with self.assertRaises(TypeError) as raised:
            type("Slotted", (Cell,), {"__slots__": ("extra",)})
        self.assertEqual(
            str(raised.exception),
            "Slotted declares __slots__: a Cell's subclass keeps its state in its "
            "__dict__, which copy.deepcopy copies",
        )
        sub = _SubCell("sub")
        cast(Any, sub).extra = [1]
        copied = copy.deepcopy(sub)
        self.assertIs(type(copied), _SubCell)
        self.assertEqual(cast(Any, copied).extra, [1])
        self.assertIsNot(cast(Any, copied).extra, cast(Any, sub).extra)
        # A subclass's cell places nothing, as an `Instance`'s parent is
        # exactly a `Cell`.
        with self.assertRaises(TypeError) as raised:
            sub.place("X1", _leaf())
        self.assertEqual(
            str(raised.exception), "an Instance's parent must be a Cell, not _SubCell"
        )

    def test_a_cell_is_neither_pickled_nor_copied_shallowly(self) -> None:
        words = (
            "a Cell can't be pickled or copied shallowly: copy it whole with "
            "copy.deepcopy, or carry it as its message (Cell.proto, Cell.library)"
        )
        for refused in (lambda: copy.copy(_leaf()), lambda: pickle.dumps(_leaf())):
            with self.assertRaises(TypeError) as raised:
                refused()
            self.assertEqual(str(raised.exception), words)

    def test_cells_that_place_each_other_have_no_bbox(self) -> None:
        # As the Python's recursion raised.
        a, b = Cell("a"), Cell("b")
        a.freeze()
        b.freeze()
        a.instances.append(Instance("X", b, a))
        b.instances.append(Instance("X", a, b))
        with self.assertRaises(RecursionError):
            _ = a.bbox


class FlatTest(unittest.TestCase):
    def test_shapes_with_their_paths_two_levels_down(self) -> None:
        top, mid, leaf = _hierarchy()
        flat = list(top.flat())
        self.assertEqual(len(flat), 1 + 2 * (1 + 2))
        by_path: dict[str, list[Shape]] = {}
        for path, shape in flat:
            by_path.setdefault(path, []).append(shape)
        self.assertEqual(sorted(by_path), ["", "X1", "X1/X3", "X2", "X2/X3"])
        self.assertEqual(by_path[""], top.shapes)
        x3 = mid.instances[0].transform
        for name in ("X1", "X2"):
            outer = next(i for i in top.instances if i.name == name).transform
            with self.subTest(name):
                self.assertEqual(
                    by_path[name], [s.transformed(outer) for s in mid.shapes]
                )
                self.assertEqual(
                    by_path[f"{name}/X3"],
                    [s.transformed(x3.then(outer)) for s in leaf.shapes],
                )
        # By hand: the leaf's "m1" (0, 0)-(100, 50) turned 90 degrees and
        # moved to (1000, 0) in mid, then moved up 5000 in X1.
        self.assertIn(Shape("m1", Rect(950, 5000, 1000, 5100), "a"), by_path["X1/X3"])

    def test_the_cells_placed_at_every_level(self) -> None:
        leaf = Cell("leaf")
        leaf.add("m1", Rect(0, 0, 100, 100), "a")
        leaf.freeze()
        middle = Cell("middle")
        middle.place("X3", leaf)
        middle.freeze()
        top = Cell("top")
        top.place("X1", middle)
        top.place("X2", leaf)
        top.freeze()
        self.assertEqual(
            [(path, cell.name) for path, cell in top.walk()],
            [("", "top"), ("X1", "middle"), ("X1/X3", "leaf"), ("X2", "leaf")],
        )

    def test_external_cells_have_no_known_shapes(self) -> None:
        top = Cell("top")
        top.add("m1", Rect(0, 0, 10, 10), "a")
        top.place(
            "X1", Cell.from_gds("ext", b"gds", [Pin("p", "m1", Rect(0, 0, 1, 1))])
        )
        self.assertEqual([path for path, _ in top.flat()], [""])


class ProtoTest(unittest.TestCase):
    def test_cell_as_data(self) -> None:
        top, _, _ = _hierarchy()
        proto = top.proto()
        self.assertEqual(proto.name, "top")
        geometry = proto.geometry
        self.assertEqual(
            list(geometry.shapes),
            [cell_pb2.Shape(layer="m3", net="c", rect=Rect(5, 5, 15, 15).proto())],
        )
        self.assertEqual(
            list(geometry.placements),
            [
                cell_pb2.Placement(name="X1", cell="mid", x=0, y=5000),
                cell_pb2.Placement(
                    name="X2", cell="mid", x=-300, y=0, rotation=180, mirror=True
                ),
            ],
        )
        self.assertEqual(
            list(geometry.pins),
            [cell_pb2.Pin(net="c", layer="m3", rect=Rect(5, 5, 15, 15).proto())],
        )

    def test_an_empty_cell_has_geometry(self) -> None:
        self.assertTrue(Cell("e").proto().HasField("geometry"))

    def test_dummies_as_data(self) -> None:
        """A cell reports the dummy transistors that its shapes draw,
        which its library keeps and gives back, and which its fingerprint
        counts; only a MOSFET can be one."""
        self.assertFalse(_leaf("plain").proto().geometry.dummies)
        cell = Cell("row")
        cell.add("m1", Rect(0, 0, 10, 10), "y")
        dummy = circuit_pb2.Device(
            name="dummy1",
            mosfet=circuit_pb2.Mosfet(d="y", g="vss", s="y", b="vss", fingers=2),
        )
        cell.dummy(dummy)
        with self.assertRaisesRegex(CellError, "dummy r1 of row is not a MOSFET"):
            cell.dummy(circuit_pb2.Device(name="r1"))
        cell.freeze()
        with self.assertRaisesRegex(CellError, "row is finished"):
            cell.dummy(dummy)
        self.assertEqual(list(cell.proto().geometry.dummies), [dummy])
        made = from_library(cell.library("sky130A"))
        self.assertEqual(made.dummies, [dummy])
        self.assertEqual(made.fingerprint(), cell.fingerprint())
        undummied = Cell("row")
        undummied.add("m1", Rect(0, 0, 10, 10), "y")
        undummied.freeze()
        self.assertNotEqual(undummied.fingerprint(), cell.fingerprint())

    def test_external_cell_as_data(self) -> None:
        pin = Pin("p", "m2", Rect(0, 0, 10, 10))
        proto = Cell.from_gds("ext", b"\x00\x02", [pin]).proto()
        self.assertEqual(proto.WhichOneof("body"), "external_gds")
        self.assertEqual(proto.external_gds.gds, b"\x00\x02")
        self.assertEqual(proto.external_gds.cell, "ext")
        self.assertEqual(
            list(proto.external_gds.pins),
            [cell_pb2.Pin(net="p", layer="m2", rect=pin.rect.proto())],
        )

    def test_library_has_every_cell_once_sorted(self) -> None:
        top, _, _ = _hierarchy()
        library = top.library("sky130A")
        self.assertEqual([c.name for c in library.cells], ["leaf", "mid", "top"])
        self.assertEqual(library.top, "top")
        self.assertEqual(library.pdk, "sky130A")

    def test_from_library_round_trip(self) -> None:
        top, _, _ = _hierarchy()
        external = Cell.from_gds("ext", b"gds", [Pin("p", "m1", Rect(0, 0, 4, 4))])
        outer = Cell("outer")
        outer.place("X1", top).orient(270).move(7, 9)
        outer.place("X2", external).move(-1000, 0)
        outer.freeze()
        library = outer.library("gf180mcuD")
        made = from_library(library)
        self.assertEqual(made.library("gf180mcuD"), library)
        self.assertTrue(made.frozen)
        # The cells are rebuilt once each, and are equal to the originals.
        x1 = made.instances[0]
        self.assertEqual(x1.transform, Transform(7, 9, 270))
        self.assertIs(x1.cell.instances[0].cell, x1.cell.instances[1].cell)
        self.assertEqual(x1.cell.fingerprint(), top.fingerprint())
        self.assertEqual(sorted(made.cells()), ["ext", "leaf", "mid", "outer", "top"])
        self.assertEqual(list(made.flat()), list(outer.flat()))
        ext = made.instances[1].cell
        self.assertEqual(ext.external, (b"gds", "ext"))
        self.assertEqual(ext.pins, external.pins)
        self.assertTrue(ext.frozen)

    def test_g13s_records_round_trip(self) -> None:
        """What G13 records in a cell: its statements, the rows' (the
        `least_spaces` that keep the rows at the least), its added strips,
        its check's findings, its width pass's outcomes and its end pads'."""
        line = Shape("m3", Rect(0, 0, 280, 2000), "clk")
        cut = Shape("via2", Rect(10, 10, 270, 270), "clk")
        cell = Cell("relaxed")
        cell.add(line.layer, line.rect, line.net, cell_pb2.Shape.GENERATED)
        cell.add("m3", Rect(280, 0, 310, 2000), "clk", relaxed_strip=True)
        cell.least_widths = [RelaxationStatement(("clk",), ("m3",), "measured")]
        cell.no_end_pads = [
            RelaxationStatement((), ("m2", "m3"), "coupling"),
            RelaxationStatement(("clk",), ("m3",), "facing ends", ("va", "vb")),
        ]
        cell.least_rows = [RelaxationStatement((), ("diff",), "pinned columns")]
        cell.gaps_alike = [
            GapsAlikeStatement((("a", "b", 600), ("c", "d", 600)), "images")
        ]
        cell.g13_lines = [G13Line(line, 310, 280, "outcome", "its mirror image")]
        cell.g13_outcomes = [G13Outcome(line, "a facing line wants the room")]
        cell.end_pad_outcomes = [
            EndPadOutcome(cut, "m2", False, "same-net notch spacing"),
            EndPadOutcome(cut, "m3", False, "", "coupling"),
        ]
        cell.freeze()
        made = from_library(cell.library("gf180mcuD"))
        self.assertEqual(made.shapes, cell.shapes)
        self.assertTrue(made.shapes[1].relaxed_strip)
        for field in (
            "least_widths",
            "no_end_pads",
            "least_rows",
            "gaps_alike",
            "g13_lines",
            "g13_outcomes",
            "end_pad_outcomes",
        ):
            with self.subTest(field=field):
                self.assertEqual(getattr(made, field), getattr(cell, field))
        self.assertEqual(made.library("gf180mcuD"), cell.library("gf180mcuD"))

    def test_abutting_edges_round_trip(self) -> None:
        """A cell records the edges where it abuts, each once and in the
        order top, bottom, left, right, and its library gives them back;
        a cell that abuts nowhere records none."""
        self.assertFalse(_leaf("plain").proto().geometry.abutting)
        cell = Cell("abutting")
        cell.add("m1", Rect(0, 0, 10, 10), "y")
        cell.abutting = frozenset({"right", "top"})
        cell.freeze()
        self.assertEqual(
            list(cell.proto().geometry.abutting),
            [circuit_pb2.Port.TOP, circuit_pb2.Port.RIGHT],
        )
        made = from_library(cell.library("sky130A"))
        self.assertEqual(made.abutting, {"top", "right"})
        self.assertEqual(made.library("sky130A"), cell.library("sky130A"))

    def test_an_unspecified_abutting_edge_is_refused(self) -> None:
        library = _leaf("leaf").library("sky130A")
        library.cells[0].geometry.abutting.append(circuit_pb2.Port.EDGE_UNSPECIFIED)
        with self.assertRaisesRegex(CellError, "leaf records that it abuts at no"):
            from_library(library)

    def test_from_library_needs_every_cell(self) -> None:
        top, _, _ = _hierarchy()
        library = top.library("sky130A")
        del library.cells[0]  # leaf
        with self.assertRaisesRegex(CellError, "the library has no cell leaf"):
            from_library(library)


class FingerprintTest(unittest.TestCase):
    def _cell(self, shapes: list[tuple[str, Rect, str]], child: Cell) -> Cell:
        cell = Cell("parent")
        for layer, rect, net in shapes:
            cell.add(layer, rect, net)
        cell.place("X1", child)
        cell.freeze()
        return cell

    def test_independent_of_the_order_of_shapes(self) -> None:
        shapes = [
            ("m1", Rect(0, 0, 10, 10), "a"),
            ("m2", Rect(0, 0, 10, 10), "a"),
            ("m1", Rect(20, 0, 30, 10), "b"),
        ]
        child = _leaf()
        self.assertEqual(
            self._cell(shapes, child).fingerprint(),
            self._cell(shapes[::-1], child).fingerprint(),
        )

    def test_depends_on_the_shapes_and_placements(self) -> None:
        shapes = [("m1", Rect(0, 0, 10, 10), "a")]
        child = _leaf()
        reference = self._cell(shapes, child).fingerprint()
        changed = [
            [("m1", Rect(0, 0, 10, 10), "b")],
            [("m2", Rect(0, 0, 10, 10), "a")],
            [("m1", Rect(0, 0, 10, 11), "a")],
        ]
        for other in changed:
            with self.subTest(other=other):
                self.assertNotEqual(self._cell(other, child).fingerprint(), reference)
        moved = Cell("parent")
        moved.add("m1", Rect(0, 0, 10, 10), "a")
        moved.place("X1", child).move(0, 5)
        self.assertNotEqual(moved.fingerprint(), reference)

    def test_source_does_not_change_cell_identity(self) -> None:
        first = Cell("same")
        first.add("m1", Rect(0, 0, 10, 10), "a", cell_pb2.Shape.BLOCK)
        second = Cell("same")
        second.add("m1", Rect(0, 0, 10, 10), "a", cell_pb2.Shape.GENERATED)
        self.assertEqual(first.fingerprint(), second.fingerprint())
        first.freeze()
        second.freeze()

        for children in ((first, second), (second, first)):
            top = Cell("top")
            top.place("X1", children[0])
            top.place("X2", children[1])
            top.freeze()
            self.assertEqual(set(top.cells()), {"top", "same"})
            leaf = next(
                cell for cell in top.library("test").cells if cell.name == "same"
            )
            self.assertEqual(leaf.geometry.shapes[0].source, cell_pb2.Shape.BLOCK)

    def test_library_reads_each_cell_once_however_it_is_placed(self) -> None:
        """Fifteen levels, each placing the one below twice: 16 cells and
        65,535 paths, each cell's shapes read for their sources once, and
        once encoded, not once a path."""
        cell = _leaf()
        for level in range(15):
            parent = Cell(f"level{level}")
            parent.place("X1", cell)
            parent.place("X2", cell)
            parent.freeze()
            cell = parent
        made = 0
        proto = Cell.proto

        def counted(self: Cell) -> cell_pb2.Cell:
            nonlocal made
            made += 1
            return proto(self)

        with unittest.mock.patch.object(Cell, "proto", counted):
            library = cell.library("test")
        self.assertEqual(len(library.cells), 16)
        self.assertEqual(made, 2 * 16)

    def test_depends_on_the_cells_placed(self) -> None:
        """Cells of one name with different shapes: the parents differ too,
        although their own data is the same."""
        shapes = [("m1", Rect(0, 0, 10, 10), "a")]
        narrow = self._cell(shapes, _leaf(width=100))
        wide = self._cell(shapes, _leaf(width=200))
        self.assertEqual(narrow.proto(), wide.proto())
        self.assertNotEqual(narrow.fingerprint(), wide.fingerprint())
        self.assertEqual(
            narrow.fingerprint(), self._cell(shapes, _leaf(width=100)).fingerprint()
        )


class CellsTest(unittest.TestCase):
    def test_equal_cells_of_one_name_are_one(self) -> None:
        top = Cell("top")
        first = top.place("X1", _leaf()).cell
        top.place("X2", _leaf())
        top.freeze()
        cells = top.cells()
        self.assertEqual(sorted(cells), ["leaf", "top"])
        self.assertIs(cells["leaf"], first)

    def test_different_cells_of_one_name_are_an_error(self) -> None:
        top = Cell("top")
        top.place("X1", _leaf(width=100))
        top.place("X2", _leaf(width=200))
        top.freeze()
        with self.assertRaisesRegex(CellError, "two different cells are named leaf"):
            top.cells()
        with self.assertRaisesRegex(CellError, "two different cells are named leaf"):
            top.library("sky130A")

    def test_cells_of_one_name_that_abut_differently_are_an_error(self) -> None:
        """A parent reads where a child abuts in its library, so two cells
        of one name and drawing that abut at different edges (at its top
        and nowhere, or at its top and at its bottom) are two cells,
        whichever the parent places first."""

        def leaf(abutting: frozenset[Edge]) -> Cell:
            cell = Cell("leaf")
            cell.add("m1", Rect(0, 0, 100, 50), "a")
            cell.abutting = abutting
            cell.freeze()
            return cell

        nowhere: frozenset[Edge] = frozenset()
        at_top: frozenset[Edge] = frozenset({"top"})
        at_bottom: frozenset[Edge] = frozenset({"bottom"})
        for first, second in (
            (nowhere, at_top),
            (at_top, nowhere),
            (at_top, at_bottom),
            (at_bottom, at_top),
        ):
            with self.subTest(first=sorted(first), second=sorted(second)):
                top = Cell("top")
                top.place("X1", leaf(first))
                top.place("X2", leaf(second))
                top.freeze()
                with self.assertRaisesRegex(
                    CellError, "two different cells are named leaf"
                ):
                    top.cells()
        self.assertEqual(leaf(at_top).fingerprint(), leaf(at_top).fingerprint())

    def test_cells_of_one_name_filled_differently_are_an_error(self) -> None:
        """Fill reads a placed cell's open layers and whether it is drawn
        top to bottom in its library, so two cells of one name and drawing
        that differ in either are two cells, whichever the parent places
        first; the reasons for leaving layers open aren't fill's, and two
        cells that differ only in them are one."""

        def leaf(
            open_layers: tuple[OpenLayersStatement, ...] = (),
            top_to_bottom: bool = False,
        ) -> Cell:
            cell = Cell("leaf")
            cell.add("m1", Rect(0, 0, 100, 50), "a")
            cell.open_layers = list(open_layers)
            cell.top_to_bottom = top_to_bottom
            cell.freeze()
            return cell

        m3 = OpenLayersStatement(("m3",), "a parent routes over it")
        m4 = OpenLayersStatement(("m4",), "a parent routes over it")
        pairs = {
            "open layers": (leaf(), leaf((m3,))),
            "other open layers": (leaf((m3,)), leaf((m4,))),
            "top to bottom": (leaf(), leaf(top_to_bottom=True)),
        }
        for what, (one, other) in pairs.items():
            for first, second in ((one, other), (other, one)):
                with self.subTest(what, first=first is one):
                    top = Cell("top")
                    top.place("X1", first)
                    top.place("X2", second)
                    top.freeze()
                    with self.assertRaisesRegex(
                        CellError, "two different cells are named leaf"
                    ):
                        top.cells()
        reworded = OpenLayersStatement(("m3",), "the strap's room")
        self.assertEqual(leaf((m3,)).fingerprint(), leaf((reworded,)).fingerprint())
        # A layer that two statements leave open is open once.
        self.assertEqual(leaf((m3,)).fingerprint(), leaf((m3, reworded)).fingerprint())
        self.assertEqual(
            leaf((m3, m4)).fingerprint(),
            leaf((OpenLayersStatement(("m4", "m3"), "both"),)).fingerprint(),
        )

    def test_cells_of_one_name_that_turn_devices_differently_are_an_error(
        self,
    ) -> None:
        """LVS's reference and the flat extraction read a placed cell's
        turned devices in its library, so two cells of one name and drawing
        that differ only in them, a device turned or not, turned the other
        way, or another of its units turned, are two cells, whichever the
        parent places first; two that record the same are one."""
        plates = (Rect(0, 0, 8000, 5000), Rect(0, 6000, 8000, 11000))

        def leaf(*records: TurnedDeviceRecord) -> Cell:
            cell = Cell("leaf")
            for plate in plates:
                cell.add("capm", plate, "a")
            cell.turned = list(records)
            cell.freeze()
            return cell

        c1 = TurnedDeviceRecord("C1", 90, False, plates)
        pairs = {
            "turned or not": (leaf(), leaf(c1)),
            "the other way": (
                leaf(c1),
                leaf(TurnedDeviceRecord("C1", 270, False, plates)),
            ),
            "mirrored": (leaf(c1), leaf(TurnedDeviceRecord("C1", 90, True, plates))),
            "another unit": (
                leaf(TurnedDeviceRecord("C1", 90, False, plates[:1])),
                leaf(TurnedDeviceRecord("C1", 90, False, plates[1:])),
            ),
        }
        for what, (one, other) in pairs.items():
            for first, second in ((one, other), (other, one)):
                with self.subTest(what, first=first is one):
                    top = Cell("top")
                    top.place("X1", first)
                    top.place("X2", second)
                    top.freeze()
                    with self.assertRaisesRegex(
                        CellError, "two different cells are named leaf"
                    ):
                        top.cells()
        self.assertEqual(leaf(c1).fingerprint(), leaf(c1).fingerprint())

    def test_a_parent_composes_a_reloaded_leafs_turn(self) -> None:
        """A leaf that turns its capacitor C1 a quarter, read back from its
        library, keeps its record whole; a parent that places it turned
        another quarter stands C1 upright, its own turn and the placement's
        composed, and C2, which the leaf doesn't turn, turned, which the
        parent's library says to the extraction (`turned.standing`) and its
        reference, which compares the leaf in its own frame, doesn't."""
        pdk = pdk_lib.load("gf180mcuD").descriptor
        plate = pdk.layout.capacitors[0].plate
        c1, c2 = Rect(0, 0, 8000, 5000), Rect(10_000, 0, 15_000, 8000)
        leaf = Cell("leaf")
        leaf.add(plate, c1, "a")
        leaf.add(plate, c2, "a")
        record = TurnedDeviceRecord("C1", 90, True, (c1,))
        leaf.turned = [record]
        leaf.freeze()
        reloaded = from_library(leaf.library("gf180mcuD"))
        self.assertEqual(reloaded.turned, [record])
        self.assertEqual(reloaded.fingerprint(), leaf.fingerprint())
        parent = Cell("parent")
        parent.place("X1", reloaded).orient(90).move(1000, 0)
        parent.freeze()
        library = parent.library("gf180mcuD")
        self.assertEqual(turned.by_module(library), {"leaf": {"C1"}})
        # C2 turned (x, y) to (-y, x), then moved 1 um along x.
        self.assertEqual(turned.standing(library, pdk), [(-7000, 10_000, 1000, 15_000)])
        self.assertEqual(
            turned.standing(leaf.library("gf180mcuD"), pdk), [(0, 0, 8000, 5000)]
        )

    def test_different_cells_of_one_name_deeper_down(self) -> None:
        mid = Cell("mid")
        mid.place("X1", _leaf(width=100))
        mid.freeze()
        top = Cell("top")
        top.place("X1", mid)
        top.place("X2", _leaf(width=200))
        top.freeze()
        with self.assertRaisesRegex(CellError, "two different cells are named leaf"):
            top.cells()


if __name__ == "__main__":
    unittest.main()
