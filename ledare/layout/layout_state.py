"""Every field of a `Layout`, whatever its fields, as a value that compares
equal where nothing in them changed (`state`): for tests that hold a step
that fails to leaving the layout exactly as it was given
(`Layout.transaction`), so that a field that a later change adds or writes is
compared too, unnamed.

A field's value is read whole: its lists, tuples, dicts and sets item by
item, in their order; a dataclass, one of the extension's values (`Shape`,
`Pin`, `Rect`, `Transform`), by the fields that it matches by, a `Cell` and
an `Instance`, whose geometry is the extension's, by their fields, as their
objects' were read, a cell's lists as lists, or
the layout's own state, the extension's (`DrawState`, `DrawRows`), by its fields, or
any object with fields, field by field, each object once, a second visit
read as a reference to the first; a message
by its deterministic bytes; every cell whole. A value that has no fields to
read, a function, an extension's object or an `object()`, is read by its
identity. The inputs that hold caches, which reading them fills, are read by
the messages that they are made of, without the caches: the PDK by its
descriptor, the schematic by its package, the children by their libraries,
and the cells that they made of them whole, and the rules (`Tech`) by theirs,
with the layout's own options (`least_rows`), so that a draw that wrote to
any of them, a rule of the PDK's or a child's cell among them, is compared
too.
"""

from __future__ import annotations

import dataclasses
import enum

from google.protobuf.message import Message

from ledare.layout import _core
from ledare.layout.cell import Cell, Instance, Instances, Pin, Pins, Shape, Shapes
from ledare.layout.child_cells import ChildCells
from ledare.layout.geometry import Rect, Transform
from ledare.layout.layout import Layout
from ledare.layout.tech import Tech
from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Block

# The extension's values, whose fields are their `__match_args__`.
_VALUES = (Shape, Pin, Rect, Transform)


def state(layout: Layout) -> object:
    """`layout`'s every field, as a value that compares equal where nothing
    in them changed."""
    return _value(layout, {})


def _bytes(message: Message) -> bytes:
    return message.SerializeToString(deterministic=True)


def _value(value: object, seen: dict[int, int]) -> object:
    if value is None or isinstance(value, (bool, int, float, str, bytes, enum.Enum)):
        return value
    if isinstance(value, Message):
        return (type(value).__name__, _bytes(value))
    if isinstance(value, Pdk):
        return ("Pdk", _bytes(value.descriptor))
    if isinstance(value, Block):
        return ("Block", _bytes(value.package))
    if isinstance(value, ChildCells):
        return (
            "ChildCells",
            tuple(_bytes(child.library) for child in value),
            tuple(_value(cell, seen) for cell in value._made.values()),
        )
    if isinstance(value, Tech):
        return ("Tech", _bytes(value.rules), frozenset(value.least_rows))
    if isinstance(value, (list, tuple, Shapes, Instances, Pins)):
        return (type(value).__name__, tuple(_value(item, seen) for item in value))
    if isinstance(value, dict):
        return (
            "dict",
            tuple((_value(k, seen), _value(v, seen)) for k, v in value.items()),
        )
    if isinstance(value, (set, frozenset)):
        return (type(value).__name__, frozenset(_value(item, seen) for item in value))
    if id(value) in seen:
        return ("seen", seen[id(value)])
    seen[id(value)] = len(seen)
    if isinstance(value, _VALUES):
        return (
            type(value).__name__,
            tuple(_value(getattr(value, name), seen) for name in value.__match_args__),
        )
    if isinstance(value, Cell):
        # Its geometry, the extension's, and its records, its `__dict__`,
        # read apart, so that a record named as a field of its geometry
        # hides none of it.
        geometry = {
            "name": value.name,
            "shapes": value.shapes,
            "instances": value.instances,
            "pins": value.pins,
            "frozen": value.frozen,
        }
        return ("Cell", _value(geometry, seen), _value(vars(value), seen))
    if isinstance(value, _core.DrawState):
        # The layout's own state, the extension's, by its fields
        # (`DrawState.fields`): the statements stated, and what the layout
        # states of itself and what its lowerings brought.
        return ("DrawState", _value(value.fields(), seen))
    if isinstance(value, _core.DrawRows):
        # The rows as placed and what placing them again needs, the
        # extension's, by their fields (`DrawRows.fields`).
        return ("DrawRows", _value(value.fields(), seen))
    if isinstance(value, Instance):
        # Its fields, read as they were while it was a Python object.
        fields = {
            "name": value.name,
            "cell": value.cell,
            "transform": value.transform,
            "_parent": value._parent,
        }
        return ("Instance", _value(fields, seen))
    if dataclasses.is_dataclass(value) and not isinstance(value, type):
        return (
            type(value).__name__,
            tuple(
                _value(getattr(value, f.name), seen) for f in dataclasses.fields(value)
            ),
        )
    fields = getattr(value, "__dict__", None)
    if fields is None:
        return ("identity", type(value).__name__, id(value))
    return (type(value).__name__, _value(fields, seen))
