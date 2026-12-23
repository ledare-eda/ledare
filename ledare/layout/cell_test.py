# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests building cells, their hierarchy, and their data form."""

from __future__ import annotations

import copy
import gc
import hashlib
import importlib
import inspect
import pickle
import random
import sys
import threading
import tracemalloc
import unittest
import weakref
from collections.abc import Callable, Iterator
from typing import Any, cast
from unittest import mock

from google.protobuf import descriptor, descriptor_pb2, descriptor_pool, message_factory

from ledare.circuit import circuit_pb2
from ledare.layout import cell as cell_module
from ledare.layout import cell_pb2, turned
from ledare.layout.cell import (
    Cell,
    CellError,
    DeviceRectRecord,
    Edge,
    EndPadOutcome,
    FillStripRecord,
    G13Line,
    G13Outcome,
    GapsAlikeStatement,
    Instance,
    Pin,
    RelaxationStatement,
    Shape,
    Shapes,
    TurnedDeviceRecord,
    from_library,
)
from ledare.layout.geometry import Rect, Transform
from ledare.pdk import testing as pdk_testing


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

    def test_a_name_is_refused_as_any_of_the_instances_then_held_refused_it(
        self,
    ) -> None:
        # `place` refuses a name where `any(instance.name == name for
        # instance in self.instances)` holds, by an index of the list's
        # names that every change of the list or of an instance's name
        # makes stale: seeded changes of every kind, each place held to
        # that `any`, of the list as it stands, in the same words.
        rng = random.Random(97)
        names = ["X1", "X2", "", "a/b", "\udc80", "é"]
        leaf = _leaf()
        cells = [Cell("a"), Cell("b")]
        refused = placed = 0
        for _ in range(4000):
            cell = rng.choice(cells)
            other = rng.choice(cells)
            change = rng.random()
            listed = list(cell.instances)
            if change < 0.4:
                name = rng.choice(names)
                held = any(instance.name == name for instance in cell.instances)
                if held:
                    with self.assertRaises(CellError) as raised:
                        cell.place(name, leaf)
                    self.assertEqual(
                        str(raised.exception),
                        f"{cell.name} already has an instance {name}",
                    )
                    refused += 1
                else:
                    cell.place(name, leaf)
                    placed += 1
            elif change < 0.5 and listed:
                rng.choice(listed).name = rng.choice(names)
            elif change < 0.6 and listed:
                cell.instances.remove(rng.choice(listed))
            elif change < 0.65:
                other.instances.append(Instance(rng.choice(names), leaf, other))
            elif change < 0.7 and listed:
                del cell.instances[rng.randrange(len(listed)) :]
            elif change < 0.75 and listed:
                cell.instances[rng.randrange(len(listed))] = Instance(
                    rng.choice(names), leaf, cell
                )
            elif change < 0.8:
                cell.instances.extend(list(other.instances))
            elif change < 0.85:
                # Two cells of one list, which either changes.
                cell.instances = other.instances
            elif change < 0.9:
                cell.instances = []
            elif change < 0.95:
                cells[cells.index(cell)] = copy.deepcopy(cell)
            elif listed:
                cell.instances += [rng.choice(listed)]
        self.assertGreater(refused, 200)
        self.assertGreater(placed, 200)

    def test_placing_many_instances_reads_each_name_once(self) -> None:
        # 20,000 instances placed one by one: the first place's scan, of no
        # instance, leaves the list's index, which each place keeps, so that
        # none reads a name, where the Python read every instance before
        # each, 199,990,000 reads. A refusal reads as the Python's did, to
        # the first of the name; a rename makes the index stale, and the
        # next place's scan reads every name once, as the Python's did, and
        # leaves them as the index.
        from ledare.layout import _core

        leaf = _leaf()
        cell = Cell("wide")
        before = _core.indexed_names()
        for at in range(20_000):
            cell.place(f"X{at}", leaf)
        self.assertEqual(_core.indexed_names() - before, 0)
        before = _core.indexed_names()
        with self.assertRaisesRegex(CellError, "^wide already has an instance X7$"):
            cell.place("X7", leaf)
        self.assertEqual(_core.indexed_names() - before, 8)
        cell.instances[7].name = "Y7"
        before = _core.indexed_names()
        cell.place("X7", leaf)
        cell.place("X20000", leaf)
        self.assertEqual(_core.indexed_names() - before, 20_000)

    def _base_reads(self, cell: Cell, name: str) -> int:
        """How many names the Python's scan read to place `name` in `cell`:
        each instance's in their order, to the first of the name."""
        for at, instance in enumerate(cell.instances):
            if instance.name == name:
                return at + 1
        return len(cell.instances)

    def test_a_refusal_after_a_rename_reads_no_more_than_the_pythons(self) -> None:
        # 1,000 renames of a sibling, each followed by a refusal of the
        # second sibling's name: each reads the first two instances alone,
        # as the Python's scan did, where making the index anew read every
        # name, and converts none of the names that it read to the index's
        # bytes, the first's long name included. A place of a new name after
        # the last rename reads every name and converts each once.
        from ledare.layout import _core

        leaf = _leaf()
        cell = Cell("renamed")
        cell.place("L" * 65_536, leaf)
        for at in range(1, 2_000):
            cell.place(f"X{at}", leaf)
        base = 0
        before = _core.indexed_names()
        converted = _core.converted_names()
        for at in range(1_000):
            cell.instances[-1].name = f"Z{at}"
            base += self._base_reads(cell, "X1")
            with self.assertRaisesRegex(
                CellError, "^renamed already has an instance X1$"
            ):
                cell.place("X1", leaf)
        read = _core.indexed_names() - before
        self.assertEqual(base, 2_000)
        self.assertLessEqual(read, base)
        self.assertEqual(_core.converted_names() - converted, 0)
        cell.place("Y", leaf)
        self.assertEqual(_core.converted_names() - converted, 2_000)

    def test_places_between_changes_of_the_list_read_no_more_than_the_pythons(
        self,
    ) -> None:
        # Each place after a change of the list: its scan reads every name,
        # as the Python's did, and leaves them as the index, which the
        # change drops again, so that the places read what the Python's did
        # and no more.
        from ledare.layout import _core

        leaf = _leaf()
        cell = Cell("changed")
        base = 0
        before = _core.indexed_names()
        for at in range(500):
            cell.instances.append(Instance(f"A{at}", leaf, cell))
            base += self._base_reads(cell, f"P{at}")
            cell.place(f"P{at}", leaf)
        read = _core.indexed_names() - before
        self.assertEqual(base, sum(2 * at + 1 for at in range(500)))
        self.assertLessEqual(read, base)

    def test_a_list_that_changes_holds_no_index(self) -> None:
        # The index of a list's names is dropped with any change of its
        # items, so that a list emptied holds none of the names that it had.
        from ledare.layout import _core

        leaf = _leaf()
        cell = Cell("held")
        for at in range(256):
            cell.place(f"X{at}", leaf)
        self.assertEqual(_core.indexed_held(cell.instances), 256)
        del cell.instances[:]
        self.assertIsNone(_core.indexed_held(cell.instances))
        cell.place("Y", leaf)
        self.assertEqual(_core.indexed_held(cell.instances), 1)
        cell.instances.append(Instance("Z", leaf, cell))
        self.assertIsNone(_core.indexed_held(cell.instances))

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


def _reference_flat(cell: Cell) -> Iterator[tuple[str, Shape]]:
    """cell.py's `flat`, as its Python walked: a generator for each level,
    each shape moved at each level by `Shape.transformed`."""
    for shape in cell.shapes:
        yield "", shape
    for instance in cell.instances:
        for path, shape in _reference_flat(instance.cell):
            yield (
                f"{instance.name}/{path}" if path else instance.name,
                shape.transformed(instance.transform),
            )


def _reference_walk(cell: Cell, path: str = "") -> Iterator[tuple[str, Cell]]:
    """cell.py's `walk`, as its Python walked."""
    yield path, cell
    for instance in cell.instances:
        yield from _reference_walk(
            instance.cell, f"{path}/{instance.name}" if path else instance.name
        )


def _outcomes(items: Iterator[object], limit: int = 10_000) -> list[object]:
    """What an iterator gives, item by item, up to `limit` items: each item,
    or the type and words of what it raised, after which it is asked once
    more, as a generator then gives nothing."""
    found: list[object] = []
    for _ in range(limit):
        try:
            found.append(next(items))
        except StopIteration:
            found.append("stop")
            return found
        except Exception as error:  # noqa: BLE001
            found.append((type(error).__name__, str(error)))
            found.append(_outcome_of(lambda: next(items)))
            return found
    return found


