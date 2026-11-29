# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Declarations messages that Stick's front end never writes, for the
tests that hold a reader of a message whole to `Layout.place_declarations`
(rows/from_message_test.py, ledare/layout/draw/draw_test.py): an inverter's
rows (`testing.INVERTER`), as `native.declarations` writes them, each with
a change, of a value of a type that rows/from_message.py refused, or unset,
which it gave a default, of a source given as "", or of fields that the
schema doesn't know."""

from __future__ import annotations

from collections.abc import Callable
from typing import Any

from ledare.layout.rows import declarations_pb2 as d

# A change of a message, whose result is dropped.
Change = Callable[[d.Declarations], object]


def _unknown(*messages: Any) -> None:
    """Each of `messages` given a field that its schema doesn't know."""
    for message in messages:
        message.MergeFromString(b"\xf8\x07\x01")


def _transistors(declarations: d.Declarations, k: int = 1) -> d.Transistors:
    return declarations.frames[0].rows[k].transistors


def _taps(declarations: d.Declarations, k: int = 0) -> d.Taps:
    return declarations.frames[0].rows[k].taps


def _framed(declarations: d.Declarations) -> None:
    """The inverter's rows in two frames side by side: f, its tap of vdd
    and MP, and g, MN and its tap of vss."""
    first = declarations.frames[0]
    first.name = "f"
    second = declarations.frames.add(name="g")
    second.rows.extend(first.rows[2:])
    del first.rows[2:]


def _other(repr_: str) -> d.Value:
    return d.Value(other=d.Other(repr=repr_, truthy=True))


def _set(field: str, value: d.Value, *, taps: bool = False) -> Change:
    def change(declarations: d.Declarations) -> None:
        row = _taps(declarations) if taps else _transistors(declarations)
        getattr(row, field).CopyFrom(value)

    return change


def _unset(field: str, *, taps: bool = False) -> Change:
    def change(declarations: d.Declarations) -> None:
        row = _taps(declarations) if taps else _transistors(declarations)
        row.ClearField(field)

    return change


def _all(*changes: Change) -> Change:
    def change(declarations: d.Declarations) -> None:
        for each in changes:
            each(declarations)

    return change


# Each change of the inverter's message, by what the message then holds.
MESSAGES: dict[str, Change] = {
    "the inverter's rows": lambda _: None,
    "an sd of none": _unset("sd"),
    "an sd of another word": _set("sd", d.Value(str="sideways")),
    "an sd of an int": _set("sd", d.Value(int=3)),
    "an sd of no type that a row takes": _set("sd", _other("X")),
    "an sd of a tuple holding one": _set(
        "sd",
        d.Value(
            tuple=d.Values(
                items=[
                    d.Value(int=1),
                    d.Value(list=d.Values(items=[_other("A")])),
                    _other("B"),
                ]
            )
        ),
    ),
    "a rail's width of a str": _set("rail_width", d.Value(str="x"), taps=True),
    "a rail's width and contact rows of strs": _all(
        _set("rail_width", d.Value(str="x"), taps=True),
        _set("contact_rows", d.Value(str="y"), taps=True),
    ),
    "contact rows of a bool": _set("contact_rows", d.Value(bool=True), taps=True),
    "contact rows unset": _unset("contact_rows", taps=True),
    "dummies of a str": _set("dummies", d.Value(str="x")),
    "dummies and butted unset": _all(_unset("dummies"), _unset("butted")),
    "butted of an int": _set("butted", d.Value(int=2)),
    "a gap of no gap": lambda m: m.frames[0].gaps.add(other=d.Value(str="x")),
    "a gap of nothing": lambda m: m.frames[0].gaps.add(),
    "a gap at least below 0": lambda m: m.frames[0].gaps.add(at_least=-1),
    "a stated gap at least below 0": lambda m: m.frames[0].gaps.add(
        at_least=-1, source="inverter.stk:7"
    ),
    "a gap between frames of one frame": lambda m: m.gaps.add(nm=3),
    "an alignment of one frame": lambda m: m.align.CopyFrom(d.Value(str="top")),
    "a row of no declaration": lambda m: m.frames[0].rows.add(other=d.Value(int=1)),
    "a row of nothing": lambda m: m.frames[0].rows.add(),
    "no frames": lambda m: m.ClearField("frames"),
    "a frame that is no frame": lambda m: (
        setattr(m.frames[0], "name", "f"),
        m.frames.add(other=True),
    ),
    "frames of no alignment": _framed,
    "frames of an alignment of an int": lambda m: (
        _framed(m),
        m.align.CopyFrom(d.Value(int=5)),
    ),
    "frames aligned at a list of rows": lambda m: (
        _framed(m),
        m.align.CopyFrom(
            d.Value(list=d.Values(items=[d.Value(str="line2"), d.Value(str="line5")]))
        ),
    ),
    "a frame's gap of nothing": lambda m: (_framed(m), m.frames[0].gaps.add()),
    "a frame's row of a bool's sd": lambda m: (
        _framed(m),
        _transistors(m).sd.CopyFrom(d.Value(bool=True)),
    ),
    "a gap between frames read before a row": lambda m: (
        _framed(m),
        m.gaps.add(),
        _transistors(m).sd.CopyFrom(d.Value(int=3)),
    ),
    "a row that its constructor refuses before one read wrong": lambda m: (
        _taps(m).contact_rows.CopyFrom(d.Value(int=0)),
        _transistors(m).sd.CopyFrom(d.Value(int=3)),
    ),
    "a row of a source given as empty": lambda m: setattr(
        _transistors(m), "source", ""
    ),
    "a row of a source given as empty that its constructor refuses": lambda m: (
        setattr(_taps(m), "source", ""),
        _taps(m).contact_rows.CopyFrom(d.Value(int=0)),
    ),
    "fields of no name at each level": lambda m: (
        _framed(m),
        m.align.CopyFrom(
            d.Value(tuple=d.Values(items=[d.Value(str="line2"), d.Value(str="line5")]))
        ),
        m.frames[0].gaps.add(at_least=0, source="inverter.stk:3"),
        m.gaps.add(at_least=0, source="inverter.stk:4"),
        _unknown(
            m,
            m.frames[0],
            m.frames[1],
            m.frames[0].gaps[0],
            m.gaps[0],
            m.frames[0].rows[1],
            _transistors(m),
            _transistors(m).sd,
            _taps(m),
            m.align,
        ),
    ),
    "a meet and a fill group with fields of no name": lambda m: (
        m.meets.add().a.CopyFrom(d.PinSet(row="line2", net="vdd")),
        m.fill_groups.add(instances=["MP"]),
        _unknown(m.meets[0], m.fill_groups[0]),
    ),
}

# How many of the messages Python places: the inverter's rows, its contact
# rows unset, its dummies and butting unset, its frames aligned at a list of
# rows' names, a row of a source given as empty, and fields of no name.
PLACED = 6
