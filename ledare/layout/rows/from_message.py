# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The rows' declarations of a `ledare.rows.Declarations` message
(rows/declarations.proto) as Python's API makes them, which
`Layout.place_declarations` places as `place_rows` or `place_frames`
places those that a layout writes: a row of transistors and of taps, a
ring's taps, a row of resistors, of a capacitor, of capacitor units, of a
diode or of cells, a frame, the
gaps and the alignment; and the meets between rows of cells, which
Python's declarations don't hold, as their messages, which
`Layout.place_declarations` puts in the placement's request beside the
rows. A stick diagram's declarations are such a message, which
Stick's expansion writes (`stick_declarations`), and which the rows'
placement reads in place of a layout's Python
(proposals/done/stick_blocks.md, step 1).

Each declaration keeps its message's source, the diagram's place
(`mirror_bank.stk:12`), which the rows' messages then name, or none where
the message has none. A message may hold an argument of any type as it was
given (`Value`), or an item that is no declaration, as Python's API may be
handed them; what Python's declarations can't hold is a `RowsError` here,
which names it, and the rest the rows' placement checks as it checks a
layout's.
"""

from __future__ import annotations

from dataclasses import dataclass
from typing import Literal

from ledare.layout.rows import declarations_pb2
from ledare.layout.rows.declarations import (
    RowsError,
    Sd,
    Taps,
    Transistors,
)
from ledare.layout.rows.native import (
    Capacitors,
    CapacitorUnits,
    Diodes,
    Frame,
    Instances,
    Native,
    Resistors,
)
from ledare.layout.rows.placed import Align, AtLeast, Gap

__all__ = ["Declared", "declared"]


@dataclass(frozen=True)
class Declared:
    """The rows of a message as `place_rows` takes them, ``rows`` with
    ``gaps`` between them, where it holds one frame of no name; or else
    ``frames`` as `place_frames` takes them, with ``gaps`` between them and
    aligned as ``align`` says; and the message's ``meets`` between rows of
    cells and its ``fill_groups``, as given, which only the rows' placement
    reads, as it reads ``images``, the row images of the frame of
    ``rows`` (`DeclaredFrame.images`; each `Frame` holds its own)."""

    rows: tuple[Native, ...] | None
    frames: tuple[Frame, ...] | None
    gaps: tuple[Gap, ...]
    align: Align | None
    meets: tuple[declarations_pb2.Meet, ...] = ()
    fill_groups: tuple[declarations_pb2.FillGroup, ...] = ()
    images: tuple[declarations_pb2.RowImage, ...] = ()
    align_links: tuple[declarations_pb2.AlignLink, ...] = ()


def declared(message: declarations_pb2.Declarations) -> Declared:
    """The rows that ``message`` declares, as Python's API makes them: one
    frame of no name is `place_rows`'s, every other frame
    `place_frames`'s, with its name. Its meets between rows of cells, and
    its groups of their instances whose fill exclusions merge
    (`fill_groups`), and each frame's row images (`images`), are given as
    they are, each a copy, so that what
    changes the message after changes none of them: only the rows'
    placement places a meet, and checks it, after its source, as
    `place_rows` does, and keeps no fill marker's space within a group. A
    declaration's source given as "" is none, as an unset one is, where its
    constructor would put its caller's line, one of Ledare's own, in its
    place; the rows step reads it so too (rows/from_message.rs). A
    `RowsError` for what Python's declarations can't hold."""
    meets = tuple(_copied(m) for m in message.meets)
    groups = tuple(_group(g) for g in message.fill_groups)
    frames = list(message.frames)
    gaps = tuple(_gap(g, "the frames' gaps") for g in message.gaps)
    if len(frames) == 1 and not frames[0].name and not frames[0].other:
        if message.HasField("align") or message.align_links or message.gaps:
            raise RowsError(
                "the rows of one frame of no name, place_rows's, have no gaps "
                "between frames and no alignment"
            )
        return Declared(
            _rows(frames[0]),
            None,
            _frame_gaps(frames[0]),
            None,
            meets,
            groups,
            _images(frames[0]),
        )
    placed = []
    for i, frame in enumerate(frames):
        if frame.other:
            raise RowsError(f"frames[{i}] is no frame")
        placed.append(
            Frame(frame.name, _rows(frame), _frame_gaps(frame), _images(frame))
        )
    if message.align_links:
        if message.HasField("align"):
            raise RowsError("the frames' align and align_links cannot both be set")
        links = tuple(_align_link(link) for link in message.align_links)
        return Declared(None, tuple(placed), gaps, None, meets, groups, (), links)
    return Declared(None, tuple(placed), gaps, _align(message), meets, groups)


def _align_link(
    link: declarations_pb2.AlignLink,
) -> declarations_pb2.AlignLink:
    found = declarations_pb2.AlignLink()
    found.CopyFrom(link)
    return found


def _copied(meet: declarations_pb2.Meet) -> declarations_pb2.Meet:
    found = declarations_pb2.Meet()
    found.CopyFrom(meet)
    return found


def _group(group: declarations_pb2.FillGroup) -> declarations_pb2.FillGroup:
    found = declarations_pb2.FillGroup()
    found.CopyFrom(group)
    return found


def _images(
    frame: declarations_pb2.DeclaredFrame,
) -> tuple[declarations_pb2.RowImage, ...]:
    """The row images of ``frame``, each a copy."""
    found = []
    for image in frame.images:
        copied = declarations_pb2.RowImage()
        copied.CopyFrom(image)
        found.append(copied)
    return tuple(found)


def _frame_gaps(frame: declarations_pb2.DeclaredFrame) -> tuple[Gap, ...]:
    where = f"frame {frame.name!r}'s gaps" if frame.name else "the rows' gaps"
    return tuple(_gap(g, where) for g in frame.gaps)


def _rows(frame: declarations_pb2.DeclaredFrame) -> tuple[Native, ...]:
    return tuple(_row(row, frame.name, i) for i, row in enumerate(frame.rows))


def _row(row: declarations_pb2.DeclaredRow, frame: str, index: int) -> Native:
    where = f"frame {frame!r}'s rows[{index}]" if frame else f"rows[{index}]"
    kind = row.WhichOneof("row")
    if kind == "transistors":
        found = row.transistors
        return Transistors(
            tuple(found.left),
            tuple(found.right.names) if found.HasField("right") else None,
            sd=_sd(found.sd, where),
            dummies=_int(found.dummies, 0, f"{where}'s dummies"),
            name=found.name,
            marks=tuple(found.marks),
            butted=_bool(found.butted, f"{where}'s butted"),
            source=found.source or None,
        )
    if kind == "taps":
        taps = row.taps
        return Taps(
            taps.net,
            name=taps.name,
            rail_width=_optional_int(taps.rail_width, f"{where}'s rail_width"),
            contact_rows=_int(taps.contact_rows, 1, f"{where}'s contact_rows"),
            width=_optional_int(taps.width, f"{where}'s width"),
            ring=taps.ring,
            around=taps.around,
            source=taps.source or None,
        )
    if kind == "resistors":
        resistors = row.resistors
        return Resistors(
            tuple(resistors.left),
            tuple(resistors.right.names) if resistors.HasField("right") else None,
            _str(resistors.name, f"{where}'s name"),
            _tap(resistors.tap, where),
            _names(resistors.flipped, f"{where}'s flipped"),
            tuple((t.instance, t.degrees) for t in resistors.turned),
            source=resistors.source or None,
        )
    if kind == "capacitors":
        capacitors = row.capacitors
        return Capacitors(
            tuple(capacitors.names),
            _str(capacitors.name, f"{where}'s name"),
            _side(capacitors.contacts, where),
            tuple((t.instance, t.degrees) for t in capacitors.turned),
            source=capacitors.source or None,
        )
    if kind == "capacitor_units":
        units = row.capacitor_units
        return CapacitorUnits(
            tuple(units.places),
            _str(units.name, f"{where}'s name"),
            _legs(units.legs, where),
            tuple((t.instance, t.degrees) for t in units.turned),
            tuple(units.right.names) if units.HasField("right") else None,
            source=units.source or None,
        )
    if kind == "diodes":
        diodes = row.diodes
        return Diodes(
            tuple(diodes.names),
            _str(diodes.name, f"{where}'s name"),
            source=diodes.source or None,
        )
    if kind == "instances":
        cells = row.instances
        return Instances(
            tuple(cells.left),
            tuple(cells.right.names) if cells.HasField("right") else None,
            _str(cells.name, f"{where}'s name"),
            tuple(cells.mirrored),
            tuple((t.instance, t.degrees) for t in cells.turned),
            source=cells.source or None,
        )
    raise RowsError(f"{where} is no row's declaration")


def _value(value: declarations_pb2.Value) -> object:
    """``value`` as Python gave it, where Python's types hold it: None for
    unset, a bool, an int, a str, or a tuple or list of those."""
    kind = value.WhichOneof("value")
    if kind is None:
        return None
    if kind in ("bool", "int", "str"):
        return getattr(value, kind)
    if kind == "tuple":
        return tuple(_value(v) for v in value.tuple.items)
    if kind == "list":
        return [_value(v) for v in value.list.items]
    raise RowsError(f"{value.other.repr}: a value of no type that a row takes")


def _int(value: declarations_pb2.Value, default: int, what: str) -> int:
    found = _value(value)
    if found is None:
        return default
    if isinstance(found, bool) or not isinstance(found, int):
        raise RowsError(f"{what} is {found!r}, not an int")
    return found


def _optional_int(value: declarations_pb2.Value, what: str) -> int | None:
    found = _value(value)
    if found is not None and (isinstance(found, bool) or not isinstance(found, int)):
        raise RowsError(f"{what} is {found!r}, not an int")
    return found


def _bool(value: declarations_pb2.Value, what: str) -> bool:
    found = _value(value)
    if found is None:
        return False
    if not isinstance(found, bool):
        raise RowsError(f"{what} is {found!r}, not a bool")
    return found


def _str(value: declarations_pb2.Value, what: str) -> str:
    found = _value(value)
    if not isinstance(found, str):
        raise RowsError(f"{what} is {found!r}, not a str")
    return found


def _names(value: declarations_pb2.Value, what: str) -> tuple[str, ...]:
    found = _value(value)
    if found is None:
        return ()
    if isinstance(found, str):
        return (found,)
    if isinstance(found, (tuple, list)) and all(isinstance(n, str) for n in found):
        return tuple(str(n) for n in found)
    raise RowsError(f"{what} is {found!r}, not a collection of names")


def _sd(value: declarations_pb2.Value, where: str) -> Sd:
    found = _value(value)
    if found == "up":
        return "up"
    if found == "down":
        return "down"
    raise RowsError(f"{where}'s sd is {found!r}, not 'up' or 'down'")


def _side(value: declarations_pb2.Value, where: str) -> Literal["left", "right"]:
    found = _value(value)
    if found == "left":
        return "left"
    if found == "right":
        return "right"
    raise RowsError(f"{where}'s contacts is {found!r}, not 'left' or 'right'")


def _tap(value: declarations_pb2.Value, where: str) -> Literal["down", "up"]:
    found = _value(value)
    if found == "down":
        return "down"
    if found == "up":
        return "up"
    raise RowsError(f"{where}'s tap is {found!r}, not 'down' or 'up'")


def _legs(value: declarations_pb2.Value, where: str) -> Literal["down", "up"]:
    found = _value(value)
    if found == "down":
        return "down"
    if found == "up":
        return "up"
    raise RowsError(f"{where}'s legs is {found!r}, not 'down' or 'up'")


def _gap(gap: declarations_pb2.StatedGap, where: str) -> Gap:
    """`gap` as Python's placement takes it: a pinned gap in nm, or at least
    one (`AtLeast`). A RowsError where it is no gap, or at least a length
    below 0, which `AtLeast` refuses, after its statement's place where a
    statement states it (`StatedGap.source`), as the rows' crate refuses it
    of the same message (rows/messages.rs, `gaps_declared`)."""
    kind = gap.WhichOneof("gap")
    if kind == "nm":
        return gap.nm
    if kind == "at_least":
        try:
            return AtLeast(gap.at_least)
        except RowsError as error:
            if not gap.source:
                raise
            raise RowsError(f"{gap.source}: {error}") from error
    raise RowsError(f"{where}: {_value(gap.other)!r} is no gap")


def _align(message: declarations_pb2.Declarations) -> Align:
    found = _value(message.align)
    if found == "top":
        return "top"
    if found == "bottom":
        return "bottom"
    if isinstance(found, (tuple, list)) and all(isinstance(n, str) for n in found):
        return tuple(str(n) for n in found)
    raise RowsError(f"the frames' align is {found!r}: 'top', 'bottom' or rows' names")