def _chain(
    depth: int,
    transform: Callable[[int], Transform] | None = None,
    name: str = "X",
    shapes: bool = True,
) -> Cell:
    """`depth` cells, each placing the one below it as `name`, moved by
    `transform` of its level, if given; each of one shape, or, unless
    `shapes`, the bottom alone."""
    cell = Cell("c0")
    cell.add("m1", Rect(0, 0, 1, 1), "n")
    cell.freeze()
    for level in range(1, depth):
        parent = Cell(f"c{level}")
        if shapes:
            parent.add("m1", Rect(0, 0, 1, 1), "n")
        instance = parent.place(name, cell)
        if transform is not None:
            instance.transform = transform(level)
        parent.freeze()
        cell = parent
    return cell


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

    def test_random_hierarchies_are_flat_as_the_python_walked_them(self) -> None:
        rng = random.Random(1210)
        for case in range(60):
            with self.subTest(case=case):
                leaves = [_random_cell(rng, f"leaf{i}", []) for i in range(3)]
                middle = _random_cell(rng, "middle", [leaves[1], leaves[0], leaves[1]])
                top = _random_cell(rng, "top", [leaves[0], middle, leaves[2], middle])
                found = list(top.flat())
                self.assertEqual(found, list(_reference_flat(top)))
                # The top's own shapes are themselves, as the Python gave them.
                own = len(top.shapes)
                for (_, shape), drawn in zip(found[:own], top.shapes, strict=True):
                    self.assertIs(shape, drawn)
                self.assertEqual(
                    [(path, id(cell)) for path, cell in top.walk()],
                    [(path, id(cell)) for path, cell in _reference_walk(top)],
                )
                self.assertEqual(
                    [(path, id(cell)) for path, cell in top.walk("P")],
                    [(path, id(cell)) for path, cell in _reference_walk(top, "P")],
                )

    def test_names_of_nothing_are_left_out_as_the_python_left_them_out(self) -> None:
        # Empty instances' names at the bottom, in the middle and at the top:
        # the Python's flat joined from the bottom up and its walk from the
        # top down, and so leave different ones out.
        for names in (["", "b"], ["a", ""], ["a", "", "b"], ["", ""], ["", "", "c"]):
            with self.subTest(names=names):
                cell = Cell("c0")
                cell.add("m1", Rect(0, 0, 1, 1), "n")
                cell.freeze()
                for level, name in enumerate(reversed(names), start=1):
                    parent = Cell(f"c{level}")
                    parent.add("m1", Rect(0, 0, 1, 1), "n")
                    parent.place(name, cell)
                    parent.freeze()
                    cell = parent
                self.assertEqual(list(cell.flat()), list(_reference_flat(cell)))
                self.assertEqual(
                    [path for path, _ in cell.walk()],
                    [path for path, _ in _reference_walk(cell)],
                )

    def test_a_shape_past_64_bits_on_its_way_up_is_refused_where_it_was(self) -> None:
        # The bottom cell's first shape fits at every level; its second
        # passes 64 bits in the cell between, though the top would hold it:
        # the walk gives the first, then raises the Python's OverflowError,
        # then gives nothing, its third shape never met.
        bottom = Cell("bottom")
        bottom.add("m1", Rect(0, 0, 1, 1), "n")
        bottom.add("m1", Rect(0, 0, 20, 1), "n")
        bottom.add("m1", Rect(-20, 0, 1, 1), "n")
        bottom.freeze()
        middle = Cell("middle")
        middle.place("X", bottom).transform = Transform(2**63 - 11, 0)
        middle.freeze()
        top = Cell("top")
        top.place("Y", middle).transform = Transform(-(2**63 - 11), 0)
        top.freeze()
        found = _outcomes(top.flat())
        self.assertEqual(found, _outcomes(_reference_flat(top)))
        self.assertEqual(cast(tuple[str, str], found[1])[0], "OverflowError")

    def test_cells_that_place_each_other_are_a_recursion_error(self) -> None:
        a, b = Cell("a"), Cell("b")
        a.add("m1", Rect(0, 0, 1, 1), "n")
        a.freeze()
        b.freeze()
        a.instances.append(Instance("X", b, a))
        b.instances.append(Instance("Y", a, b))
        # The walk meets `a` again on its own path where the Python's
        # recursion went on to the interpreter's depth: the items before it
        # are the Python's first ones.
        for walked, reference in (
            (a.flat(), _reference_flat(a)),
            (a.walk(), _reference_walk(a)),
        ):
            found = _outcomes(walked)
            self.assertEqual(
                found[-2:],
                [
                    ("RecursionError", "maximum recursion depth exceeded"),
                    ("StopIteration", ""),
                ],
            )
            given = found[:-2]
            self.assertTrue(given)
            self.assertEqual(given, [next(reference) for _ in given])

    def test_a_list_is_read_as_it_stands_when_the_walk_reaches_it(self) -> None:
        # A shape added to the list that the walk reads is met, as the
        # Python's loop over it met it; one added to a list that it is done
        # with isn't.
        leaf = Cell("leaf")
        leaf.add("m1", Rect(0, 0, 1, 1), "n")
        leaf.freeze()
        top = Cell("top")
        top.add("m1", Rect(5, 0, 6, 1), "n")
        top.place("X", leaf)
        walks = [top.flat(), _reference_flat(top)]
        firsts = [next(walk) for walk in walks]
        top.add("m1", Rect(7, 0, 8, 1), "n")
        seconds = [next(walk) for walk in walks]
        thirds = [next(walk) for walk in walks]
        top.add("m1", Rect(9, 0, 10, 1), "n")
        self.assertEqual(firsts[0], firsts[1])
        self.assertEqual(seconds[0], seconds[1])
        self.assertEqual(seconds[0][1].rect, Rect(7, 0, 8, 1))
        self.assertEqual(thirds[0], thirds[1])
        self.assertEqual([list(walk) for walk in walks], [[], []])

    def test_a_wide_and_a_deep_hierarchy_are_walked_within_a_small_stack(self) -> None:
        # 20,000 instances of one cell, and a chain 3,000 deep, past the
        # Python's own depth, walked by a thread of a 128 KiB stack. The
        # count test of their reads is the crate's (`cell_flat`).
        leaf = Cell("leaf")
        leaf.add("m1", Rect(0, 0, 1, 1), "n")
        leaf.freeze()
        wide = Cell("wide")
        for at in range(20_000):
            wide.place(f"X{at}", leaf).move(at, 0)
        wide.freeze()
        deep = _chain(3_000, lambda level: Transform(1, 0, 90, level % 2 == 0))
        found: list[object] = []

        def walk() -> None:
            try:
                found.append(
                    (list(wide.flat()), len(list(deep.flat())), len(list(deep.walk())))
                )
            except BaseException as error:  # noqa: BLE001
                found.append(error)

        size = threading.stack_size(128 * 1024)
        try:
            thread = threading.Thread(target=walk)
            thread.start()
            thread.join()
        finally:
            threading.stack_size(size)
        ((flat, deep_shapes, deep_cells),) = cast(list[tuple[Any, int, int]], found)
        self.assertEqual(flat, list(_reference_flat(wide)))
        self.assertEqual((deep_shapes, deep_cells), (3_000, 3_000))
        # The chain's first 300 levels, within the Python's own depth.
        shallow = _chain(300, lambda level: Transform(1, 0, 90, level % 2 == 0))
        self.assertEqual(list(shallow.flat()), list(_reference_flat(shallow)))

    def test_a_walks_path_is_a_str(self) -> None:
        top, _, _ = _hierarchy()
        with self.assertRaises(TypeError):
            top.walk(cast(Any, None))

        class Text(str):
            pass

        ((path, cell), *_) = top.walk(Text("P"))
        self.assertIs(type(path), str)
        self.assertEqual((path, cell), ("P", top))

    def test_a_deep_chain_holds_one_path_at_a_time(self) -> None:
        # Chains 10,000 deep, one shape at the bottom, of names "" and of
        # "X": the walk makes the bottom's path alone, when it gives its
        # shape, where it made and kept every level's whole path, 50 MB of
        # them at this depth; the paths' strs are Python's, which
        # tracemalloc counts.
        for name, path in (("", ""), ("X", "/".join(["X"] * 9_999))):
            with self.subTest(name=name):
                deep = _chain(10_000, name=name, shapes=False)
                tracemalloc.start()
                try:
                    found = list(deep.flat())
                    peak = tracemalloc.get_traced_memory()[1]
                finally:
                    tracemalloc.stop()
                self.assertEqual([p for p, _ in found], [path])
                self.assertLess(peak, 1_000_000)

    def test_a_walk_holds_the_cell_that_it_left_until_it_reads_the_next(self) -> None:
        # A's instance removed while the walk is within A, and A's cell let
        # go of by all but the walk, its finalizer adding C to the top's
        # instances: as the Python's loop held A until it read the next
        # instance, which the list no longer had, C isn't walked; and the
        # finalizer, run within a step, finds the walk running, as it found
        # a generator.
        for walking in ("flat", "walk", "reference flat", "reference walk"):
            with self.subTest(walking=walking):
                top = Cell("top")
                top.add("m1", Rect(0, 0, 1, 1), "n")
                a, b, c = Cell("a"), Cell("b"), Cell("c")
                for cell in (a, b, c):
                    cell.add("m1", Rect(0, 0, 1, 1), "n")
                    cell.freeze()
                top.place("A", a)
                top.place("B", b)
                walk = {
                    "flat": lambda: top.flat(),
                    "walk": lambda: top.walk(),
                    "reference flat": lambda: _reference_flat(top),
                    "reference walk": lambda: _reference_walk(top),
                }[walking]()
                seen: list[object] = []

                def finalized() -> None:
                    top.instances.append(Instance("C", c, top))
                    seen.append(_outcome_of(lambda: next(walk)))

                weakref.finalize(a, finalized)
                names = [next(walk)[0], next(walk)[0]]
                self.assertEqual(names, ["", "A"])
                del top.instances[0]
                del a
                names += [path for path, _ in walk]
                self.assertEqual(names, ["", "A"])
                # The Python's generator, its frame let go of as it
                # returned, is the reference for the walk's order alone.
                self.assertEqual(len(seen), 1)
                if not walking.startswith("reference"):
                    self.assertEqual(
                        seen, [("ValueError", "generator already executing")]
                    )

    def test_seeded_hierarchies_of_odd_names_and_far_offsets_are_the_pythons(
        self,
    ) -> None:
        # 300 seeded hierarchies of three levels, instances named "", "a/b"
        # and alike, of every turn and mirror, moved by offsets at the ends
        # of 64 bits: `flat` and `walk` give the old generators' items, in
        # their order, and raise where they raised.
        edges = [0, 1, -7, 2**40, -(2**40), 2**62, -(2**62), 2**63 - 1, -(2**63)]
        rng = random.Random(1215)
        overflows = 0
        for case in range(300):
            with self.subTest(case=case):
                cells: list[Cell] = []
                for level in range(3):
                    cell = Cell(f"c{level}")
                    for _ in range(rng.randrange(3)):
                        x0, y0 = rng.choice(edges[:7]), rng.choice(edges[:7])
                        cell.add("m1", Rect(x0, y0, x0 + 5, y0 + 5), "n")
                    names = rng.sample(
                        ["", "a/b", "X", "é", "a", "/"], rng.randrange(3)
                    )
                    for name in names if cells else []:
                        cell.place(name, rng.choice(cells)).transform = Transform(
                            rng.choice(edges),
                            rng.choice(edges),
                            rng.choice([0, 90, 180, 270]),
                            rng.random() < 0.5,
                        )
                    cell.freeze()
                    cells.append(cell)
                top = cells[-1]
                found = _outcomes(top.flat())
                self.assertEqual(found, _outcomes(_reference_flat(top)))
                overflows += any(
                    isinstance(item, tuple) and item[0] == "OverflowError"
                    for item in found
                )
                self.assertEqual(
                    [(p, id(c)) for p, c in top.walk()],
                    [(p, id(c)) for p, c in _reference_walk(top)],
                )
        self.assertGreater(overflows, 30)

    def test_an_iterator_in_a_cycle_is_collected(self) -> None:
        _, mid, _ = _hierarchy()
        top = Cell("top")
        top.add("m1", Rect(0, 0, 1, 1), "n")
        top.place("X", mid)
        cast(Any, top).walking = (top.flat(), top.walk())
        next(cast(Any, top).walking[0])
        next(cast(Any, top).walking[1])
        held = weakref.ref(top)
        del top
        gc.collect()
        self.assertIsNone(held())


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
        `allow_min_space` that keep the rows at the least), its added strips,
        its check's findings, its width pass's outcomes and its end pads'."""
        line = Shape("m3", Rect(0, 0, 280, 2000), "clk")
        cut = Shape("via2", Rect(10, 10, 270, 270), "clk")
        cell = Cell("relaxed")
        cell.add(line.layer, line.rect, line.net, cell_pb2.Shape.GENERATED)
        cell.add("m3", Rect(280, 0, 310, 2000), "clk", relaxed_strip=True)
        cell.no_widening = [RelaxationStatement(("clk",), ("m3",), "measured")]
        cell.no_end_pads = [
            RelaxationStatement((), ("m2", "m3"), "coupling"),
            RelaxationStatement(("clk",), ("m3",), "facing ends", ("va", "vb")),
        ]
        cell.least_rows = [RelaxationStatement((), ("diff",), "pinned columns")]
        cell.gaps_alike = [
            GapsAlikeStatement((("a", "b", 600), ("c", "d", 600)), "images")
        ]
        cell.g13_lines = [
            G13Line(
                line,
                310,
                280,
                cell_pb2.RELAXED_EXPLANATION_OUTCOME,
                "its mirror image",
            )
        ]
        cell.g13_outcomes = [G13Outcome(line, "a facing line wants the room")]
        cell.end_pad_outcomes = [
            EndPadOutcome(
                cut, "m2", cell_pb2.END_PAD_BLOCKED, "same-net notch spacing"
            ),
            EndPadOutcome(cut, "m3", cell_pb2.END_PAD_STATED_NO_END_PADS, "coupling"),
        ]
        cell.freeze()
        made = from_library(cell.library("gf180mcuD"))
        self.assertEqual(made.shapes, cell.shapes)
        self.assertTrue(made.shapes[1].relaxed_strip)
        for field in (
            "no_widening",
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

    def test_passives_round_trip(self) -> None:
        """A cell records each strip and plate that it draws, with its
        device, in its order, and its library gives them back; a cell that
        draws none records none."""
        self.assertFalse(_leaf("plain").proto().geometry.passives)
        cell = Cell("passive")
        cell.add("m1", Rect(0, 0, 10, 10), "y")
        cell.passives = [
            DeviceRectRecord("R1", Rect(0, 0, 350, 5000)),
            DeviceRectRecord("C1", Rect(-6000, -1, 0, 4000)),
        ]
        cell.freeze()
        self.assertEqual(
            [(u.device, Rect.of(u.rect)) for u in cell.proto().geometry.passives],
            [("R1", Rect(0, 0, 350, 5000)), ("C1", Rect(-6000, -1, 0, 4000))],
        )
        made = from_library(cell.library("sky130A"))
        self.assertEqual(made.passives, cell.passives)
        self.assertEqual(made.library("sky130A"), cell.library("sky130A"))

    def test_fingers_round_trip(self) -> None:
        """A cell records each channel that it draws, with its device, a
        dummy's of none, in its order, apart from its strips and plates, and
        its library gives them back; a cell that draws none records none."""
        self.assertFalse(_leaf("plain").proto().geometry.fingers)
        cell = Cell("fingers")
        cell.add("m1", Rect(0, 0, 10, 10), "y")
        cell.fingers = [
            DeviceRectRecord("M1", Rect(0, 0, 150, 1000)),
            DeviceRectRecord("", Rect(-430, 0, -280, 1000)),
        ]
        cell.freeze()
        geometry = cell.proto().geometry
        self.assertFalse(geometry.passives)
        self.assertEqual(
            [(u.device, Rect.of(u.rect)) for u in geometry.fingers],
            [("M1", Rect(0, 0, 150, 1000)), ("", Rect(-430, 0, -280, 1000))],
        )
        made = from_library(cell.library("sky130A"))
        self.assertEqual(made.fingers, cell.fingers)
        self.assertEqual(made.library("sky130A"), cell.library("sky130A"))

    def test_strips_round_trip_through_a_placing_cell(self) -> None:
        """A cell of a layout of several frames records its strips in their
        order, each axis only where it has one, zero among them; a parent
        that places it, read back from its library and written again, keeps
        them, as a parent's fill reads a placed block's strips from the
        parent's library (ledare/toolbox/fill/fill.rs); and its fingerprint
        tells them apart."""
        strips = [
            FillStripRecord("core", -2000, 1500, axis_x=0, twice_axis_y=0),
            FillStripRecord("second", 1500, 4000),
            FillStripRecord("caps", 4000, 9000, twice_axis_y=-2005),
        ]
        child = Cell("framed")
        child.add("m1", Rect(-2000, -1000, 9000, 1000), "y")
        child.strips = list(strips)
        child.freeze()
        written = child.proto().geometry.strips
        self.assertEqual([s.frame for s in written], ["core", "second", "caps"])
        self.assertTrue(written[0].HasField("axis_x"))
        self.assertTrue(written[0].HasField("twice_axis_y"))
        self.assertFalse(written[1].HasField("axis_x"))
        self.assertFalse(written[1].HasField("twice_axis_y"))
        parent = Cell("parent")
        parent.place("X1", child).orient(180).move(5000, 0)
        parent.freeze()
        library = parent.library("sky130A")
        made = from_library(library)
        placed = made.instances[0].cell
        self.assertEqual(placed.strips, strips)
        self.assertEqual(placed.fingerprint(), child.fingerprint())
        self.assertEqual(made.library("sky130A"), library)
        for changed in (
            strips[:2],
            [strips[1], strips[0], strips[2]],
            [*strips[:2], FillStripRecord("caps", 4000, 9000, twice_axis_y=-2000)],
        ):
            with self.subTest(changed=changed):
                other = Cell("framed")
                other.add("m1", Rect(-2000, -1000, 9000, 1000), "y")
                other.strips = changed
                other.freeze()
                self.assertNotEqual(other.fingerprint(), child.fingerprint())

    def test_a_subcells_axis_and_what_puts_it_off_the_grid_round_trip(self) -> None:
        child = _leaf("leaf")
        self.assertEqual(child.proto().geometry.axis_off_grid, "")
        subcell = Cell("subcell")
        subcell.add("m1", Rect(0, 0, 1000, 1005), "y")
        subcell.twice_axis_y = 1005
        subcell.axis_off_grid = "it halves the gap that ..."
        subcell.freeze()
        library = subcell.library("sky130A")
        made = from_library(library)
        self.assertEqual(made.twice_axis_y, 1005)
        self.assertEqual(made.axis_off_grid, "it halves the gap that ...")
        self.assertEqual(made.library("sky130A"), library)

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


def _reference_proto(cell: Cell) -> bytes:
    """The cell's message as protobuf writes it whole, deterministically:
    its drawing by protobuf's own API, as cell.py wrote it before the
    extension did, and its records (`_records`) merged in."""
    message = cell_pb2.Cell(name=cell.name)
    pins = [
        cell_pb2.Pin(net=p.net, layer=p.layer, rect=p.rect.proto(), scope=p.scope)
        for p in cell.pins
    ]
    if cell.external is not None:
        gds, name = cell.external
        message.external_gds.CopyFrom(
            cell_pb2.ExternalGds(gds=gds, cell=name, pins=pins)
        )
        return message.SerializeToString(deterministic=True)
    geometry = message.geometry
    geometry.SetInParent()
    for shape in cell.shapes:
        geometry.shapes.add(
            layer=shape.layer,
            net=shape.net,
            rect=shape.rect.proto(),
            source=cast(Any, shape.source),
            relaxed_strip=shape.relaxed_strip,
            scope=shape.scope,
        )
    for instance in cell.instances:
        t = instance.transform
        geometry.placements.add(
            name=instance.name,
            cell=instance.cell.name,
            x=t.x,
            y=t.y,
            rotation=t.rotation,
            mirror=t.mirror,
        )
    geometry.pins.extend(pins)
    geometry.MergeFromString(cell._records())
    return message.SerializeToString(deterministic=True)


def _reference_fingerprint(cell: Cell) -> str:
    """cell.py's fingerprint, as its Python computed it."""
    message = cell_pb2.Cell.FromString(_reference_proto(cell))
    if message.HasField("geometry"):
        geometry = message.geometry
        for shape in geometry.shapes:
            shape.ClearField("source")

        def key(found: Any) -> bytes:
            return found.SerializeToString(deterministic=True)

        shapes = sorted(geometry.shapes, key=key)
        placements = sorted(geometry.placements, key=key)
        pins = sorted(geometry.pins, key=key)
        dummies = sorted(geometry.dummies, key=key)
        turned = sorted(geometry.turned, key=key)
        abutting = list(geometry.abutting)
        top_to_bottom = geometry.top_to_bottom
        # In their order, their frames' left to right.
        strips = list(geometry.strips)
        geometry.Clear()
        geometry.shapes.extend(shapes)
        geometry.placements.extend(placements)
        geometry.pins.extend(pins)
        geometry.dummies.extend(dummies)
        geometry.turned.extend(turned)
        geometry.abutting.extend(abutting)
        geometry.top_to_bottom = top_to_bottom
        geometry.strips.extend(strips)
    digest = hashlib.sha256(message.SerializeToString(deterministic=True))
    for instance in sorted(cell.instances, key=lambda i: i.name):
        digest.update(_reference_fingerprint(instance.cell).encode())
    return digest.hexdigest()


def _reference_cells(top: Cell) -> dict[str, Cell]:
    """cell.py's `cells`, as its Python found them."""
    found: dict[str, Cell] = {}

    def visit(cell: Cell) -> None:
        known = found.get(cell.name)
        if known is not None:
            if known is not cell and _reference_fingerprint(
                cell
            ) != _reference_fingerprint(known):
                raise CellError(f"two different cells are named {cell.name}")
            return
        found[cell.name] = cell
        for instance in cell.instances:
            visit(instance.cell)

    visit(top)
    return found


def _reference_library(top: Cell, pdk: str) -> bytes:
    """cell.py's `library`, as its Python made it."""
    cells = _reference_cells(top)
    encoded = {
        name: cell_pb2.Cell.FromString(_reference_proto(cell))
        for name, cell in cells.items()
    }
    sources: dict[str, dict[bytes, int]] = {}
    priority = {
        cell_pb2.Shape.GENERATED: 0,
        cell_pb2.Shape.UNKNOWN: 1,
        cell_pb2.Shape.BLOCK: 2,
    }

    def key(shape: cell_pb2.Shape) -> bytes:
        copy = cell_pb2.Shape()
        copy.CopyFrom(shape)
        copy.ClearField("source")
        return copy.SerializeToString(deterministic=True)

    def visit(cell: Cell) -> None:
        by_shape = sources.setdefault(cell.name, {})
        for shape in cell_pb2.Cell.FromString(_reference_proto(cell)).geometry.shapes:
            identity = key(shape)
            previous = by_shape.get(identity, cell_pb2.Shape.GENERATED)
            if priority[cast(Any, shape.source)] > priority[cast(Any, previous)]:
                by_shape[identity] = shape.source
            else:
                by_shape.setdefault(identity, previous)
        for instance in cell.instances:
            visit(instance.cell)

    visit(top)
    for name, message in encoded.items():
        for shape in message.geometry.shapes:
            shape.source = cast(Any, sources[name][key(shape)])
    library = cell_pb2.Library(
        cells=[encoded[name] for name in sorted(encoded)], top=top.name, pdk=pdk
    )
    return library.SerializeToString(deterministic=True)


def _random_cell(rng: random.Random, name: str, children: list[Cell]) -> Cell:
    """A cell of `rng`'s shapes, pins, records and placements of `children`,
    of every source, negative edges, empty and non-ASCII strs."""
    texts = ["", "m1", "met2", "net·ü", "XA/XB", "a"]
    cell = Cell(name)
    for _ in range(rng.randrange(6)):
        x, y = rng.randrange(-(2**40), 2**40), rng.randrange(-50, 50)
        cell.add(
            rng.choice(texts[1:]),
            Rect(x, y, x + rng.randrange(1, 10**6), y + rng.randrange(1, 100)),
            rng.choice(texts),
            rng.choice([0, 1, 2]),
            rng.random() < 0.3,
            rng.choice(texts),
        )
    for _ in range(rng.randrange(3)):
        cell.pin(
            rng.choice(texts), rng.choice(texts), Rect(-5, -5, 5, 5), rng.choice(texts)
        )
    for at, child in enumerate(children):
        cell.place(f"X{rng.randrange(100)}_{at}", child).orient(
            rng.choice([0, 90, 180, 270]), rng.random() < 0.5
        ).move(rng.randrange(-(10**9), 10**9), rng.randrange(-(10**9), 10**9))
    if rng.random() < 0.5:
        cell.abutting = frozenset(rng.sample(["top", "bottom", "left", "right"], 2))
        cell.top_to_bottom = rng.random() < 0.5
        cell.turned = [
            TurnedDeviceRecord(f"C{i}", rng.choice([90, 270]), rng.random() < 0.5)
            for i in range(rng.randrange(3))
        ]
        cell.strips = [
            FillStripRecord(
                rng.choice(texts),
                1000 * i,
                1000 * (i + 1),
                rng.choice([None, 1000 * i + 500]),
                rng.choice([None, 0, -(2**40), 2**40 + 1]),
            )
            for i in range(rng.randrange(3))
        ]
    cell.freeze()
    return cell


_F = descriptor.FieldDescriptor

# descriptor.proto's file message, from its descriptor, as descriptor_pb2 has
# no stubs: what it makes is Any.
_FILE = message_factory.GetMessageClass(
    descriptor_pb2.DESCRIPTOR.message_types_by_name["FileDescriptorProto"]
)

# What the extension writes and reads of cell.proto (`cell_library`), by each
# message's full name: its fields, all of them, by name, with their numbers,
# types, whether they repeat, and the message or enum that one of either kind
# is, by its full name. A field added to one fails, as the extension would
# leave it out, and so does a field that is another message or enum.
_Fields = dict[str, tuple[int, int, bool, str | None]]
_WRITTEN: dict[str, _Fields] = {
    "ledare.Library": {
        "cells": (1, _F.TYPE_MESSAGE, True, "ledare.Cell"),
        "top": (2, _F.TYPE_STRING, False, None),
        "pdk": (3, _F.TYPE_STRING, False, None),
    },
    "ledare.Cell": {
        "name": (1, _F.TYPE_STRING, False, None),
        "geometry": (2, _F.TYPE_MESSAGE, False, "ledare.Geometry"),
        "external_gds": (3, _F.TYPE_MESSAGE, False, "ledare.ExternalGds"),
    },
    "ledare.ExternalGds": {
        "gds": (1, _F.TYPE_BYTES, False, None),
        "cell": (2, _F.TYPE_STRING, False, None),
        "pins": (3, _F.TYPE_MESSAGE, True, "ledare.Pin"),
    },
    "ledare.Shape": {
        "layer": (1, _F.TYPE_STRING, False, None),
        "net": (2, _F.TYPE_STRING, False, None),
        "rect": (3, _F.TYPE_MESSAGE, False, "ledare.Rect"),
        "source": (4, _F.TYPE_ENUM, False, "ledare.Shape.Source"),
        "relaxed_strip": (5, _F.TYPE_BOOL, False, None),
        "scope": (6, _F.TYPE_STRING, False, None),
    },
    "ledare.Placement": {
        "name": (1, _F.TYPE_STRING, False, None),
        "cell": (2, _F.TYPE_STRING, False, None),
        "x": (3, _F.TYPE_INT64, False, None),
        "y": (4, _F.TYPE_INT64, False, None),
        "rotation": (5, _F.TYPE_INT32, False, None),
        "mirror": (6, _F.TYPE_BOOL, False, None),
    },
    "ledare.Pin": {
        "net": (1, _F.TYPE_STRING, False, None),
        "layer": (2, _F.TYPE_STRING, False, None),
        "rect": (3, _F.TYPE_MESSAGE, False, "ledare.Rect"),
        "scope": (4, _F.TYPE_STRING, False, None),
    },
    "ledare.Rect": {
        "x0": (1, _F.TYPE_INT64, False, None),
        "y0": (2, _F.TYPE_INT64, False, None),
        "x1": (3, _F.TYPE_INT64, False, None),
        "y1": (4, _F.TYPE_INT64, False, None),
    },
}

# `Geometry`'s drawing, which the extension writes, and the records that the
# fingerprint reads of the bytes that Python wrote; every other field a
# record, numbered after the drawing.
_DRAWN: _Fields = {
    "shapes": (1, _F.TYPE_MESSAGE, True, "ledare.Shape"),
    "placements": (2, _F.TYPE_MESSAGE, True, "ledare.Placement"),
    "pins": (3, _F.TYPE_MESSAGE, True, "ledare.Pin"),
}
_READ: _Fields = {
    "dummies": (4, _F.TYPE_MESSAGE, True, "ledare.Device"),
    "top_to_bottom": (16, _F.TYPE_BOOL, False, None),
    "abutting": (21, _F.TYPE_ENUM, True, "ledare.Port.Edge"),
    "turned": (22, _F.TYPE_MESSAGE, True, "ledare.TurnedDevice"),
    "strips": (27, _F.TYPE_MESSAGE, True, "ledare.FillStrip"),
}

# The messages whose bytes the fingerprint sorts, or keeps in their order, as
# they are, never reading into them, as the Python sorted their serialized
# bytes.
_OPAQUE = {"ledare.Device", "ledare.TurnedDevice", "ledare.FillStrip"}

# The enums whose values the extension gives a meaning, all of them: a
# shape's source, which the library's merge ranks. `Port.Edge`'s values it
# keeps as they are.
_ENUMS = {"ledare.Shape.Source": {"UNKNOWN": 0, "GENERATED": 1, "BLOCK": 2}}

# The fields that are a oneof's members: a cell's body.
_ONEOFS = {
    ("ledare.Cell", "geometry"): "body",
    ("ledare.Cell", "external_gds"): "body",
}


def _schema_problems(find: Callable[[str], Any]) -> list[str]:
    """How cell.proto, as `find` gives its messages, differs from the schema
    that the extension writes and reads, from `Library` down through every
    message that a field of one it writes or reads is: each message's whole
    set of fields; each field's number, type, cardinality, and the message
    or enum that it is, by its full name; no `optional` scalar, which
    protobuf writes even at its default; a repeated scalar packed; the
    oneofs' members; the enums' values that the extension interprets; the
    drawing numbered before every record."""
    problems: list[str] = []
    expected_of = {**_WRITTEN, "ledare.Geometry": {**_DRAWN, **_READ}}
    root = find("ledare.Library")
    stack = [root]
    seen = {root.full_name}
    while stack:
        message = stack.pop()
        name = message.name
        expected = expected_of[message.full_name]
        fields = {f.name: f for f in message.fields}
        if message.full_name != "ledare.Geometry" and set(fields) != set(expected):
            problems.append(
                f"{name}'s fields are {sorted(fields)}, not {sorted(expected)}"
            )
        for field_name, (number, kind, repeated, target) in expected.items():
            field = fields.get(field_name)
            if field is None:
                problems.append(f"{name} has no {field_name}")
                continue
            if field.number != number:
                problems.append(
                    f"{name}.{field_name} is numbered {field.number}, not {number}"
                )
            if field.type != kind:
                problems.append(
                    f"{name}.{field_name} is of type {field.type}, not {kind}"
                )
                continue
            if field.is_repeated != repeated:
                problems.append(f"{name}.{field_name} repeats: {field.is_repeated}")
            if not repeated and kind != _F.TYPE_MESSAGE and field.has_presence:
                problems.append(
                    f"{name}.{field_name} has presence, which the encoder never writes"
                )
            oneof = field.containing_oneof
            if (oneof.name if oneof else None) != _ONEOFS.get(
                (message.full_name, field_name)
            ):
                problems.append(
                    f"{name}.{field_name} is in the oneof {oneof.name if oneof else None}"
                )
            if (
                repeated
                and kind not in (_F.TYPE_MESSAGE, _F.TYPE_STRING)
                and not field.is_packed
            ):
                problems.append(f"{name}.{field_name} isn't packed")
            of = {
                _F.TYPE_MESSAGE: field.message_type,
                _F.TYPE_ENUM: field.enum_type,
            }.get(kind)
            found = of.full_name if of else None
            if found != target:
                problems.append(f"{name}.{field_name} is a {found}, not a {target}")
                continue
            if of is None:
                continue
            if kind == _F.TYPE_ENUM and target in _ENUMS:
                values = {value.name: value.number for value in of.values}
                if values != _ENUMS[target]:
                    problems.append(
                        f"{target}'s values are {sorted(values.items())}, "
                        f"not {sorted(_ENUMS[target].items())}"
                    )
            if kind == _F.TYPE_MESSAGE and target not in _OPAQUE and target not in seen:
                seen.add(target)
                stack.append(of)
    geometry = find("ledare.Geometry")
    last_drawn = max(number for number, _, _, _ in _DRAWN.values())
    for field in geometry.fields:
        if field.name not in _DRAWN and field.number <= last_drawn:
            problems.append(
                f"Geometry.{field.name}, a record, is numbered {field.number}, "
                "among the drawing"
            )
    return problems


def _pool_with(change: Callable[[Any], None]) -> Any:
    """A pool of cell.proto, changed by `change`, and the files it imports."""
    pool = cast(Any, descriptor_pool).DescriptorPool()
    added: set[str] = set()

    def add(file: Any, changed: bool) -> None:
        for dependency in file.dependencies:
            add(dependency, False)
        if file.name in added:
            return
        added.add(file.name)
        proto = _FILE()
        file.CopyToProto(proto)
        if changed:
            change(proto)
        pool.Add(proto)

    add(cell_pb2.DESCRIPTOR, True)
    return pool


def _reference_from_library(library: cell_pb2.Library) -> Cell:
    """cell.py's `from_library` as main's Python had it, verbatim but for
    the names that it reads from cell.py, which are read here: each cell
    made by protobuf's own reading and `Cell`'s own building, its records
    read here, not by `Cell._read_records`, so that a change to either
    shows."""
    SingleCutsStatement = cell_module.SingleCutsStatement
    NoMatchedEnclosuresStatement = cell_module.NoMatchedEnclosuresStatement
    AllowUnrelatedStatement = cell_module.AllowUnrelatedStatement
    PartialSameMetalStatement = cell_module.PartialSameMetalStatement
    NamedCut = cell_module.NamedCut
    _gaps_alike_record = cell_module._gaps_alike_record
    _relaxation_record = cell_module._relaxation_record
    _abutting = cell_module._abutting
    _ring_record = cell_module._ring_record
    _tap_row_record = cell_module._tap_row_record
    _transistor_row_record = cell_module._transistor_row_record
    _scope_record = cell_module._scope_record
    protos = {cell.name: cell for cell in library.cells}
    made: dict[str, Cell] = {}

    def make(name: str) -> Cell:
        if name in made:
            return made[name]
        proto = protos.get(name)
        if proto is None:
            raise CellError(f"the library has no cell {name}")
        pins = [
            Pin(pin.net, pin.layer, Rect.of(pin.rect), pin.scope)
            for pin in (
                proto.external_gds.pins
                if proto.HasField("external_gds")
                else proto.geometry.pins
            )
        ]
        if proto.HasField("external_gds"):
            cell = Cell.from_gds(name, proto.external_gds.gds, pins)
            cell.external = (proto.external_gds.gds, proto.external_gds.cell)
        else:
            cell = Cell(name)
            for shape in proto.geometry.shapes:
                cell.add(
                    shape.layer,
                    Rect.of(shape.rect),
                    shape.net,
                    shape.source,
                    shape.relaxed_strip,
                    shape.scope,
                )
            for placement in proto.geometry.placements:
                instance = cell.place(placement.name, make(placement.cell))
                instance.transform = Transform(
                    placement.x, placement.y, placement.rotation, placement.mirror
                )
            for device in proto.geometry.dummies:
                cell.dummy(device)
            cell.turned = [
                TurnedDeviceRecord(
                    t.device,
                    t.rotation,
                    t.mirror,
                    tuple(Rect.of(plate) for plate in t.plates),
                )
                for t in proto.geometry.turned
            ]
            cell.single_cuts = [
                SingleCutsStatement(tuple(stated.nets), stated.why, tuple(stated.at))
                for stated in proto.geometry.single_cuts
            ]
            cell.no_matched_enclosures = [
                NoMatchedEnclosuresStatement(tuple(s.devices), s.why)
                for s in proto.geometry.no_matched_enclosures
            ]
            cell.allow_unrelated_conductors = [
                AllowUnrelatedStatement(tuple(s.members), s.why)
                for s in proto.geometry.allow_unrelated_conductors
            ]
            cell.partial_same_metal = [
                PartialSameMetalStatement(
                    tuple(s.members),
                    s.scope,
                    tuple(tuple(g.members) for g in s.eligible),
                )
                for s in proto.geometry.partial_same_metal
            ]
            cell.units = [
                cell_module.DrawnUnitsRecord(tuple(u.devices), u.count)
                for u in proto.geometry.units
            ]
            cell.gaps_alike = [_gaps_alike_record(s) for s in proto.geometry.gaps_alike]
            cell.no_widening = [
                _relaxation_record(s) for s in proto.geometry.no_widening
            ]
            cell.no_end_pads = [
                _relaxation_record(s) for s in proto.geometry.no_end_pads
            ]
            cell.least_rows = [_relaxation_record(s) for s in proto.geometry.least_rows]
            cell.top_to_bottom = proto.geometry.top_to_bottom
            cell.strips = [
                FillStripRecord(
                    s.frame,
                    s.x0,
                    s.x1,
                    s.axis_x if s.HasField("axis_x") else None,
                    s.twice_axis_y if s.HasField("twice_axis_y") else None,
                )
                for s in proto.geometry.strips
            ]
            cell.abutting = _abutting(name, proto.geometry.abutting)
            cell.g13_lines = [
                G13Line(
                    Shape(
                        f.line.layer,
                        Rect.of(f.line.rect),
                        f.line.net,
                        f.line.source,
                        scope=f.line.scope,
                    ),
                    f.target_width_nm,
                    f.drawn_width_nm,
                    f.explanation,
                    f.why,
                    f.kind,
                )
                for f in proto.geometry.g13_lines
            ]
            cell.guard_rings = [_ring_record(r) for r in proto.geometry.guard_rings]
            cell.tap_rows = [_tap_row_record(r) for r in proto.geometry.tap_rows]
            cell.transistor_rows = [
                _transistor_row_record(r) for r in proto.geometry.transistor_rows
            ]
            cell.g13_outcomes = [
                G13Outcome(
                    Shape(o.line.layer, Rect.of(o.line.rect), o.line.net), o.reason
                )
                for o in proto.geometry.g13_outcomes
            ]
            cell.end_pad_outcomes = [
                EndPadOutcome(
                    Shape(o.cut.layer, Rect.of(o.cut.rect), o.cut.net),
                    o.metal,
                    o.status,
                    o.why,
                    o.along,
                    o.scope,
                )
                for o in proto.geometry.end_pad_outcomes
            ]
            cell.named_cuts = [
                NamedCut(
                    named.via,
                    Shape(named.cut.layer, Rect.of(named.cut.rect), named.cut.net),
                )
                for named in proto.geometry.named_cuts
            ]
            cell.subcells = [_scope_record(s) for s in proto.geometry.subcells]
            cell.subcell = proto.geometry.subcell
            cell.pins = pins
            cell.freeze()
        made[name] = cell
        return cell

    return make(library.top)


def _made_alike(test: unittest.TestCase, made: Cell, reference: Cell) -> None:
    """`made` and `reference` are alike: each cell's message, its records,
    whether it is finished, and the same sharing of cells, one object for
    each of the reference's."""
    pairs: dict[int, int] = {}
    stack = [(made, reference)]
    while stack:
        mine, theirs = stack.pop()
        if pairs.setdefault(id(mine), id(theirs)) != id(theirs):
            test.fail(f"{mine.name} stands for two of the reference's cells")
        test.assertIs(type(mine), Cell)
        test.assertEqual(mine._proto_bytes(), theirs._proto_bytes())
        test.assertEqual(vars(mine), vars(theirs))
        test.assertEqual(mine.frozen, theirs.frozen)
        stack += [
            (a.cell, b.cell)
            for a, b in zip(mine.instances, theirs.instances, strict=True)
        ]
    test.assertEqual(len(set(pairs.values())), len(pairs))


def _outcome_of(call: Any) -> tuple[str, object]:
    """What `call` gives, or the type and words of what it raises."""
    try:
        call()
    except Exception as error:
        return (type(error).__name__, str(error))
    return ("value", None)


def _mosfet(name: str) -> circuit_pb2.Device:
    """A dummy MOSFET, as a cell reports one."""
    device = circuit_pb2.Device(name=name)
    device.mosfet.d = "d"
    device.mosfet.g = "g"
    device.mosfet.s = "s"
    device.mosfet.b = "b"
    return device


def _tag(number: int, wire: int) -> bytes:
    """A field's key on the wire: its number and its wire type, a varint."""
    return _varint(number << 3 | wire)


def _varint(value: int) -> bytes:
    found = b""
    while value >= 0x80:
        found += bytes([value & 0x7F | 0x80])
        value >>= 7
    return found + bytes([value])


def _delimited(data: bytes) -> bytes:
    """A length-delimited field's value: its length, then it."""
    return _varint(len(data)) + data


def _group(number: int, fields: bytes) -> bytes:
    """A group of `number` holding `fields`: a wire type that no proto3
    field has, which protobuf keeps as an unknown field."""
    return _tag(number, 3) + fields + _tag(number, 4)


def _nested(depth: int) -> bytes:
    """Groups of no field's number, each in the one before, `depth` deep."""
    found = _tag(1, 0) + b"\x01"
    for _ in range(depth):
        found = _group(1001, found)
    return found


def _upb_message() -> Any:
    """The protobuf runtime's own module (upb's), which has no stubs: where
    its oversize option is set."""
    return importlib.import_module("google._upb._message")


class LibraryTest(unittest.TestCase):
    """The cell's message, written by the extension, against protobuf's own
    writing of it whole, and its fingerprint, cells and library against the
    Python's, on random hierarchies."""

    def test_the_drawing_is_numbered_before_the_records(self) -> None:
        # The extension writes `Geometry`'s drawing, and the messages that
        # hold it, and appends the records' bytes after it: the message that
        # protobuf writes of the whole, so long as cell.proto is the schema
        # that the guard states.
        self.assertEqual(
            _schema_problems(cell_pb2.DESCRIPTOR.pool.FindMessageTypeByName), []
        )

    def test_a_schema_that_the_encoder_doesnt_write_fails_the_guard(self) -> None:
        # The reviews': a shape's scope made `optional`, which protobuf then
        # writes empty and the encoder leaves out; the dummies, which the
        # fingerprint reads, moved after the other records; the drawing
        # numbered after them; a shape's rectangle another message, alike
        # but for an `x0` that protobuf writes as a zigzag; a source that the
        # merge doesn't rank. The moved fields take numbers far past
        # Geometry's own, which a new field would otherwise collide with.
        def optional_scope(file: Any) -> None:
            (shape,) = [m for m in file.message_type if m.name == "Shape"]
            (scope,) = [f for f in shape.field if f.name == "scope"]
            shape.oneof_decl.add(name="_scope")
            scope.oneof_index = len(shape.oneof_decl) - 1
            scope.proto3_optional = True

        def moved_dummies(file: Any) -> None:
            (geometry,) = [m for m in file.message_type if m.name == "Geometry"]
            (dummies,) = [f for f in geometry.field if f.name == "dummies"]
            dummies.number = 1000

        def drawn_after(file: Any) -> None:
            (geometry,) = [m for m in file.message_type if m.name == "Geometry"]
            (pins,) = [f for f in geometry.field if f.name == "pins"]
            pins.number = 1001

        def zigzag_rect(file: Any) -> None:
            (rect,) = [m for m in file.message_type if m.name == "Rect"]
            zigzag = file.message_type.add()
            zigzag.CopyFrom(rect)
            zigzag.name = "ZigzagRect"
            (x0,) = [f for f in zigzag.field if f.name == "x0"]
            x0.type = _F.TYPE_SINT64
            (shape,) = [m for m in file.message_type if m.name == "Shape"]
            (field,) = [f for f in shape.field if f.name == "rect"]
            field.type_name = ".ledare.ZigzagRect"

        def grown_source(file: Any) -> None:
            (shape,) = [m for m in file.message_type if m.name == "Shape"]
            (source,) = [e for e in shape.enum_type if e.name == "Source"]
            source.value.add(name="FILL", number=3)

        for change, words in (
            (
                optional_scope,
                "Shape.scope has presence, which the encoder never writes",
            ),
            (moved_dummies, "Geometry.dummies is numbered 1000, not 4"),
            (drawn_after, "Geometry.pins is numbered 1001, not 3"),
            (zigzag_rect, "Shape.rect is a ledare.ZigzagRect, not a ledare.Rect"),
            (
                grown_source,
                "ledare.Shape.Source's values are [('BLOCK', 2), ('FILL', 3), "
                "('GENERATED', 1), ('UNKNOWN', 0)], not [('BLOCK', 2), "
                "('GENERATED', 1), ('UNKNOWN', 0)]",
            ),
        ):
            with self.subTest(words):
                pool = _pool_with(change)
                self.assertIn(words, _schema_problems(pool.FindMessageTypeByName))

    def test_random_hierarchies_are_written_as_the_python_wrote_them(self) -> None:
        rng = random.Random(1197)
        for case in range(60):
            with self.subTest(case=case):
                leaves = [_random_cell(rng, f"leaf{i}", []) for i in range(3)]
                # A cell of one name drawn along two paths, its shapes' sources
                # apart, which the library merges.
                twin = Cell("leaf0")
                twin.shapes = [
                    s.replace(source=rng.choice([0, 1, 2])) for s in leaves[0].shapes
                ]
                twin.pins = list(leaves[0].pins)
                twin.abutting = leaves[0].abutting
                twin.top_to_bottom = leaves[0].top_to_bottom
                twin.strips = list(leaves[0].strips)
                twin.turned = list(leaves[0].turned)
                twin.freeze()
                middle = _random_cell(rng, "middle", [leaves[1], twin, leaves[1]])
                top = _random_cell(rng, "top", [leaves[0], middle, leaves[2]])
                for cell in (*leaves, middle, top):
                    self.assertEqual(cell._proto_bytes(), _reference_proto(cell))
                    self.assertEqual(cell.fingerprint(), _reference_fingerprint(cell))
                self.assertEqual(
                    [(n, id(c)) for n, c in top.cells().items()],
                    [(n, id(c)) for n, c in _reference_cells(top).items()],
                )
                self.assertEqual(
                    top._library_bytes("gf180mcuD"),
                    _reference_library(top, "gf180mcuD"),
                )
                self.assertEqual(
                    top.library("gf180mcuD").SerializeToString(deterministic=True),
                    _reference_library(top, "gf180mcuD"),
                )

    def test_a_deep_hierarchy_is_walked_within_a_small_stack(self) -> None:
        # 550 cells, each placing the one below it, walked by a thread of a
        # 128 KiB stack, as the review's, and read back from their library:
        # the walks and the making keep stacks of their own.
        cell = Cell("c0")
        cell.add("m1", Rect(0, 0, 1, 1), "n")
        cell.freeze()
        for level in range(1, 550):
            parent = Cell(f"c{level}")
            parent.place("X", cell).move(1, 0)
            parent.freeze()
            cell = parent
        expected = (cell.fingerprint(), len(cell.cells()), cell.bbox)
        found: list[object] = []

        def walk() -> None:
            try:
                library = cell.library("x")
                found.append(
                    (
                        cell.fingerprint(),
                        len(cell.cells()),
                        cell.bbox,
                        len(library.cells),
                        from_library(library).fingerprint(),
                    )
                )
            except BaseException as error:  # noqa: BLE001
                found.append(error)

        size = threading.stack_size(128 * 1024)
        try:
            thread = threading.Thread(target=walk)
            thread.start()
            thread.join()
        finally:
            threading.stack_size(size)
        self.assertEqual(found, [(*expected, 550, expected[0])])

    def test_a_library_raises_in_its_placements_order(self) -> None:
        # A cell placing first a cell of a source outside the three, then
        # itself: the KeyError of the first, before the second's
        # RecursionError, as the Python's walk met them.
        bad = Cell("bad")
        bad.add("m1", Rect(0, 0, 1, 1), "", cast(Any, 9))
        bad.freeze()
        top = Cell("top")
        top.place("X1", bad)
        top.instances.append(Instance("X2", top, top))
        top.freeze()
        with self.assertRaises(KeyError) as raised:
            top.library("x")
        self.assertEqual(raised.exception.args, (9,))

    def test_cells_are_found_by_names_of_any_text(self) -> None:
        # A name that UTF-8 holds none of, a lone surrogate's, names a cell
        # as a dict's key does: `cells` reads no text, as the Python's
        # didn't; only a message does.
        leaf = Cell("leaf\ud800")
        leaf.freeze()
        top = Cell("top\udfff")
        top.place("X1", leaf)
        top.freeze()
        found = top.cells()
        self.assertEqual(list(found), ["top\udfff", "leaf\ud800"])
        self.assertIs(found["leaf\ud800"], leaf)
        with self.assertRaises(UnicodeEncodeError):
            top.proto()

    def test_a_library_is_read_as_the_python_read_it(self) -> None:
        rng = random.Random(1206)
        for case in range(40):
            with self.subTest(case=case):
                leaves = [_random_cell(rng, f"leaf{i}", []) for i in range(3)]
                middle = _random_cell(rng, "middle", [leaves[1], leaves[0], leaves[1]])
                top = _random_cell(rng, "top", [leaves[0], middle, leaves[2]])
                for cell in (top, *leaves):
                    cell_any = cast(Any, cell)
                    cell_any.dummies = [
                        _mosfet(f"D{i}") for i in range(rng.randrange(3))
                    ]
                library = top.library("gf180mcuD")
                made = from_library(library)
                _made_alike(self, made, _reference_from_library(library))
                self.assertEqual(made.library("gf180mcuD"), library)
        external = Cell.from_gds("ext", b"\x00GDS", [Pin("p", "m1", Rect(0, 0, 1, 1))])
        external.external = (b"\x00GDS", "other")
        placing = Cell("placing")
        placing.place("X1", external)
        placing.freeze()
        library = placing.library("x")
        _made_alike(self, from_library(library), _reference_from_library(library))

    def test_a_librarys_refusals_are_the_pythons(self) -> None:
        def library_of(*cells: cell_pb2.Cell, top: str = "top") -> cell_pb2.Library:
            return cell_pb2.Library(cells=list(cells), top=top)

        def drawn(name: str, **geometry: Any) -> cell_pb2.Cell:
            return cell_pb2.Cell(name=name, geometry=cell_pb2.Geometry(**geometry))

        leaf = drawn("leaf")
        square = cell_pb2.Rect(x0=0, y0=0, x1=1, y1=1)
        flat = cell_pb2.Rect(x0=0, y0=0, x1=1, y1=0)
        thin = cell_pb2.Rect(x0=0, y0=0, x1=0, y1=2)
        placing = [cell_pb2.Placement(name="X", cell="leaf")]
        not_a_mosfet = circuit_pb2.Device(name="D")
        not_a_mosfet.ideal_resistor.SetInParent()
        cases = {
            "a cell missing": library_of(drawn("top"), top="none"),
            "a placed cell missing": library_of(drawn("top", placements=placing)),
            "an empty shape": library_of(
                drawn("top", shapes=[cell_pb2.Shape(layer="m1", rect=flat)])
            ),
            "an empty pin": library_of(
                drawn("top", pins=[cell_pb2.Pin(net="a", layer="m1", rect=flat)])
            ),
            "an instance twice": library_of(drawn("top", placements=placing * 2), leaf),
            "a turn not a quarter": library_of(
                drawn(
                    "top",
                    placements=[cell_pb2.Placement(name="X", cell="leaf", rotation=45)],
                ),
                leaf,
            ),
            "a dummy not a MOSFET": library_of(drawn("top", dummies=[not_a_mosfet])),
            "an edge of no side": library_of(drawn("top", abutting=[99])),
            "a shape and a dummy, the shape first": library_of(
                drawn(
                    "top",
                    shapes=[cell_pb2.Shape(layer="m1", rect=flat)],
                    dummies=[not_a_mosfet],
                )
            ),
            "cells that place each other": library_of(
                drawn("top", placements=placing),
                drawn("leaf", placements=[cell_pb2.Placement(name="Y", cell="top")]),
            ),
            # The shape's and the pin's rectangles differ, so that the
            # words tell which was read first.
            "a pin read before a shape": library_of(
                drawn(
                    "top",
                    shapes=[cell_pb2.Shape(layer="m1", rect=flat)],
                    pins=[cell_pb2.Pin(net="a", layer="m1", rect=thin)],
                )
            ),
            "a fine library": library_of(
                drawn(
                    "top",
                    placements=placing,
                    shapes=[cell_pb2.Shape(layer="m1", rect=square)],
                ),
                leaf,
            ),
        }
        self.assertNotEqual(
            _outcome_of(lambda: Rect.of(flat)), _outcome_of(lambda: Rect.of(thin))
        )
        for name, library in cases.items():
            with self.subTest(name):
                mine = _outcome_of(lambda: from_library(library))
                self.assertEqual(
                    mine, _outcome_of(lambda: _reference_from_library(library))
                )
                if name != "a fine library":
                    self.assertNotEqual(mine[0], "value")
        with self.assertRaises(TypeError) as raised:
            from_library(cast(Any, Cell("top")))
        self.assertEqual(str(raised.exception), "library must be a Library, not Cell")

    def test_a_librarys_unknown_fields_are_skipped_as_protobufs(self) -> None:
        # Fields that protobuf keeps unknown, in every message of a library:
        # each of its first six numbers as a fixed32, which none of them is,
        # a number of no field, and a group holding a field. The Python read
        # past them, and so does the making.
        unknown = b"".join(
            bytes([n << 3 | 5]) + b"\x01\x02\x03\x04" for n in range(1, 7)
        )
        unknown += b"\xc2\x3e\x02zz" + b"\xcb\x3e\x08\x01\xcc\x3e"
        rng = random.Random(1207)
        leaf = _random_cell(rng, "leaf", [])
        middle = _random_cell(rng, "middle", [leaf, leaf])
        external = Cell.from_gds("ext", b"\x00GDS", [Pin("p", "m1", Rect(0, 0, 1, 1))])
        top = Cell("top")
        top.place("X1", middle)
        top.place("X2", external)
        top.freeze()
        library = top.library("x")
        marked = cell_pb2.Library()
        marked.CopyFrom(library)
        messages: list[Any] = [marked]
        for cell in marked.cells:
            body = cell.external_gds if cell.HasField("external_gds") else cell.geometry
            messages += [cell, body]
            for pin in body.pins:
                messages += [pin, pin.rect]
            if body is cell.geometry:
                for shape in body.shapes:
                    messages += [shape, shape.rect]
                messages += list(body.placements)
        for message in messages:
            message.MergeFromString(unknown)
        self.assertGreater(len(messages), 20)
        self.assertNotEqual(marked.SerializeToString(), library.SerializeToString())
        made = from_library(marked)
        _made_alike(self, made, _reference_from_library(marked))
        self.assertEqual(made.library("x"), library)

    def test_a_librarys_records_are_read_as_protobuf_parsed_them(self) -> None:
        # Fields that protobuf keeps unknown among a cell's records: a group
        # of no field's number; a record's number as a group, which isn't
        # its wire type; a group in a dummy; and groups nested 90 deep,
        # which protobuf's depth allows in a library. The making reads the
        # records of the message that protobuf parsed, as the Python did.
        dummy = _mosfet("D").SerializeToString() + _group(99, _tag(1, 0) + b"\x05")
        cases = {
            "a group of no field's": _group(1001, _tag(1, 0) + b"\x01"),
            "the dummies as a group": _group(4, _tag(1, 2) + _delimited(b"D")),
            "a reserved number as a group": _group(15, _tag(1, 2) + _delimited(b"m1")),
            "top to bottom as a group": _group(16, _tag(1, 0) + b"\x01"),
            "the abutting edges as a group": _group(21, _tag(1, 0) + b"\x01"),
            "the turned as a group": _group(22, _tag(1, 2) + _delimited(b"T")),
            "the shapes as a group": _group(1, _tag(1, 2) + _delimited(b"m1")),
            "a group in a dummy": _tag(4, 2) + _delimited(dummy),
            "groups 90 deep": _nested(90),
        }
        rng = random.Random(1209)
        leaf = _random_cell(rng, "leaf", [])
        top = _random_cell(rng, "top", [leaf, leaf])
        library = top.library("x")
        for name, unknown in cases.items():
            with self.subTest(name):
                marked = cell_pb2.Library()
                marked.CopyFrom(library)
                for cell in marked.cells:
                    cell.geometry.MergeFromString(unknown)
                self.assertNotEqual(marked, library)
                made = from_library(marked)
                _made_alike(self, made, _reference_from_library(marked))
                if name != "a group in a dummy":
                    self.assertEqual(made.library("x"), library)

    def test_a_wide_cell_is_made_and_a_name_placed_twice_refused(self) -> None:
        # 50,000 instances of one leaf: the making finds a name placed
        # already by its hash (`cell_library::Names`, whose count test is
        # the crate's), where `Cell.place` reads every instance before it.
        leaf = cell_pb2.Cell(name="leaf", geometry=cell_pb2.Geometry())
        placements = [
            cell_pb2.Placement(name=f"X{at}", cell="leaf", x=at) for at in range(50_000)
        ]

        def library() -> cell_pb2.Library:
            top = cell_pb2.Cell(
                name="top", geometry=cell_pb2.Geometry(placements=placements)
            )
            return cell_pb2.Library(cells=[top, leaf], top="top")

        made = from_library(library())
        self.assertEqual(
            [instance.name for instance in made.instances],
            [f"X{at}" for at in range(50_000)],
        )
        self.assertEqual(made.instances[-1].transform.x, 49_999)
        self.assertIs(made.instances[0].cell, made.instances[-1].cell)
        placements.append(cell_pb2.Placement(name="X7", cell="leaf"))
        with self.assertRaises(CellError) as raised:
            from_library(library())
        self.assertEqual(str(raised.exception), "top already has an instance X7")

    def test_a_deep_record_is_read_within_a_small_stack(self) -> None:
        # Groups 2,000 deep in a cell's records, which protobuf parses only
        # where its oversize option lifts its depth of 100, recursing as it
        # goes, as a thread of 128 KiB can't. The library is parsed on this
        # thread; the making, on the small one, parses nothing again.
        message = _upb_message()
        message.SetAllowOversizeProtos(True)
        try:
            leaf = _leaf()
            written = leaf.library("x")
            geometry = written.cells[0].geometry.SerializeToString() + _nested(2000)
            cell = _tag(1, 2) + _delimited(b"leaf") + _tag(2, 2) + _delimited(geometry)
            data = _tag(1, 2) + _delimited(cell) + _tag(2, 2) + _delimited(b"leaf")
            library = cell_pb2.Library.FromString(data)
        finally:
            message.SetAllowOversizeProtos(False)
        found: list[object] = []

        def make() -> None:
            try:
                found.append(from_library(library))
            except BaseException as error:  # noqa: BLE001
                found.append(error)

        size = threading.stack_size(128 * 1024)
        try:
            thread = threading.Thread(target=make)
            thread.start()
            thread.join()
        finally:
            threading.stack_size(size)
        (made,) = found
        self.assertIsInstance(made, Cell)
        _made_alike(self, cast(Cell, made), _reference_from_library(library))

    def test_an_external_cell_is_its_gds(self) -> None:
        external = Cell.from_gds("ext", b"\x00GDS", [Pin("p", "m1", Rect(0, 0, 1, 1))])
        self.assertEqual(external._proto_bytes(), _reference_proto(external))
        self.assertEqual(external.fingerprint(), _reference_fingerprint(external))
        external.external = cast(Any, ("not bytes", "ext"))
        with self.assertRaises(TypeError) as raised:
            external.proto()
        self.assertEqual(
            str(raised.exception),
            "a Cell's external must be None or a tuple of bytes and a str, not tuple",
        )

    def test_the_librarys_refusals_are_the_pythons(self) -> None:
        unknown = Cell("unknown")
        unknown.add("m1", Rect(0, 0, 1, 1), "", cast(Any, 9))
        unknown.freeze()
        with self.assertRaises(KeyError) as raised:
            unknown.library("x")
        self.assertEqual(raised.exception.args, (9,))
        with self.assertRaises(TypeError) as refused:
            unknown.library(cast(Any, None))
        self.assertEqual(str(refused.exception), "pdk must be a str, not NoneType")
        # Cells that place each other, which the Python's recursion never
        # left: a RecursionError, of the fingerprint and of the library.
        a, b = Cell("a"), Cell("b")
        a.freeze()
        b.freeze()
        a.instances.append(Instance("X", b, a))
        b.instances.append(Instance("X", a, b))
        self.assertEqual(list(a.cells()), ["a", "b"])
        with self.assertRaises(RecursionError):
            a.fingerprint()
        with self.assertRaises(RecursionError):
            a.library("x")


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
        65,535 paths, each cell encoded once, its shapes' sources merged
        once and its records read once (`Cell._records`), not once a path,
        by the library and by the fingerprint alike."""
        cell = _leaf()
        for level in range(15):
            parent = Cell(f"level{level}")
            parent.place("X1", cell)
            parent.place("X2", cell)
            parent.freeze()
            cell = parent
        read: list[str] = []
        records = Cell._records

        def counted(self: Cell) -> bytes:
            read.append(self.name)
            return records(self)

        names = sorted(["leaf", *(f"level{level}" for level in range(15))])
        with mock.patch.object(Cell, "_records", counted):
            library = cell.library("test")
            self.assertEqual(sorted(read), names)
            read.clear()
            cell.fingerprint()
            self.assertEqual(sorted(read), names)
        self.assertEqual(len(library.cells), 16)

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
        """Fill reads whether a placed cell is drawn top to bottom, and its
        strips, in its library, so two cells of one name and drawing that
        differ in either are two cells, whichever the parent places first."""

        def leaf(
            top_to_bottom: bool = False, strips: tuple[FillStripRecord, ...] = ()
        ) -> Cell:
            cell = Cell("leaf")
            cell.add("m1", Rect(0, 0, 100, 50), "a")
            cell.top_to_bottom = top_to_bottom
            cell.strips = list(strips)
            cell.freeze()
            return cell

        halves = (FillStripRecord("a", 0, 60), FillStripRecord("b", 60, 100))
        pairs = {
            "top to bottom": (leaf(), leaf(top_to_bottom=True)),
            "strips": (leaf(), leaf(strips=halves)),
            "a strip's axis": (
                leaf(strips=halves),
                leaf(strips=(FillStripRecord("a", 0, 60, axis_x=30), halves[1])),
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
        parent's library says to the extraction (the crate `turned`'s
        `standing`, whose plates turned_tests.rs checks) and its reference,
        which compares the leaf in its own frame, doesn't."""
        pdk = pdk_testing.load("gf180mcuD").descriptor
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
