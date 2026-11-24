"""The rows' declarations that a layout places, as the rows' placement's
request holds them (`native.declared`), and their normal form, by which a
test compares a stick diagram's declarations (Stick's expansion,
`stick_declarations`) with those that Python's API makes of rows written
in Python (proposals/done/stick_blocks.md, step 1).

`captured` records the declarations of each request that a layout makes
while it is open, and stops the layout at its first where it is asked to,
before anything is placed. `normal` writes two forms that say the same as
one: without the rows' sources, which stay out of equality as the rows'
declarations keep them (decisions/rows.md, "A row's declaration records
the line of code that made it"), and without gaps that are every one
`auto`, at least 0 nm, one between each two neighbours, which are none
stated, as `place_rows` and `place_frames` take omitted gaps. `same`
compares two in their normal form whole, as their messages' bytes, so that
every field is compared and a submessage set is not one unset."""

from __future__ import annotations

import re
from collections.abc import Iterator
from contextlib import contextmanager
from typing import Any
from unittest import mock

from ledare.layout.rows import declarations_pb2, native

Declarations = declarations_pb2.Declarations


class Stopped(Exception):
    """Stops a layout at its rows' placement's request (`captured`)."""


@contextmanager
def captured(*, stop: bool) -> Iterator[list[Declarations]]:
    """While open, the declarations of each request that a layout makes of
    the rows' placement, in order; where ``stop``, the first raises
    `Stopped` once recorded, which the caller catches."""
    made: list[Declarations] = []
    declared = native.declared

    def recorded(*args: Any, **kwargs: Any) -> Any:
        found = declared(*args, **kwargs)
        made.append(found.declarations)
        if stop:
            raise Stopped
        return found

    with mock.patch.object(native, "declared", recorded):
        yield made


def _rows(
    found: Declarations,
) -> Iterator[
    declarations_pb2.Transistors
    | declarations_pb2.Taps
    | declarations_pb2.Resistors
    | declarations_pb2.Capacitors
    | declarations_pb2.CapacitorUnits
    | declarations_pb2.Diodes
    | declarations_pb2.Instances
]:
    """Each row of ``found`` that has a source: of transistors, of taps,
    of resistors, of a capacitor, of capacitor units, of a diode and of
    cells."""
    for frame in found.frames:
        for row in frame.rows:
            kind = row.WhichOneof("row")
            if kind == "transistors":
                yield row.transistors
            elif kind == "taps":
                yield row.taps
            elif kind == "resistors":
                yield row.resistors
            elif kind == "capacitors":
                yield row.capacitors
            elif kind == "capacitor_units":
                yield row.capacitor_units
            elif kind == "diodes":
                yield row.diodes
            elif kind == "instances":
                yield row.instances


def normal(
    found: Declarations, source: re.Pattern[str] | None = None
) -> tuple[Declarations, list[str]]:
    """``found`` in its normal form: without its rows' sources, and without
    its gaps, a frame's or the frames', where they are one between each two
    neighbours and every one `auto`; and the rows whose source isn't of the
    form ``source``, by their names, where it is given."""
    copy = Declarations()
    copy.CopyFrom(found)
    others = []
    for row in _rows(copy):
        if source is not None and not source.fullmatch(row.source):
            others.append(f"{_name(row)}: {row.source!r}")
        row.ClearField("source")
    for frame in copy.frames:
        _auto(frame.gaps, len(frame.rows))
    _auto(copy.gaps, len(copy.frames))
    return copy, others


def _name(
    row: declarations_pb2.Transistors
    | declarations_pb2.Taps
    | declarations_pb2.Resistors
    | declarations_pb2.Capacitors
    | declarations_pb2.CapacitorUnits
    | declarations_pb2.Diodes
    | declarations_pb2.Instances,
) -> str:
    """A row's name, a passive row's or a row of cells' where it is a
    str."""
    if isinstance(row, declarations_pb2.Transistors | declarations_pb2.Taps):
        return row.name
    return row.name.str if row.name.WhichOneof("value") == "str" else repr(row.name)


def _auto(gaps: Any, between: int) -> None:
    """``gaps``, of ``between`` neighbours, cleared where they are one
    between each two and every one `auto`, as if none were stated."""
    if len(gaps) == between - 1 and all(
        g.WhichOneof("gap") == "at_least" and g.at_least == 0 for g in gaps
    ):
        del gaps[:]


def same(a: Declarations, b: Declarations) -> bool:
    """Whether two declarations in their normal form are one, every field
    and every submessage's presence."""
    return a.SerializeToString(deterministic=True) == b.SerializeToString(
        deterministic=True
    )
