"""The parts that the conversions of the lowering's messages share
(messages.py, and those of the room's request and the failures): a shape and
a rectangle read back, an enum's number and its value, a mapping and a set
read back, and a message's field of a message set, required or read through
another module's conversion. Each refusal is a ValueError that names the
field, as lowering.proto's conversions refuse what the records can't hold."""

from __future__ import annotations

from collections.abc import Callable, Iterable, Mapping
from types import MappingProxyType

from google.protobuf.message import Message

from ic.ledare.layout import cell_pb2
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.routing.graph_messages import Unheld
from ic.ledare.layout.routing.lowering import rows_messages


def shape_of(message: cell_pb2.Shape, field: str) -> Shape:
    """The shape that ``message``, ``field``, holds: refused where its
    rectangle is unset or empty, or its source is a value that cell.proto
    doesn't know."""
    required(message, "rect", field)
    return rows_messages.shape_of_message(message, field)


def rect_of(message: cell_pb2.Rect, field: str) -> Rect:
    """The rectangle that ``message``, ``field``, holds: refused where it is
    empty."""
    try:
        return Rect.of(message)
    except ValueError as error:
        raise ValueError(f"{field}: {error}") from None


def present(field: Message, value: Message) -> None:
    """``field``, a message's field of a message, set to a copy of
    ``value``, and set even where ``value`` is empty."""
    field.MergeFrom(value)
    field.SetInParent()


def required(message: Message, name: str, field: str) -> None:
    """Refuse ``message``, ``field``, where its field ``name``, a message
    that a record requires, is unset."""
    if not message.HasField(name):
        raise ValueError(f"{field}.{name}: unset")


def nested[M, T](field: str, convert: Callable[[M], T], message: M) -> T:
    """``convert`` of ``message``, another module's conversion, its
    refusal after ``field``, which holds it."""
    try:
        return convert(message)
    except ValueError as error:
        raise ValueError(f"{field}: {error}") from None


def number_of[K, E: int](mapping: Mapping[K, E], value: K, what: str) -> E:
    """``value``'s number in ``mapping``, its enum's: refused where
    ``mapping`` holds no such value, naming it as ``what``, a word that the
    enum doesn't hold (`graph_messages.Unheld`)."""
    if value not in mapping:
        known = ", ".join(repr(k) for k in mapping)
        raise Unheld(f"{what} {value!r}: not one of {known}")
    return mapping[value]


def value_of[K, E: int](mapping: Mapping[K, E], number: int, field: str) -> K:
    """The value of ``mapping`` whose enum number is ``number``: refused
    where it is UNSPECIFIED (0) or unknown."""
    for value, known in mapping.items():
        if known == number:
            return value
    unknown = "unspecified" if number == 0 else f"unknown value {number}"
    raise ValueError(f"{field}: {unknown}")


def unique[K, V](field: str, items: Iterable[tuple[K, V]]) -> Mapping[K, V]:
    """``items`` as a read-only mapping, in their order: refused where a
    key comes twice."""
    found: dict[K, V] = {}
    for key, value in items:
        if key in found:
            raise ValueError(f"{field}: {key!r} comes twice")
        found[key] = value
    return MappingProxyType(found)


def members[T](
    field: str, items: Iterable[T], shown: Callable[[T], str] = repr
) -> frozenset[T]:
    """``items`` as a set: refused where a member comes twice, which
    ``shown`` writes, its repr unless that would differ from one process to
    another, as a set of strs' does, ordered by their hashes."""
    found: set[T] = set()
    for item in items:
        if item in found:
            raise ValueError(f"{field}: {shown(item)} comes twice")
        found.add(item)
    return frozenset(found)
