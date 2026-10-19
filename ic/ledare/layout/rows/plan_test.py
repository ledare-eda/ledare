"""Tests the plan's types: segments and their labels, conversion to and from
the proto, the edits and their errors, sources, `describe`, how a
PlanError renders validation's problems, and the items that blocks write
their rows as, with their sources."""

from __future__ import annotations

import dataclasses
import functools
import inspect
import itertools
import linecache
import pickle
import re
import typing
import unittest
from collections.abc import Iterator
from types import FrameType
from typing import Any, cast

from google.protobuf import descriptor_pb2, text_format
from google.protobuf.descriptor import Descriptor, EnumDescriptor
from google.protobuf.message import Message

from ic.ledare.layout.rows import RowsError, plan, plan_pb2
from ic.ledare.layout.rows.plan import (
    Channel,
    Crossing,
    CrossingPlace,
    Group,
    Item,
    PartialRow,
    PlanError,
    Port,
    Problem,
    RowsPlan,
    Seg,
    Taps,
    Transistors,
    Twins,
    cell_of,
    columns_from_proto,
    crossing,
    from_proto,
    group,
    grouped,
    pins_from_proto,
    reach_from_proto,
    row,
    rows_of,
    segs,
    style_from_proto,
    tap,
    to_proto,
    tracks,
)


def _here(offset: int = 0) -> str:
    """This file's name and the line of the call, `offset` lines on: the
    source of a statement made there."""
    frame = inspect.currentframe()
    assert frame is not None and frame.f_back is not None
    return f"plan_test.py:{frame.f_back.f_lineno + offset}"


# The inverter's plan, which draws what its picture draws.
INVERTER = RowsPlan(
    rows=(
        Taps("vdd"),
        Transistors(("MP",), sd="up"),
        Transistors(("MN",), sd="down"),
        Taps("vss"),
    ),
    twins=(),
    crossings=(),
    ports=(
        Port("a", reach="full"),
        Port("y", reach="full"),
        Port("vdd", reach="full"),
        Port("vss", reach="full"),
    ),
    columns=segs("a vdd vss y"),
    channels=(
        tracks(),  # above vdd's taps
        tracks("y"),  # MP's drain
        tracks("a"),  # the gates
        tracks("y"),  # MN's drain
        tracks(),  # below vss's taps
    ),
)

# The OTA's plan (`ic/blocks/ota`), as the generator makes it from its
# picture on both PDKs.
OTA = RowsPlan(
    rows=(
        Taps("vdd"),
        Transistors(("M3",), ("M4",), sd="up"),
        Transistors(("M1",), ("M2",), sd="up"),
        Transistors(("M5", "M6"), ("M6", "M5"), sd="down"),
        Taps("vss"),
    ),
    twins=(Twins("out", "x"),),
    crossings=(),
    ports=(
        Port("inp", reach="full"),
        Port("inn", reach="full"),
        Port("out", reach="full"),
        Port("ibias", reach="full"),
        Port("vdd", reach="full"),
        Port("vss", reach="full"),
    ),
    columns=segs("inn out ibias vdd vss tail"),
    channels=(
        tracks(),
        tracks("x out"),
        tracks("tail x out"),
        tracks("inp ibias inn"),
        tracks("tail ibias"),
        tracks(),
    ),
)

# A plan of testing.QUAD, whose pair's drains (o1, o2) and gates (i1, i2)
# cross the axis: its turning and tracks as the rows engine draws it on
# GF180MCU, with bands, a placing order of the columns, the inputs crossing
# between the quad's rows, the outputs' pins on both sides, the ports'
# reaches and a dummy at each end of the tail's row chosen for the test.
QUAD = RowsPlan(
    rows=(
        Taps("vdd"),
        Transistors(("M3",), ("M4",), sd="down"),
        Transistors(("M1", "M2"), ("M1", "M2"), sd="up"),
        Transistors(("M2", "M1"), ("M2", "M1"), sd="up"),
        Transistors(("M0",), ("M0",), sd="down", dummies=1),
        Taps("vss"),
    ),
    twins=(),
    crossings=(
        Crossing("i1", "i2", style="four_tracks", pins="one", channel=3),
        Crossing("o1", "o2", style="four_tracks", pins="both"),
    ),
    ports=(
        Port("i1", reach="bottom"),
        Port("i2", reach="bottom"),
        Port("o1", reach="top"),
        Port("o2", reach="top"),
        Port("b", reach="full"),
        Port("bias", reach="full"),
        Port("vdd", reach="full"),
        Port("vss", reach="full"),
    ),
    columns=segs("i1(L) i1(R) o1(L) o1(R) t vdd vss bias b"),
    channels=(
        tracks(),
        tracks("b"),
        tracks("t / vdd / o1(R) o2(L) o1(L) o2(R)"),
        tracks("t o1(L) o1(R) o2(L) o2(R) / i1(L) i2(R) i1(R) i2(L)"),
        tracks("bias i1(R) i2(L) i1(L) i2(R)"),
        tracks("t"),
        tracks(),
    ),
)

# QUAD's plan with its loads and its quad in a group, "core", and the
# quad's two rows in a group inside it, "quad", whose columns are clear:
# the cell's rows, channels, crossings and columns are QUAD's.
GROUPED = dataclasses.replace(
    QUAD,
    rows=(
        Taps("vdd"),
        Group(
            "core",
            (
                Transistors(("M3",), ("M4",), sd="down"),
                Group(
                    "quad",
                    (
                        Transistors(("M1", "M2"), ("M1", "M2"), sd="up"),
                        Transistors(("M2", "M1"), ("M2", "M1"), sd="up"),
                    ),
                    extent="shared",
                    columns="clear",
                ),
            ),
            extent="shared",
            columns="any",
        ),
        Transistors(("M0",), ("M0",), sd="down", dummies=1),
        Taps("vss"),
    ),
)

# A plan that the types allow but that no rows could have: a row without
# devices, nets without names, devices whose names have a line break, a
# carriage return and a NUL, a channel too many, segments that labels can't
# name, an empty band, columns of tracks across the axis, and a port
# without a name.
ODD = RowsPlan(
    rows=(
        Taps(""),
        Transistors((), sd="up"),
        Transistors((), ("M1\n", "M2\r\x00"), sd="down"),
    ),
    twins=(Twins("", ""),),
    crossings=(Crossing("", "", style="four_tracks", pins="one"),),
    ports=(Port("", reach="full"),),
    columns=(Seg("a b"), Seg("", "X"), Seg("q", "X")),
    channels=(
        Channel(((), (Seg("q", "X"),))),
        Channel(((Seg("a(L)"),),)),
        tracks("q(X)"),
        tracks(),
        tracks(),
    ),
)

# One plan of each kind; `odd` isn't valid.
PLANS = {
    "inverter": INVERTER,
    "ota": OTA,
    "quad": QUAD,
    "two_tracks": dataclasses.replace(
        QUAD,
        crossings=(
            dataclasses.replace(QUAD.crossings[0], style="two_tracks"),
            QUAD.crossings[1],
        ),
    ),
    "grouped": GROUPED,
    "odd": ODD,
}

# Each test plan as a message holds it, in text, a statement per line,
# checked by hand against plan.proto: rows and channels from the top down,
# crossings from the lowest up, ports as listed, columns in placing order,
# each channel's
# bands from the bottom up, a segment's part by name. So that a change of
# what a stored plan means fails, even one that to_proto and from_proto
# make alike. Text names fields and enum values; NUMBERS pins the numbers
# by which the binary form names them.
STORED = {
    "inverter": """
        rows { tap: "vdd" }
        rows { transistors { left: "MP" sd: SD_UP } }
        rows { transistors { left: "MN" sd: SD_DOWN } }
        rows { tap: "vss" }
        ports { net: "a" reach: FULL }
        ports { net: "y" reach: FULL }
        ports { net: "vdd" reach: FULL }
        ports { net: "vss" reach: FULL }
        columns { net: "a" part: WHOLE }
        columns { net: "vdd" part: WHOLE }
        columns { net: "vss" part: WHOLE }
        columns { net: "y" part: WHOLE }
        channels { }
        channels { bands { tracks { net: "y" part: WHOLE } } }
        channels { bands { tracks { net: "a" part: WHOLE } } }
        channels { bands { tracks { net: "y" part: WHOLE } } }
        channels { }
    """,
    "ota": """
        rows { tap: "vdd" }
        rows { transistors { left: "M3" right: "M4" sd: SD_UP } }
        rows { transistors { left: "M1" right: "M2" sd: SD_UP } }
        rows {
          transistors { left: "M5" left: "M6" right: "M6" right: "M5" sd: SD_DOWN }
        }
        rows { tap: "vss" }
        twins { first: "out" second: "x" }
        ports { net: "inp" reach: FULL }
        ports { net: "inn" reach: FULL }
        ports { net: "out" reach: FULL }
        ports { net: "ibias" reach: FULL }
        ports { net: "vdd" reach: FULL }
        ports { net: "vss" reach: FULL }
        columns { net: "inn" part: WHOLE }
        columns { net: "out" part: WHOLE }
        columns { net: "ibias" part: WHOLE }
        columns { net: "vdd" part: WHOLE }
        columns { net: "vss" part: WHOLE }
        columns { net: "tail" part: WHOLE }
        channels { }
        channels {
          bands { tracks { net: "x" part: WHOLE } tracks { net: "out" part: WHOLE } }
        }
        channels {
          bands {
            tracks { net: "tail" part: WHOLE }
            tracks { net: "x" part: WHOLE }
            tracks { net: "out" part: WHOLE }
          }
        }
        channels {
          bands {
            tracks { net: "inp" part: WHOLE }
            tracks { net: "ibias" part: WHOLE }
            tracks { net: "inn" part: WHOLE }
          }
        }
        channels {
          bands {
            tracks { net: "tail" part: WHOLE } tracks { net: "ibias" part: WHOLE }
          }
        }
        channels { }
    """,
    "quad": """
        rows { tap: "vdd" }
        rows { transistors { left: "M3" right: "M4" sd: SD_DOWN } }
        rows {
          transistors { left: "M1" left: "M2" right: "M1" right: "M2" sd: SD_UP }
        }
        rows {
          transistors { left: "M2" left: "M1" right: "M2" right: "M1" sd: SD_UP }
        }
        rows { transistors { left: "M0" right: "M0" sd: SD_DOWN dummies: 1 } }
        rows { tap: "vss" }
        crossings {
          rising: "i1" falling: "i2" style: FOUR_TRACKS pins: ONE channel: 3
        }
        crossings { rising: "o1" falling: "o2" style: FOUR_TRACKS pins: BOTH }
        ports { net: "i1" reach: BOTTOM }
        ports { net: "i2" reach: BOTTOM }
        ports { net: "o1" reach: TOP }
        ports { net: "o2" reach: TOP }
        ports { net: "b" reach: FULL }
        ports { net: "bias" reach: FULL }
        ports { net: "vdd" reach: FULL }
        ports { net: "vss" reach: FULL }
        columns { net: "i1" part: LEFT }
        columns { net: "i1" part: RIGHT }
        columns { net: "o1" part: LEFT }
        columns { net: "o1" part: RIGHT }
        columns { net: "t" part: WHOLE }
        columns { net: "vdd" part: WHOLE }
        columns { net: "vss" part: WHOLE }
        columns { net: "bias" part: WHOLE }
        columns { net: "b" part: WHOLE }
        channels { }
        channels { bands { tracks { net: "b" part: WHOLE } } }
        channels {
          bands { tracks { net: "t" part: WHOLE } }
          bands { tracks { net: "vdd" part: WHOLE } }
          bands {
            tracks { net: "o1" part: RIGHT }
            tracks { net: "o2" part: LEFT }
            tracks { net: "o1" part: LEFT }
            tracks { net: "o2" part: RIGHT }
          }
        }
        channels {
          bands {
            tracks { net: "t" part: WHOLE }
            tracks { net: "o1" part: LEFT }
            tracks { net: "o1" part: RIGHT }
            tracks { net: "o2" part: LEFT }
            tracks { net: "o2" part: RIGHT }
          }
          bands {
            tracks { net: "i1" part: LEFT }
            tracks { net: "i2" part: RIGHT }
            tracks { net: "i1" part: RIGHT }
            tracks { net: "i2" part: LEFT }
          }
        }
        channels {
          bands {
            tracks { net: "bias" part: WHOLE }
            tracks { net: "i1" part: RIGHT }
            tracks { net: "i2" part: LEFT }
            tracks { net: "i1" part: LEFT }
            tracks { net: "i2" part: RIGHT }
          }
        }
        channels { bands { tracks { net: "t" part: WHOLE } } }
        channels { }
    """,
    "grouped": """
        rows { tap: "vdd" }
        rows {
          group {
            name: "core"
            rows { transistors { left: "M3" right: "M4" sd: SD_DOWN } }
            rows {
              group {
                name: "quad"
                rows {
                  transistors {
                    left: "M1" left: "M2" right: "M1" right: "M2" sd: SD_UP
                  }
                }
                rows {
                  transistors {
                    left: "M2" left: "M1" right: "M2" right: "M1" sd: SD_UP
                  }
                }
                extent: SHARED
                columns: CLEAR
              }
            }
            extent: SHARED
            columns: ANY
          }
        }
        rows { transistors { left: "M0" right: "M0" sd: SD_DOWN dummies: 1 } }
        rows { tap: "vss" }
        crossings {
          rising: "i1" falling: "i2" style: FOUR_TRACKS pins: ONE channel: 3
        }
        crossings { rising: "o1" falling: "o2" style: FOUR_TRACKS pins: BOTH }
        ports { net: "i1" reach: BOTTOM }
        ports { net: "i2" reach: BOTTOM }
        ports { net: "o1" reach: TOP }
        ports { net: "o2" reach: TOP }
        ports { net: "b" reach: FULL }
        ports { net: "bias" reach: FULL }
        ports { net: "vdd" reach: FULL }
        ports { net: "vss" reach: FULL }
        columns { net: "i1" part: LEFT }
        columns { net: "i1" part: RIGHT }
        columns { net: "o1" part: LEFT }
        columns { net: "o1" part: RIGHT }
        columns { net: "t" part: WHOLE }
        columns { net: "vdd" part: WHOLE }
        columns { net: "vss" part: WHOLE }
        columns { net: "bias" part: WHOLE }
        columns { net: "b" part: WHOLE }
        channels { }
        channels { bands { tracks { net: "b" part: WHOLE } } }
        channels {
          bands { tracks { net: "t" part: WHOLE } }
          bands { tracks { net: "vdd" part: WHOLE } }
          bands {
            tracks { net: "o1" part: RIGHT }
            tracks { net: "o2" part: LEFT }
            tracks { net: "o1" part: LEFT }
            tracks { net: "o2" part: RIGHT }
          }
        }
        channels {
          bands {
            tracks { net: "t" part: WHOLE }
            tracks { net: "o1" part: LEFT }
            tracks { net: "o1" part: RIGHT }
            tracks { net: "o2" part: LEFT }
            tracks { net: "o2" part: RIGHT }
          }
          bands {
            tracks { net: "i1" part: LEFT }
            tracks { net: "i2" part: RIGHT }
            tracks { net: "i1" part: RIGHT }
            tracks { net: "i2" part: LEFT }
          }
        }
        channels {
          bands {
            tracks { net: "bias" part: WHOLE }
            tracks { net: "i1" part: RIGHT }
            tracks { net: "i2" part: LEFT }
            tracks { net: "i1" part: LEFT }
            tracks { net: "i2" part: RIGHT }
          }
        }
        channels { bands { tracks { net: "t" part: WHOLE } } }
        channels { }
    """,
    "odd": r"""
        rows { tap: "" }
        rows { transistors { sd: SD_UP } }
        rows { transistors { right: "M1\n" right: "M2\r\000" sd: SD_DOWN } }
        twins { }
        crossings { style: FOUR_TRACKS pins: ONE }
        ports { reach: FULL }
        columns { net: "a b" part: WHOLE }
        columns { part: ACROSS }
        columns { net: "q" part: ACROSS }
        channels { bands { } bands { tracks { net: "q" part: ACROSS } } }
        channels { bands { tracks { net: "a(L)" part: WHOLE } } }
        channels { bands { tracks { net: "q" part: ACROSS } } }
        channels { }
        channels { }
    """,
}

STORED["two_tracks"] = STORED["quad"].replace(
    "style: FOUR_TRACKS pins: ONE", "style: TWO_TRACKS pins: ONE"
)

# The number of each field of the plan's message types, and of each value
# of its enums, as plan.proto gives them. A binary plan names fields and
# enum values by number alone, so renumbering one, or giving a removed
# one's number to another, changes what every binary plan means (swapping
# SD_UP's and SD_DOWN's numbers turns every row the other way, and
# swapping left's and right's swaps every mirrored row's halves), while
# STORED's text and the round trip stay as they were. A field or value
# removed from plan.proto moves from here to RESERVED.
NUMBERS = {
    "ledare.RowsPlan": {
        "rows": 1,
        "twins": 2,
        "crossings": 3,
        "columns": 4,
        "channels": 5,
        "ports": 6,
    },
    "ledare.RowsPlan.Row": {"tap": 1, "transistors": 2, "group": 3},
    "ledare.RowsPlan.Group": {"name": 1, "rows": 2, "extent": 3, "columns": 5},
    "ledare.RowsPlan.Group.Extent": {"EXTENT_UNSPECIFIED": 0, "SHARED": 1},
    "ledare.RowsPlan.Group.Columns": {
        "COLUMNS_UNSPECIFIED": 0,
        "ANY": 1,
        "CLEAR": 2,
    },
    "ledare.RowsPlan.Transistors": {"left": 1, "right": 2, "sd": 3, "dummies": 4},
    "ledare.RowsPlan.Sd": {"SD_UNSPECIFIED": 0, "SD_UP": 1, "SD_DOWN": 2},
    "ledare.RowsPlan.Twins": {"first": 1, "second": 2},
    "ledare.RowsPlan.Crossing": {
        "rising": 1,
        "falling": 2,
        "style": 3,
        "pins": 4,
        "channel": 5,
    },
    "ledare.RowsPlan.Crossing.Style": {
        "STYLE_UNSPECIFIED": 0,
        "FOUR_TRACKS": 1,
        "TWO_TRACKS": 2,
    },
    "ledare.RowsPlan.Crossing.Pins": {"PINS_UNSPECIFIED": 0, "ONE": 1, "BOTH": 2},
    "ledare.RowsPlan.Port": {"net": 1, "reach": 2},
    "ledare.RowsPlan.Port.Reach": {
        "REACH_UNSPECIFIED": 0,
        "FULL": 1,
        "TOP": 2,
        "BOTTOM": 3,
    },
    "ledare.RowsPlan.Segment": {"net": 1, "part": 2},
    "ledare.RowsPlan.Part": {
        "PART_UNSPECIFIED": 0,
        "WHOLE": 1,
        "LEFT": 2,
        "RIGHT": 3,
        "ACROSS": 4,
    },
    "ledare.RowsPlan.Channel": {"bands": 1},
    "ledare.RowsPlan.Band": {"tracks": 1},
}

# The fields and values removed from plan.proto, by message type or enum,
# each name with the number it had: plan.proto reserves both, so that
# protoc refuses a later field or value that would take the number, which
# old binary plans still use, or the name, which old text plans do. None
# has been removed.
RESERVED: dict[str, dict[str, int]] = {}


def _statements(value: object) -> Iterator[object]:
    """Every statement and segment in `value`, a plan, `value` among them."""
    if isinstance(value, Seg):
        yield value
    elif dataclasses.is_dataclass(value) and not isinstance(value, type):
        yield value
        for f in dataclasses.fields(value):
            yield from _statements(getattr(value, f.name))
    elif isinstance(value, tuple):
        for item in value:
            yield from _statements(item)


def _types(root: type) -> list[type]:
    """The statement types that `root`'s fields hold, `root` among them,
    and the segment type, from their annotations."""
    found: list[type] = []

    def visit(hint: object) -> None:
        if isinstance(hint, type) and (dataclasses.is_dataclass(hint) or hint is Seg):
            if hint in found:
                return
            found.append(hint)
            for hinted in typing.get_type_hints(hint).values():
                visit(hinted)
        for argument in typing.get_args(hint):
            visit(argument)

    visit(root)
    return found


def _fields(t: type) -> list[tuple[str, object]]:
    """The fields of statement or segment type `t` but `source`, each with
    its default (dataclasses.MISSING if it has none)."""
    if t is Seg:
        return [
            (name, Seg._field_defaults.get(name, dataclasses.MISSING))
            for name in Seg._fields
        ]
    return [
        (f.name, f.default)
        for f in dataclasses.fields(cast(Any, t))
        if f.name != "source"
    ]


def _stated(hint: object) -> object:
    """`hint`, or for a Literal or None, the Literal."""
    arguments = typing.get_args(hint)
    if type(None) in arguments and len(arguments) == 2:
        (stated,) = [a for a in arguments if a is not type(None)]
        return stated
    return hint


def _set(message: Message) -> Iterator[tuple[str, str]]:
    """The fields set in `message` and in the messages in it, by message
    type's and field's names, and enum values used, by enum type's and
    value's names."""
    for f, value in message.ListFields():
        yield f.containing_type.full_name, f.name
        values = value if f.is_repeated else [value]
        for item in values:
            if f.message_type is not None:
                yield from _set(item)
            elif f.enum_type is not None:
                yield f.enum_type.full_name, f.enum_type.values_by_number[item].name


# The plan's message type.
_ROOT = plan_pb2.DESCRIPTOR.message_types_by_name["RowsPlan"]


def _messages(descriptor: Descriptor) -> list[Descriptor]:
    """`descriptor` and the message types its fields hold, transitively."""
    found = [descriptor]
    for message in found:
        for f in message.fields:
            if f.message_type is not None and f.message_type not in found:
                found.append(f.message_type)
    return found


# protobuf builds descriptor_pb2's classes when it is imported, so ty sees
# none of them.
_DESCRIPTOR_PB2: Any = descriptor_pb2


def _reserved(descriptor: Descriptor | EnumDescriptor) -> tuple[set[str], set[int]]:
    """The names and the numbers that `descriptor`, a message type or an
    enum, reserves."""
    if isinstance(descriptor, Descriptor):
        message = _DESCRIPTOR_PB2.DescriptorProto()
        descriptor.CopyToProto(message)
        ranges = [(r.start, r.end) for r in message.reserved_range]
    else:
        message = _DESCRIPTOR_PB2.EnumDescriptorProto()
        descriptor.CopyToProto(message)
        # An enum's reserved range includes its end; a message's doesn't.
        ranges = [(r.start, r.end + 1) for r in message.reserved_range]
    numbers = {n for start, end in ranges for n in range(start, end)}
    return set(message.reserved_name), numbers


class SegTest(unittest.TestCase):
    maxDiff = None

    def test_labels_name_segments(self) -> None:
        cases = {
            "outn": Seg("outn"),
            "outn(L)": Seg("outn", "L"),
            "outn(R)": Seg("outn", "R"),
            "outn(X)": Seg("outn", "X"),
            "MP.d": Seg("MP.d"),
        }
        for label, s in cases.items():
            with self.subTest(label):
                self.assertEqual(Seg.parse(label), s)
                self.assertEqual(str(s), label)
        self.assertEqual(repr(Seg("outn", "L")), 'Seg("outn", "L")')
        self.assertEqual(repr(Seg("outn")), 'Seg("outn")')

    def test_a_segment_is_a_tuple(self) -> None:
        net, part = Seg("outn", "L")
        self.assertEqual((net, part), ("outn", "L"))
        self.assertEqual(Seg("a"), ("a", ""))
        self.assertEqual(
            sorted([Seg("b"), Seg("a", "R"), Seg("a", "L")])[0], Seg("a", "L")
        )
        self.assertIn(("a", ""), {Seg("a")})

    def test_segs_reads_labels_separated_by_spaces(self) -> None:
        self.assertEqual(
            segs("inn  out(L)\n x"), (Seg("inn"), Seg("out", "L"), Seg("x"))
        )
        self.assertEqual(segs(""), ())

    def test_tracks_reads_bands_separated_by_slashes(self) -> None:
        self.assertEqual(
            tracks("tail out x / vdd").bands,
            ((Seg("tail"), Seg("out"), Seg("x")), (Seg("vdd"),)),
        )
        self.assertEqual(tracks("a(R)/b").bands, ((Seg("a", "R"),), (Seg("b"),)))
        self.assertEqual(tracks().bands, ())
        self.assertEqual(tracks("  ").bands, ())

    def test_labels_that_name_no_segment_are_errors(self) -> None:
        valid = (
            "a segment is a net's name, or the name and a part: net(L), net(R) or "
            "net(X)"
        )
        # The function, its argument, and the label in it that is wrong.
        cases = [
            (Seg.parse, "out(Q)", "out(Q)"),
            (Seg.parse, "", ""),
            (Seg.parse, "a b", "a b"),
            (segs, "a (L)", "(L)"),
            (tracks, "a / b()", "b()"),
        ]
        for function, argument, label in cases:
            call = f'{function.__qualname__}("{argument}")'
            with self.subTest(call):
                with self.assertRaises(PlanError) as raised:
                    function(argument)
                self.assertRegex(str(raised.exception), r"^plan_test\.py:\d+: ")
                self.assertEqual(
                    str(raised.exception).split(": ", 1)[1],
                    f'{call}: "{label}" is no segment; {valid}',
                )

    def test_a_band_has_tracks(self) -> None:
        for text, b in (("a /", 1), ("/ a", 0), ("a / / b", 1)):
            with self.subTest(text):
                with self.assertRaises(PlanError) as raised:
                    tracks(text)
                self.assertEqual(
                    str(raised.exception).split(": ", 1)[1],
                    f'tracks("{text}"): bands[{b}] is empty; "/" separates bands, '
                    "each of one track or more",
                )


class ProtoTest(unittest.TestCase):
    maxDiff = None

    def test_plans_go_to_the_proto_and_back(self) -> None:
        for name, p in PLANS.items():
            with self.subTest(name):
                message = to_proto(p)
                self.assertEqual(from_proto(message), p)
                self.assertEqual(to_proto(from_proto(message)), message)
                binary = plan_pb2.RowsPlan.FromString(message.SerializeToString())
                self.assertEqual(from_proto(binary), p)
                text = text_format.Parse(
                    text_format.MessageToString(message), plan_pb2.RowsPlan()
                )
                self.assertEqual(from_proto(text), p)

    def test_the_proto_holds_plans_as_plan_proto_says(self) -> None:
        self.assertEqual(STORED.keys(), PLANS.keys())
        for name, p in PLANS.items():
            with self.subTest(name):
                stored = text_format.Parse(STORED[name], plan_pb2.RowsPlan())
                self.assertEqual(
                    text_format.MessageToString(to_proto(p)),
                    text_format.MessageToString(stored),
                )
        # A tap row without a net is still a tap row.
        self.assertEqual(to_proto(ODD).rows[0].WhichOneof("kind"), "tap")

    def test_the_proto_numbers_fields_and_values_as_it_did(self) -> None:
        """Every field of the plan's message types and every value of their
        enums has its number in NUMBERS, as plan.proto gives it, and what
        plan.proto reserves is what RESERVED has: the names and numbers of
        the fields and values removed."""
        found: dict[str, dict[str, int]] = {}
        reserved: dict[str, tuple[set[str], set[int]]] = {}
        for message in _messages(_ROOT):
            found[message.full_name] = {f.name: f.number for f in message.fields}
            reserved[message.full_name] = _reserved(message)
            for f in message.fields:
                if f.enum_type is not None:
                    values = f.enum_type.values
                    found[f.enum_type.full_name] = {v.name: v.number for v in values}
                    reserved[f.enum_type.full_name] = _reserved(f.enum_type)
        rule = (
            "a field's or value's number never changes; a removed one's name and "
            "number are reserved in plan.proto, and move from NUMBERS to RESERVED"
        )
        self.assertEqual(found.keys(), NUMBERS.keys(), rule)
        self.assertLessEqual(RESERVED.keys(), NUMBERS.keys())
        for name, numbers in NUMBERS.items():
            with self.subTest(name):
                self.assertEqual(found[name], numbers, rule)
                removed = RESERVED.get(name, {})
                self.assertEqual(
                    reserved[name], (set(removed), set(removed.values())), rule
                )

    def test_from_proto_leaves_no_sources(self) -> None:
        for name, p in PLANS.items():
            with self.subTest(name):
                loaded = from_proto(to_proto(p))
                sources = {
                    getattr(s, "source")
                    for s in _statements(loaded)
                    if not isinstance(s, Seg)
                }
                self.assertEqual(sources, {None})

    def test_to_proto_refuses_a_mirrored_row_with_an_empty_right_side(self) -> None:
        p = dataclasses.replace(
            OTA, rows=OTA.rows + (Transistors(("M7",), (), sd="up"),)
        )
        with self.assertRaises(PlanError) as raised:
            to_proto(p)
        self.assertEqual(
            str(raised.exception).split(": ", 1)[1],
            'to_proto(plan): rows[5], Transistors(("M7",), (), sd="up"), is mirrored '
            "with an empty right side, which the proto can't hold, as an empty right "
            "side reads as a row that isn't mirrored; give the row right=None, or as "
            "many devices on the right as on the left",
        )

    def test_to_proto_refuses_an_open_turning(self) -> None:
        """A stored plan is complete, as the library draws only complete
        plans."""
        p = dataclasses.replace(OTA, rows=(OTA.rows[0], Transistors(("M3",), sd=None)))
        with self.assertRaises(PlanError) as raised:
            to_proto(p)
        self.assertEqual(
            str(raised.exception).split(": ", 1)[1],
            'to_proto(plan): rows[1], row("M3"), has its turning '
            "open, which the proto can't hold, as a stored plan is complete; "
            "complete the plan first, as layout.plan_rows does",
        )

    def test_to_proto_refuses_a_crossings_place(self) -> None:
        """Which only a partial plan has, among its rows; and a crossing in
        a channel below 0, which no plan has."""
        place = CrossingPlace("i1", rising=None, style=None, pins=None)
        p = dataclasses.replace(QUAD, rows=(*QUAD.rows[:3], place, *QUAD.rows[3:]))
        with self.assertRaises(PlanError) as raised:
            to_proto(p)
        self.assertEqual(
            str(raised.exception).split(": ", 1)[1],
            'to_proto(plan): rows[3], crossing("i1"), is a crossing\'s place, which '
            "only a partial plan has, and the proto can't hold, as a stored plan "
            "is complete; complete the plan first, as layout.plan_rows does, which "
            "makes it a Crossing with its channel",
        )
        below = Crossing("i1", "i2", style="four_tracks", pins="one", channel=-1)
        p = dataclasses.replace(QUAD, crossings=(below, QUAD.crossings[1]))
        with self.assertRaises(PlanError) as raised:
            to_proto(p)
        self.assertEqual(
            str(raised.exception).split(": ", 1)[1],
            "to_proto(plan): crossings[0].channel is -1; a channel is a number "
            "from 0, the channel above the top row",
        )

    def test_to_proto_refuses_dummies_that_arent_a_whole_number(self) -> None:
        """From 0, which the message's unsigned field can hold; as
        validation refuses them in a plan to draw."""
        cases: list[tuple[object, str]] = [
            (-1, "-1"),
            (2**32, "4294967296"),
            (1.5, "1.5"),
            (True, "True"),
        ]
        for dummies, shown in cases:
            with self.subTest(shown):
                tail = dataclasses.replace(QUAD.rows[4], dummies=cast(Any, dummies))
                p = dataclasses.replace(
                    QUAD, rows=(*QUAD.rows[:4], tail, *QUAD.rows[5:])
                )
                with self.assertRaises(PlanError) as raised:
                    to_proto(p)
                self.assertEqual(
                    str(raised.exception).split(": ", 1)[1],
                    f"to_proto(plan): rows[4].dummies is {shown}; a row's dummies "
                    "are a whole number from 0, the dummy fingers at each of its "
                    "ends",
                )

    def test_a_row_without_dummies_is_stored_as_before_dummies(self) -> None:
        """Proto3 leaves out a zero, so a plan without dummies has the bytes
        it had before rows had dummies, and such bytes read as none."""
        tail = dataclasses.replace(QUAD.rows[4], dummies=0)
        plain = dataclasses.replace(QUAD, rows=(*QUAD.rows[:4], tail, *QUAD.rows[5:]))
        message = to_proto(plain)
        self.assertFalse(any(r.transistors.dummies for r in message.rows))
        self.assertNotIn(
            b"\x20", b"".join(r.transistors.SerializeToString() for r in message.rows)
        )
        self.assertEqual(from_proto(message), plain)
        self.assertEqual(from_proto(to_proto(QUAD)).rows[4], QUAD.rows[4])

    def test_a_crossing_in_channel_0_is_stored_as_before_channels(self) -> None:
        """Proto3 leaves out a zero, so a plan whose crossings are all in
        channel 0 has the bytes it had before crossings had channels, and
        such bytes read as channel 0."""
        top = dataclasses.replace(
            QUAD,
            crossings=tuple(dataclasses.replace(c, channel=0) for c in QUAD.crossings),
        )
        message = to_proto(top)
        self.assertFalse(any(c.channel for c in message.crossings))
        self.assertNotIn(
            b"\x28", b"".join(c.SerializeToString() for c in message.crossings)
        )
        self.assertEqual(from_proto(message), top)

    def test_to_proto_refuses_choices_that_their_types_dont_have(self) -> None:
        wrong = cast(Any, "sideways")
        parts = 'the choices are "", "L", "R" and "X"'
        cases = [
            (
                dataclasses.replace(
                    OTA, rows=(OTA.rows[0], Transistors(("M3",), sd=wrong))
                ),
                'rows[1].sd is "sideways"; the choices are "up" and "down"',
            ),
            (
                dataclasses.replace(
                    QUAD,
                    crossings=(
                        QUAD.crossings[0],
                        Crossing("o1", "o2", style=wrong, pins="one"),
                    ),
                ),
                'crossings[1].style is "sideways"; the choices are "four_tracks" and "two_tracks"',
            ),
            (
                dataclasses.replace(
                    QUAD,
                    crossings=(Crossing("i1", "i2", style="four_tracks", pins=wrong),),
                ),
                'crossings[0].pins is "sideways"; the choices are "one" and "both"',
            ),
            (
                dataclasses.replace(
                    QUAD, ports=(QUAD.ports[0], Port("i2", reach=wrong))
                ),
                'ports[1].reach is "sideways"; the choices are "full", "top" and '
                '"bottom"',
            ),
            (
                dataclasses.replace(OTA, columns=(Seg("a"), Seg("a", wrong))),
                f'columns[1].part is "sideways"; {parts}',
            ),
            (
                dataclasses.replace(
                    OTA,
                    channels=OTA.channels[:2]
                    + (Channel(((Seg("a"), Seg("b", wrong)),)),),
                ),
                f'channels[2].bands[0][1].part is "sideways"; {parts}',
            ),
        ]
        for p, message in cases:
            with self.subTest(message):
                with self.assertRaises(PlanError) as raised:
                    to_proto(p)
                self.assertRegex(str(raised.exception), r"^plan_test\.py:\d+: ")
                self.assertEqual(
                    str(raised.exception).split(": ", 1)[1],
                    f"to_proto(plan): {message}",
                )

    def test_from_proto_refuses_unspecified_and_unknown_choices(self) -> None:
        """Every enum field, as the descriptor has them, unspecified (0) and
        at a value that the plan's Python doesn't have, in the first and
        the last message of its type in GROUPED's."""
        full = to_proto(GROUPED)
        enums = [
            (message, f)
            for message in _messages(_ROOT)
            for f in message.fields
            if f.enum_type is not None
        ]
        # Each field's path in the first and the last message of its type.
        paths = {
            "ledare.RowsPlan.Transistors.sd": (
                "rows[1].group.rows[0].transistors.sd",
                "rows[2].transistors.sd",
            ),
            "ledare.RowsPlan.Group.extent": (
                "rows[1].group.extent",
                "rows[1].group.rows[1].group.extent",
            ),
            "ledare.RowsPlan.Group.columns": (
                "rows[1].group.columns",
                "rows[1].group.rows[1].group.columns",
            ),
            "ledare.RowsPlan.Crossing.style": (
                "crossings[0].style",
                "crossings[1].style",
            ),
            "ledare.RowsPlan.Crossing.pins": ("crossings[0].pins", "crossings[1].pins"),
            "ledare.RowsPlan.Port.reach": ("ports[0].reach", "ports[7].reach"),
            "ledare.RowsPlan.Segment.part": (
                "columns[0].part",
                "channels[5].bands[0].tracks[0].part",
            ),
        }
        choices = {
            "Extent": "the only choice is SHARED",
            "Columns": "the choices are ANY and CLEAR",
            "Sd": "the choices are SD_UP and SD_DOWN",
            "Part": "the choices are WHOLE, LEFT, RIGHT and ACROSS",
            "Style": "the choices are FOUR_TRACKS and TWO_TRACKS",
            "Pins": "the choices are ONE and BOTH",
            "Reach": "the choices are FULL, TOP and BOTTOM",
        }
        self.assertEqual({f.full_name for _, f in enums}, paths.keys())
        for message_type, f in enums:
            for k, path in zip((0, -1), paths[f.full_name], strict=True):
                for value in (0, 99):
                    with self.subTest(path, value=value):
                        broken = plan_pb2.RowsPlan()
                        broken.CopyFrom(full)
                        found = [
                            m for m in _walk(broken) if m.DESCRIPTOR is message_type
                        ]
                        setattr(found[k], f.name, value)
                        with self.assertRaises(PlanError) as raised:
                            from_proto(broken)
                        named = (
                            f"{f.enum_type.values_by_number[0].name}, which chooses "
                            "nothing"
                            if value == 0
                            else "99, which plan.py doesn't know"
                        )
                        self.assertRegex(str(raised.exception), r"^plan_test\.py:\d+: ")
                        self.assertEqual(
                            str(raised.exception).split(": ", 1)[1],
                            f"from_proto(message): {path} is {named}; "
                            f"{choices[f.enum_type.name]}",
                        )

    def test_from_proto_names_where_a_choice_is_missing(self) -> None:
        message = to_proto(QUAD)
        message.rows[2].transistors.sd = plan_pb2.RowsPlan.SD_UNSPECIFIED
        message.channels[3].bands[1].tracks[2].part = plan_pb2.RowsPlan.PART_UNSPECIFIED
        with self.assertRaisesRegex(
            PlanError,
            r": from_proto\(message\): rows\[2\]\.transistors\.sd is SD_UNSPECIFIED, "
            "which chooses nothing; the choices are SD_UP and SD_DOWN$",
        ):
            from_proto(message)
        message.rows[2].transistors.sd = plan_pb2.RowsPlan.SD_UP
        with self.assertRaisesRegex(
            PlanError,
            r": from_proto\(message\): channels\[3\]\.bands\[1\]\.tracks\[2\]\.part is "
            "PART_UNSPECIFIED, which chooses nothing; the choices are WHOLE, LEFT, "
            "RIGHT and ACROSS$",
        ):
            from_proto(message)

    def test_from_proto_refuses_fields_that_plan_proto_doesnt_have(self) -> None:
        """A field of a later plan.proto in a binary message, in the first
        and the last message of each type of a plan that has every type,
        refused with the message's path."""
        twins = (Twins("b", "bias"), Twins("t", "vdd"))
        full = to_proto(dataclasses.replace(GROUPED, twins=twins))
        # The paths of the first and the last message of each type, and its
        # fields as the error lists them.
        cases = {
            "ledare.RowsPlan": (
                "the plan",
                "the plan",
                "its fields are rows = 1, twins = 2, crossings = 3, ports = 6, "
                "columns = 4 and channels = 5",
            ),
            "ledare.RowsPlan.Row": (
                "rows[0]",
                "rows[3]",
                "its fields are tap = 1, transistors = 2 and group = 3",
            ),
            "ledare.RowsPlan.Group": (
                "rows[1].group",
                "rows[1].group.rows[1].group",
                "its fields are name = 1, rows = 2, extent = 3 and columns = 5",
            ),
            "ledare.RowsPlan.Transistors": (
                "rows[1].group.rows[0].transistors",
                "rows[2].transistors",
                "its fields are left = 1, right = 2, sd = 3 and dummies = 4",
            ),
            "ledare.RowsPlan.Twins": (
                "twins[0]",
                "twins[1]",
                "its fields are first = 1 and second = 2",
            ),
            "ledare.RowsPlan.Crossing": (
                "crossings[0]",
                "crossings[1]",
                "its fields are rising = 1, falling = 2, style = 3, pins = 4 and "
                "channel = 5",
            ),
            "ledare.RowsPlan.Port": (
                "ports[0]",
                "ports[7]",
                "its fields are net = 1 and reach = 2",
            ),
            "ledare.RowsPlan.Segment": (
                "columns[0]",
                "channels[5].bands[0].tracks[0]",
                "its fields are net = 1 and part = 2",
            ),
            "ledare.RowsPlan.Channel": (
                "channels[0]",
                "channels[6]",
                "its only field is bands = 1",
            ),
            "ledare.RowsPlan.Band": (
                "channels[1].bands[0]",
                "channels[5].bands[0]",
                "its only field is tracks = 1",
            ),
        }
        types = _messages(_ROOT)
        self.assertEqual({t.full_name for t in types}, cases.keys())
        for message_type in types:
            first, last, fields = cases[message_type.full_name]
            # A field one past the type's last, as a later plan.proto might
            # add, holding the varint 1.
            number = max(f.number for f in message_type.fields) + 1
            for k, path in ((0, first), (-1, last)):
                with self.subTest(path):
                    broken = plan_pb2.RowsPlan()
                    broken.CopyFrom(full)
                    found = [m for m in _walk(broken) if m.DESCRIPTOR is message_type]
                    found[k].MergeFromString(bytes([number << 3, 1]))
                    with self.assertRaises(PlanError) as raised:
                        from_proto(broken)
                    self.assertRegex(str(raised.exception), r"^plan_test\.py:\d+: ")
                    self.assertEqual(
                        str(raised.exception).split(": ", 1)[1],
                        f"from_proto(message): {path} has field {number}, which "
                        f"plan.py doesn't know; {fields}",
                    )

    def test_from_proto_refuses_a_field_with_another_wire_type(self) -> None:
        """Field 1, a string or a message, as a varint in the first message
        of each type, which a binary message keeps as an unknown field:
        from a corrupt message, or a field whose type was changed. Refused
        with the message's path and the field's name."""
        full = to_proto(dataclasses.replace(GROUPED, twins=(Twins("b", "bias"),)))
        paths = {
            "ledare.RowsPlan": ("the plan", "rows"),
            "ledare.RowsPlan.Row": ("rows[0]", "tap"),
            "ledare.RowsPlan.Group": ("rows[1].group", "name"),
            "ledare.RowsPlan.Transistors": (
                "rows[1].group.rows[0].transistors",
                "left",
            ),
            "ledare.RowsPlan.Twins": ("twins[0]", "first"),
            "ledare.RowsPlan.Crossing": ("crossings[0]", "rising"),
            "ledare.RowsPlan.Port": ("ports[0]", "net"),
            "ledare.RowsPlan.Segment": ("columns[0]", "net"),
            "ledare.RowsPlan.Channel": ("channels[0]", "bands"),
            "ledare.RowsPlan.Band": ("channels[1].bands[0]", "tracks"),
        }
        types = _messages(_ROOT)
        self.assertEqual({t.full_name for t in types}, paths.keys())
        for message_type in types:
            path, name = paths[message_type.full_name]
            with self.subTest(path):
                f = message_type.fields_by_number[1]
                self.assertIn(f.type, (f.TYPE_STRING, f.TYPE_MESSAGE))
                broken = plan_pb2.RowsPlan()
                broken.CopyFrom(full)
                found = [m for m in _walk(broken) if m.DESCRIPTOR is message_type]
                # Field 1 holding the varint 1.
                found[0].MergeFromString(bytes([1 << 3, 1]))
                with self.assertRaises(PlanError) as raised:
                    from_proto(broken)
                self.assertRegex(str(raised.exception), r"^plan_test\.py:\d+: ")
                self.assertEqual(
                    str(raised.exception).split(": ", 1)[1],
                    f"from_proto(message): {path} has field 1 with a wire type that "
                    f"plan.proto's {name} = 1 doesn't have, so plan.py can't read it",
                )

    def test_from_proto_refuses_a_row_without_a_kind(self) -> None:
        message = to_proto(OTA)
        message.rows[2].Clear()
        with self.assertRaisesRegex(
            PlanError,
            r"^plan_test\.py:\d+: from_proto\(message\): rows\[2\] has no kind; a row "
            "is a tap, transistors or a group$",
        ):
            from_proto(message)

    def test_test_plans_set_every_field_and_enum_value_of_the_proto(self) -> None:
        """So that a field or value only in the proto, which no Python plan
        can set, fails."""
        found = {name for p in PLANS.values() for name in _set(to_proto(p))}
        for message in _messages(_ROOT):
            for f in message.fields:
                with self.subTest(f.full_name):
                    self.assertIn((message.full_name, f.name), found)
                if f.enum_type is not None:
                    for value in f.enum_type.values:
                        if value.number:
                            with self.subTest(f"{f.enum_type.full_name}.{value.name}"):
                                self.assertIn(
                                    (f.enum_type.full_name, value.name), found
                                )

    def test_test_plans_set_every_field_of_the_python_types(self) -> None:
        """So that a field only in Python, which the round trip loses or
        refuses, fails: each field but `source` takes a value other than
        its default (one that isn't empty, for a field without one) in some
        test plan, and each choice every value of its Literal."""
        # A crossing's place, which a group's rows may hold in a partial
        # plan, is no statement of a complete plan, which these are.
        types = [t for t in _types(RowsPlan) if t is not CrossingPlace]
        self.assertEqual(
            {t.__name__ for t in types},
            {
                "RowsPlan",
                "Taps",
                "Transistors",
                "Group",
                "Twins",
                "Crossing",
                "Port",
                "Channel",
                "Seg",
            },
        )
        statements = [s for p in PLANS.values() for s in _statements(p)]
        for t in types:
            hints = typing.get_type_hints(t)
            for name, default in _fields(t):
                with self.subTest(f"{t.__name__}.{name}"):
                    values = [getattr(s, name) for s in statements if type(s) is t]
                    if default is dataclasses.MISSING:
                        self.assertTrue(any(values))
                    else:
                        self.assertTrue(any(v != default for v in values))
                    # A choice that a partial plan may leave open (None) is a
                    # Literal or None, and a plan to store states it.
                    hint = _stated(hints[name])
                    if typing.get_origin(hint) is typing.Literal:
                        self.assertEqual(set(values), set(typing.get_args(hint)))

    def test_choices_of_block_parameters(self) -> None:
        style = plan_pb2.RowsPlan.Crossing.Style
        pins = plan_pb2.RowsPlan.Crossing.Pins
        reach = plan_pb2.RowsPlan.Port.Reach
        columns = plan_pb2.RowsPlan.Group.Columns
        self.assertEqual(columns_from_proto(columns.Value("ANY")), "any")
        self.assertEqual(columns_from_proto(columns.Value("CLEAR")), "clear")
        for value in columns.values():
            if value:
                self.assertIn(columns_from_proto(value), typing.get_args(plan.Columns))
        self.assertEqual(style_from_proto(style.Value("FOUR_TRACKS")), "four_tracks")
        self.assertEqual(pins_from_proto(pins.Value("ONE")), "one")
        self.assertEqual(pins_from_proto(pins.Value("BOTH")), "both")
        self.assertEqual(reach_from_proto(reach.Value("FULL")), "full")
        self.assertEqual(reach_from_proto(reach.Value("TOP")), "top")
        self.assertEqual(reach_from_proto(reach.Value("BOTTOM")), "bottom")
        # Every value but the unspecified one has a choice.
        for value in style.values():
            if value:
                self.assertIn(style_from_proto(value), typing.get_args(plan.Style))
        for value in pins.values():
            if value:
                self.assertIn(pins_from_proto(value), typing.get_args(plan.Pins))
        for value in reach.values():
            if value:
                self.assertIn(reach_from_proto(value), typing.get_args(plan.Reach))
        cases = {
            lambda: style_from_proto(0): "style_from_proto(0): STYLE_UNSPECIFIED is no "
            "style; give FOUR_TRACKS or TWO_TRACKS",
            lambda: style_from_proto(7): "style_from_proto(7): 7 is a style that "
            "plan.py doesn't know; give FOUR_TRACKS or TWO_TRACKS",
            lambda: pins_from_proto(0): "pins_from_proto(0): PINS_UNSPECIFIED is no "
            "choice of pins; give ONE or BOTH",
            lambda: pins_from_proto(7): "pins_from_proto(7): 7 is a choice of pins "
            "that plan.py doesn't know; give ONE or BOTH",
            lambda: reach_from_proto(0): "reach_from_proto(0): REACH_UNSPECIFIED is no "
            "reach; give FULL, TOP or BOTTOM",
            lambda: reach_from_proto(7): "reach_from_proto(7): 7 is a reach that "
            "plan.py doesn't know; give FULL, TOP or BOTTOM",
            lambda: columns_from_proto(0): "columns_from_proto(0): "
            "COLUMNS_UNSPECIFIED is no columns; give ANY or CLEAR",
        }
        for call, message in cases.items():
            with self.subTest(message):
                with self.assertRaises(PlanError) as raised:
                    call()
                self.assertEqual(str(raised.exception).split(": ", 1)[1], message)


def _walk(message: Message) -> Iterator[Message]:
    """`message` and every message in it."""
    yield message
    for f, value in message.ListFields():
        if f.message_type is not None:
            for item in value if f.is_repeated else [value]:
                yield from _walk(item)


class DescribeTest(unittest.TestCase):
    maxDiff = None

    def test_statements_print_as_code_makes_them(self) -> None:
        cases = {
            Taps("vdd"): 'tap("vdd")',
            Transistors(("MP",), sd="up"): 'row("MP", sd="up")',
            Transistors(("M5", "M0"), ("M0", "M5"), sd="down"): (
                'row("M5 M0 | M0 M5", sd="down")'
            ),
            Transistors(("M1",), sd=None): 'row("M1")',
            Transistors(("M1",), ("M2",), sd=None): 'row("M1 | M2")',
            Transistors(("M1 M2",), sd="up"): 'Transistors(("M1 M2",), sd="up")',
            Transistors(("M1", "|", "M2"), sd="up"): (
                'Transistors(("M1", "|", "M2"), sd="up")'
            ),
            Transistors(("M1",), sd=cast(Any, "UP")): ('Transistors(("M1",), sd="UP")'),
            Transistors(cast(Any, (None,)), sd="up"): 'Transistors((None,), sd="up")',
            Transistors(("M1",), cast(Any, (7,)), sd=None): (
                'Transistors(("M1",), (7,), sd=None)'
            ),
            Transistors(("M1",), (), sd="up"): 'Transistors(("M1",), (), sd="up")',
            Transistors(("M4", "M4"), ("M4", "M4"), sd="up", dummies=1): (
                'row("M4 M4 | M4 M4", sd="up", dummies=1)'
            ),
            Transistors(("M5",), sd=None, dummies=2): 'row("M5", dummies=2)',
            Transistors(("M5",), sd=None, dummies=-1): (
                'Transistors(("M5",), sd=None, dummies=-1)'
            ),
            Twins("out", "x"): 'Twins("out", "x")',
            Crossing("outn", "outp", style="four_tracks", pins="one"): (
                'Crossing("outn", "outp", style="four_tracks", pins="one")'
            ),
            Crossing("i1", "i2", style="four_tracks", pins="both", channel=3): (
                'Crossing("i1", "i2", style="four_tracks", pins="both", channel=3)'
            ),
            crossing("inp"): 'crossing("inp")',
            crossing("inp", rising="inn", style="four_tracks", pins="both"): (
                'crossing("inp", rising="inn", style="four_tracks", pins="both")'
            ),
            Port("outp", reach="top"): 'Port("outp", reach="top")',
            tracks("tail out x / vdd"): 'tracks("tail out x / vdd")',
            tracks(): "tracks()",
            Channel(((Seg("a"),), ())): 'Channel((segs("a"), ()))',
            Channel(((Seg("a b"),),)): 'Channel(((Seg("a b"),),))',
            Taps('say "hi"'): "tap('say \"hi\"')",
            Taps("a\nb\x00"): 'tap("a\\nb\\x00")',
        }
        names = {name: getattr(plan, name) for name in plan.__all__}
        for statement, code in cases.items():
            with self.subTest(code):
                self.assertEqual(repr(statement), code)
                self.assertEqual(eval(code, dict(names)), statement)

    def test_row_listings_preserve_names_and_invalid_rows(self) -> None:
        """A row string may refuse a name, split one into several, or read
        an axis that was a device's name. Such rows still list and read
        back, with either an open or a stated turning, even an invalid one."""
        halves = (
            (),
            ("M1",),
            ("M1", "M2"),
            ("",),
            ("M1 M2",),
            ("M1", "|", "M2"),
            ("M1|M2",),
            ("|",),
            ("tap",),
            ("tap", "M1"),
            ("M#1",),
            ("M1\n",),
            ("M1\r",),
            ("M1\tM2",),
            ("M1\u00a0M2",),
            ("M1\x00",),
            ('M"1', "M'2", "M\\3"),
        )
        names = {name: getattr(plan, name) for name in plan.__all__}
        for left, right, sd in itertools.product(
            halves, (None, *halves), (None, "up", "down", "UP")
        ):
            statement = Transistors(left, right, sd=cast(plan.Sd | None, sd))
            with self.subTest(statement=statement):
                self.assertEqual(eval(repr(statement), dict(names)), statement)
                p = dataclasses.replace(OTA, rows=(statement,))
                self.assertEqual(eval(p.describe(), dict(names)), p)

    def test_invalid_crossing_places_fall_back_to_their_constructor(self) -> None:
        """A place left in a complete plan is invalid, but its listing
        still reads back, even with a choice that crossing(...) refuses."""
        names = {name: getattr(plan, name) for name in plan.__all__}
        for style, pins in itertools.product(
            (None, "four_tracks", "unknown"), (None, "one", "both", "unknown")
        ):
            statement = CrossingPlace(
                "inp",
                rising=None,
                style=cast(plan.Style | None, style),
                pins=cast(plan.Pins | None, pins),
            )
            with self.subTest(style=style, pins=pins):
                self.assertEqual(eval(repr(statement), dict(names)), statement)
                p = dataclasses.replace(OTA, rows=cast(Any, (statement,)))
                self.assertEqual(eval(p.describe(), dict(names)), p)
                if "unknown" in (style, pins):
                    self.assertTrue(repr(statement).startswith("CrossingPlace("))

    def test_describe_lists_the_plan(self) -> None:
        self.assertEqual(
            OTA.describe(),
            """\
RowsPlan(
    rows=(
        tap("vdd"),  # rows[0]
        row("M3 | M4", sd="up"),  # rows[1]
        row("M1 | M2", sd="up"),  # rows[2]
        row("M5 M6 | M6 M5", sd="down"),  # rows[3]
        tap("vss"),  # rows[4]
    ),
    twins=(
        Twins("out", "x"),
    ),
    crossings=(),
    ports=(
        Port("inp", reach="full"),
        Port("inn", reach="full"),
        Port("out", reach="full"),
        Port("ibias", reach="full"),
        Port("vdd", reach="full"),
        Port("vss", reach="full"),
    ),
    columns=segs("inn out ibias vdd vss tail"),
    channels=(
        tracks(),  # channels[0], above tap("vdd")
        tracks("x out"),  # channels[1], between tap("vdd") and "M3 | M4"
        tracks("tail x out"),  # channels[2], between "M3 | M4" and "M1 | M2"
        tracks("inp ibias inn"),  # channels[3], between "M1 | M2" and "M5 M6 | M6 M5"
        tracks("tail ibias"),  # channels[4], between "M5 M6 | M6 M5" and tap("vss")
        tracks(),  # channels[5], below tap("vss")
    ),
)""",
        )
        self.assertEqual(repr(OTA), OTA.describe())
        self.assertEqual(
            ODD.describe(),
            """\
RowsPlan(
    rows=(
        tap(""),  # rows[0]
        Transistors((), sd="up"),  # rows[1]
        Transistors((), ("M1\\n", "M2\\r\\x00"), sd="down"),  # rows[2]
    ),
    twins=(
        Twins("", ""),
    ),
    crossings=(
        Crossing("", "", style="four_tracks", pins="one"),
    ),
    ports=(
        Port("", reach="full"),
    ),
    columns=(Seg("a b"), Seg("", "X"), Seg("q", "X")),
    channels=(
        Channel(((), segs("q(X)"))),  # channels[0], above tap("")
        Channel(((Seg("a(L)"),),)),  # channels[1], between tap("") and ""
        tracks("q(X)"),  # channels[2], between "" and "| M1\\n M2\\r\\x00"
        tracks(),  # channels[3], below "| M1\\n M2\\r\\x00"
        tracks(),  # channels[4], beyond the rows
    ),
)""",
        )

    def test_the_listing_gives_the_plan_back(self) -> None:
        names = {name: getattr(plan, name) for name in plan.__all__}
        for name, p in PLANS.items():
            with self.subTest(name):
                self.assertEqual(eval(p.describe(), dict(names)), p)


class SourceTest(unittest.TestCase):
    maxDiff = None

    def test_a_statement_gets_the_line_that_makes_it(self) -> None:
        row, here = Transistors(("M1",), sd="up"), _here()
        self.assertEqual(row.source, here)
        channel, here = tracks("a / b"), _here()
        self.assertEqual(channel.source, here)
        here = _here(1)
        p = RowsPlan(
            rows=(Taps("vss"),),
            twins=(),
            crossings=(),
            ports=(),
            columns=(),
            channels=(tracks(), tracks()),
        )
        self.assertEqual(p.source, here)
        self.assertEqual(p.rows[0].source, _here(-8))
        self.assertEqual(p.channels[1].source, _here(-4))

    def test_a_helper_names_its_own_line(self) -> None:
        def taps(net: str) -> Taps:
            return Taps(net)

        line = _here(-2)
        self.assertEqual(taps("vdd").source, line)

    def test_sources_take_no_part_in_equality(self) -> None:
        a, b = Taps("vdd", source="a.py:1"), Taps("vdd", source="b.py:2")
        self.assertEqual(a, b)
        self.assertEqual(hash(a), hash(b))
        self.assertEqual(dataclasses.replace(a).source, "a.py:1")
        self.assertIsNone(Twins("a", "b", source=None).source)

    def test_an_edit_puts_its_line_on_what_it_changes(self) -> None:
        edited, here = OTA.with_row(3, sd="up"), _here()
        self.assertEqual(edited.source, here)
        self.assertEqual(edited.rows[3].source, here)
        self.assertEqual(edited.rows[2].source, OTA.rows[2].source)
        edited, here = OTA.with_tracks(2, "out x tail"), _here()
        self.assertEqual(edited.source, here)
        self.assertEqual(edited.channels[2].source, here)
        self.assertEqual(edited.channels[1].source, OTA.channels[1].source)
        edited, here = QUAD.crossing("o1", rising="o2"), _here()
        self.assertEqual(edited.source, here)
        self.assertEqual(edited.crossings[1].source, here)
        self.assertEqual(edited.crossings[0].source, QUAD.crossings[0].source)
        top = QUAD.crossing("i1", channel=0)
        edited, here = top.crossings_from_bottom("o1", "i1"), _here()
        self.assertEqual(edited.source, here)
        self.assertEqual(edited.crossings[1].source, top.crossings[0].source)
        edited, here = OTA.with_twins("out x"), _here()
        self.assertEqual(edited.source, here)
        self.assertEqual(edited.twins[0].source, here)
        edited, here = OTA.with_columns("inn"), _here()
        self.assertEqual(edited.source, here)
        edited, here = QUAD.port("o1", reach="full"), _here()
        self.assertEqual(edited.source, here)
        self.assertEqual(edited.ports[2].source, here)
        self.assertEqual(edited.ports[3].source, QUAD.ports[3].source)


class EditTest(unittest.TestCase):
    maxDiff = None

    def assertFails(self, message: str) -> Any:
        """Checks that the block raises a PlanError of `message`, after the
        test's line."""
        return self.assertRaisesRegex(
            PlanError, r"^plan_test\.py:\d+: " + re.escape(message) + "$"
        )

    def test_with_row_turns_a_row(self) -> None:
        edited = OTA.with_row(3, sd="up")
        self.assertEqual(
            edited.rows[3], Transistors(("M5", "M6"), ("M6", "M5"), sd="up")
        )
        self.assertEqual(dataclasses.replace(edited, rows=OTA.rows), OTA)
        has = "the plan's rows of transistors are rows[1], rows[2] and rows[3]"
        with self.assertFails(
            'with_row(0, sd="up"): rows[0] is tap("vdd"), which has no sources and '
            f"drains to turn; {has}"
        ):
            OTA.with_row(0, sd="up")
        for k in (5, -1):
            with self.subTest(k):
                with self.assertFails(
                    f'with_row({k}, sd="up"): the plan has no rows[{k}]; {has}'
                ):
                    OTA.with_row(k, sd="up")
        taps = dataclasses.replace(OTA, rows=(Taps("vdd"),))
        with self.assertFails(
            'with_row(0, sd="up"): rows[0] is tap("vdd"), which has no sources and '
            "drains to turn; the plan has no rows of transistors"
        ):
            taps.with_row(0, sd="up")

    def test_with_row_puts_dummies_at_a_rows_ends(self) -> None:
        """With the row's turning kept, or turned too; and refused at once,
        with the edit's line, where it gives neither, or dummies that
        aren't a whole number from 0, whatever the schematic."""
        edited, here = OTA.with_row(2, dummies=1), _here()
        self.assertEqual(
            edited.rows[2], Transistors(("M1",), ("M2",), sd="up", dummies=1)
        )
        self.assertEqual(edited.rows[2].source, here)
        self.assertEqual(edited.source, here)
        both = OTA.with_row(3, sd="up", dummies=2)
        self.assertEqual(
            both.rows[3],
            Transistors(("M5", "M6"), ("M6", "M5"), sd="up", dummies=2),
        )
        self.assertEqual(
            edited.with_row(2, sd="down").rows[2],
            Transistors(("M1",), ("M2",), sd="down", dummies=1),
        )
        self.assertEqual(edited.with_row(2, dummies=0).rows[2], OTA.rows[2])
        with self.assertFails(
            'with_row(2): give sd, the row\'s turning ("up" or "down"), dummies, the '
            "dummy fingers at each of its ends, or both"
        ):
            OTA.with_row(2)
        for wrong, shown in ((-1, "-1"), (1.5, "1.5"), (True, "True")):
            with self.subTest(shown):
                with self.assertFails(
                    f"with_row(2, dummies={shown}): dummies is {shown}; a row's "
                    "dummies are a whole number from 0, the dummy fingers at each of "
                    "its ends"
                ):
                    OTA.with_row(2, dummies=cast(Any, wrong))
        has = "the plan's rows of transistors are rows[1], rows[2] and rows[3]"
        with self.assertFails(
            'with_row(0, dummies=1): rows[0] is tap("vdd"), which has no transistors '
            f"to put dummies beside; {has}"
        ):
            OTA.with_row(0, dummies=1)
        with self.assertFails(
            'with_row(4, sd="up", dummies=1): rows[4] is tap("vss"), which has no '
            "sources and drains to turn or transistors to put dummies beside; "
            f"{has}"
        ):
            OTA.with_row(4, sd="up", dummies=1)

    def test_with_twins_gives_every_pair(self) -> None:
        self.assertEqual(OTA.with_twins().twins, ())
        self.assertEqual(
            OTA.with_twins("x out", "a b").twins, (Twins("x", "out"), Twins("a", "b"))
        )
        cases = {
            ("",): 'with_twins(""): "" names no net; a pair of twins is two names, as '
            '"out x"',
            ("out",): 'with_twins("out"): "out" names one net; a pair of twins is two '
            'names, as "out x"',
            ("out x y",): 'with_twins("out x y"): "out x y" names 3 nets; a pair of '
            'twins is two names, as "out x"',
            ("out out",): 'with_twins("out out"): "out out" pairs out with itself; a '
            "net's twin is another net",
            ("out x", "x y"): 'with_twins("out x", "x y"): x is in "out x" and "x y"; '
            "a net is in one pair of twins at most",
        }
        for pairs, message in cases.items():
            with self.subTest(message):
                with self.assertFails(message):
                    OTA.with_twins(*pairs)

    def test_crossing_changes_a_pair(self) -> None:
        edited = QUAD.crossing("o2", rising="o2")
        self.assertEqual(
            edited.crossings,
            (QUAD.crossings[0], Crossing("o2", "o1", style="four_tracks", pins="both")),
        )
        self.assertEqual(
            QUAD.crossing("o1", pins="one").crossings[1],
            Crossing("o1", "o2", style="four_tracks", pins="one"),
        )
        self.assertEqual(QUAD.crossing("i1", rising="i1").crossings, QUAD.crossings)
        self.assertEqual(QUAD.crossing("i2").crossings, QUAD.crossings)
        self.assertEqual(
            QUAD.crossing("i2", style="four_tracks", pins="one").crossings,
            QUAD.crossings,
        )
        with self.assertFails(
            'crossing("out", style="four_tracks"): out crosses nothing; the plan\'s '
            "crossings are i1/i2 and o1/o2"
        ):
            QUAD.crossing("out", style="four_tracks")
        with self.assertFails(
            'crossing("o1", rising="i1"): i1 isn\'t in o1\'s crossing, o1/o2; the net '
            "that rises is o1 or o2"
        ):
            QUAD.crossing("o1", rising="i1")
        with self.assertFails(
            'crossing("out", pins="one"): out crosses nothing; the plan has no crossings'
        ):
            OTA.crossing("out", pins="one")
        twice = dataclasses.replace(
            QUAD,
            crossings=QUAD.crossings
            + (Crossing("o1", "x", style="four_tracks", pins="one"),),
        )
        with self.assertFails(
            'crossing("o1", rising="o2"): o1 is in crossings[1], o1/o2 and '
            "crossings[2], o1/x; a net is in one crossing at most"
        ):
            twice.crossing("o1", rising="o2")

    def test_crossing_moves_a_pair_to_another_channel(self) -> None:
        """The crossings stay listed from the lowest up: one moved below
        another goes before it, and one moved into a channel keeps its
        place in the list among those there."""
        outputs = QUAD.crossings[1]
        edited = QUAD.crossing("o2", channel=5)
        self.assertEqual(
            edited.crossings,
            (dataclasses.replace(outputs, channel=5), QUAD.crossings[0]),
        )
        self.assertEqual(edited.crossings[0].source, _here(-5))
        self.assertEqual(
            QUAD.crossing("i1", channel=0).crossings,
            (dataclasses.replace(QUAD.crossings[0], channel=0), outputs),
        )
        self.assertEqual(
            QUAD.crossing("o1", channel=3).crossings,
            (QUAD.crossings[0], dataclasses.replace(outputs, channel=3)),
        )
        self.assertEqual(QUAD.crossing("i2", channel=3), QUAD)
        with self.assertFails(
            'crossing("i1", channel=7): the plan has no channels[7]; its channels '
            "are channels[0] to channels[6]"
        ):
            QUAD.crossing("i1", channel=7)
        with self.assertFails(
            'crossing("i1", channel=-1): the plan has no channels[-1]; its channels '
            "are channels[0] to channels[6]"
        ):
            QUAD.crossing("i1", channel=-1)

    def test_crossings_from_bottom_orders_every_pair(self) -> None:
        """In any order within a channel, and across channels from the
        lowest up, as the plan lists them: in QUAD, the inputs cross in
        channel 3, below the outputs in channel 0."""
        top = QUAD.crossing("i1", channel=0)
        edited = top.crossings_from_bottom("o2", "i1")
        self.assertEqual(edited.crossings, top.crossings[::-1])
        self.assertEqual(edited.crossings_from_bottom("i2", "o1"), top)
        self.assertEqual(QUAD.crossings_from_bottom("i2", "o1"), QUAD)
        self.assertEqual(OTA.crossings_from_bottom(), OTA)
        with self.assertFails(
            'crossings_from_bottom("o1", "i1"): i1/i2 crosses in channels[3], lower '
            "than o1/o2, in channels[0], which is named before it; name the "
            "crossings from the lowest up: those of lower channels, which have "
            "higher numbers, first"
        ):
            QUAD.crossings_from_bottom("o1", "i1")
        with self.assertFails(
            'crossings_from_bottom("o1"): i1/i2 is left out; name every crossing once, '
            "by one of its nets"
        ):
            QUAD.crossings_from_bottom("o1")
        with self.assertFails(
            "crossings_from_bottom(): i1/i2 and o1/o2 are left out; name every "
            "crossing once, by one of its nets"
        ):
            QUAD.crossings_from_bottom()
        with self.assertFails(
            'crossings_from_bottom("o1", "o2", "i1"): o1 and o2 both name o1/o2; name '
            "every crossing once, by one of its nets"
        ):
            QUAD.crossings_from_bottom("o1", "o2", "i1")
        with self.assertFails(
            'crossings_from_bottom("out", "inn"): out crosses nothing; the plan\'s '
            "crossings are i1/i2 and o1/o2"
        ):
            QUAD.crossings_from_bottom("out", "inn")

    def test_port_changes_a_reach(self) -> None:
        edited = QUAD.port("o2", reach="full")
        self.assertEqual(edited.ports[3], Port("o2", reach="full"))
        self.assertEqual(dataclasses.replace(edited, ports=QUAD.ports), QUAD)
        self.assertEqual(QUAD.port("i1", reach="bottom"), QUAD)
        with self.assertFails(
            'port("out", reach="top"): no Port names out; the plan\'s ports are i1, '
            "i2, o1, o2, b, bias, vdd and vss"
        ):
            QUAD.port("out", reach="top")
        none = dataclasses.replace(QUAD, ports=())
        with self.assertFails(
            'port("o1", reach="top"): no Port names o1; the plan has no ports'
        ):
            none.port("o1", reach="top")
        twice = dataclasses.replace(
            QUAD, ports=QUAD.ports + (Port("o1", reach="full"),)
        )
        with self.assertFails(
            'port("o1", reach="full"): o1 is in ports[2] and ports[8]; a port is in '
            "one Port at most"
        ):
            twice.port("o1", reach="full")

    def test_with_columns_gives_a_new_order(self) -> None:
        order = (Seg("i2", "R"), Seg("o1", "L"), Seg("b"))
        self.assertEqual(QUAD.with_columns("i2(R) o1(L) b").columns, order)
        self.assertEqual(QUAD.with_columns(order).columns, order)
        self.assertEqual(QUAD.with_columns(list(order)).columns, order)
        with self.assertFails(
            'with_columns("o1(L) b o1(L)"): o1(L) is listed twice; list each column once'
        ):
            QUAD.with_columns("o1(L) b o1(L)")
        with self.assertFails(
            'with_columns([Seg("b"), Seg("b")]): b is listed twice; list each column '
            "once"
        ):
            QUAD.with_columns([Seg("b"), Seg("b")])
        with self.assertFails(
            'with_columns("o1(l)"): "o1(l)" is no segment; a segment is a net\'s name, '
            "or the name and a part: net(L), net(R) or net(X)"
        ):
            QUAD.with_columns("o1(l)")

    def test_with_tracks_gives_a_channel_a_new_order(self) -> None:
        edited = OTA.with_tracks(2, "out x / tail")
        self.assertEqual(edited.channels[2], tracks("out x / tail"))
        self.assertEqual(dataclasses.replace(edited, channels=OTA.channels), OTA)
        self.assertEqual(OTA.with_tracks(5, tracks("vss")).channels[5], tracks("vss"))
        with self.assertFails(
            'with_tracks(6, "a"): the plan has no channels[6]; its channels are '
            "channels[0] to channels[5]"
        ):
            OTA.with_tracks(6, "a")
        empty = dataclasses.replace(OTA, channels=())
        with self.assertFails(
            'with_tracks(0, "a"): the plan has no channels[0]; it has none'
        ):
            empty.with_tracks(0, "a")
        with self.assertFails(
            'with_tracks(1, "out / x out"): out is listed twice; list each track once'
        ):
            OTA.with_tracks(1, "out / x out")
        with self.assertFails(
            'with_tracks(1, tracks("out out")): out is listed twice; list each track '
            "once"
        ):
            OTA.with_tracks(1, tracks("out out"))
        with self.assertFails(
            'with_tracks(1, "out /"): bands[1] is empty; "/" separates bands, each of '
            "one track or more"
        ):
            OTA.with_tracks(1, "out /")

    def test_edits_change_only_what_they_name(self) -> None:
        edits = {
            "with_row": OTA.with_row(1, sd="down"),
            "with_twins": OTA.with_twins("a b"),
            "with_columns": OTA.with_columns("tail"),
            "with_tracks": OTA.with_tracks(0, "a"),
            "port": OTA.port("out", reach="top"),
        }
        for name, edited in edits.items():
            with self.subTest(name):
                changed = [
                    f.name
                    for f in dataclasses.fields(RowsPlan)
                    if f.compare and getattr(edited, f.name) != getattr(OTA, f.name)
                ]
                self.assertEqual(len(changed), 1)


class ErrorTest(unittest.TestCase):
    maxDiff = None

    def test_validations_problems_name_their_statements(self) -> None:
        p = RowsPlan(
            rows=(
                Taps("vdd", source="ota_layout.py:28"),
                Transistors(("M3",), ("M4",), sd="up", source="ota_layout.py:29"),
                Transistors(("M1",), ("M2",), sd="up", source=None),
            ),
            twins=(Twins("x", "inp", source="ota_layout.py:34"),),
            crossings=(
                Crossing("outn", "inp", style="four_tracks", pins="one", source=None),
            ),
            ports=(Port("inp", reach="top", source="ota_layout.py:40"),),
            columns=segs("inn t"),
            channels=(
                Channel((), source="ota_layout.py:50"),
                Channel(((Seg("out"), Seg("x")),), source=None),
                Channel(((Seg("tail"),),), source="ota_layout.py:52"),
            ),
            source="ota_layout.py:24",
        )
        problems = [
            Problem(
                "",
                "3 channels for 3 rows",
                "a plan has one above each row and one below the last, 4",
            ),
            Problem(
                "rows[1]",
                "M3 and M4 differ in size",
                "mirrored places hold devices of one size",
            ),
            Problem("rows[2]", "wrong", "valid"),
            Problem(
                "twins[0]",
                "inp has an image, inn, so it can't be a twin",
                "the nets without an image here are out and x",
            ),
            Problem("crossings[0]", "inp isn't outn's image", "outn's image is outp"),
            Problem("ports[0]", "wrong", "valid"),
            Problem(
                "columns[1]",
                "t is in one place and isn't a port, so it has no column",
                "leave it out",
            ),
            Problem("channels[0]", "wrong", "valid"),
            Problem(
                "channels[2]",
                "inp has straps here but isn't listed",
                "this channel's tracks are tail, inp",
            ),
            Problem("channels[3]", "wrong", ""),
        ]
        error = PlanError.invalid(p, problems)
        self.assertEqual(error.problems, tuple(problems))
        self.assertEqual(
            str(error),
            "\n".join(
                [
                    "ota_layout.py:24: RowsPlan(...): 3 channels for 3 rows; a plan "
                    "has one above each row and one below the last, 4",
                    'ota_layout.py:29: row("M3 | M4", sd="up"): M3 and '
                    "M4 differ in size; mirrored places hold devices of one size",
                    'row("M1 | M2", sd="up"): wrong; valid',
                    'ota_layout.py:34: Twins("x", "inp"): inp has an image, inn, so it '
                    "can't be a twin; the nets without an image here are out and x",
                    'Crossing("outn", "inp", style="four_tracks", pins="one"): inp '
                    "isn't outn's image; outn's image is outp",
                    'ota_layout.py:40: Port("inp", reach="top"): wrong; valid',
                    "columns[1] t: t is in one place and isn't a port, so it has no "
                    "column; leave it out",
                    'ota_layout.py:50: channels[0] (above tap("vdd")): wrong; valid',
                    'ota_layout.py:52: channels[2] (below "M3 | M4"): inp has straps '
                    "here but isn't listed; this channel's tracks are tail, inp",
                    "channels[3]: wrong",
                    "",
                    "Plan:",
                    p.describe(),
                ]
            ),
        )

    def test_problems_past_the_rows_and_at_other_paths(self) -> None:
        """A channel past the last row's, one below a row whose names need
        escapes, and two paths that name no statement, printed as they are,
        without a source: one past the last row, and one into a row, where
        a validator gives the row's path (see `Problem`)."""
        problems = [
            Problem("channels[4]", "a channel too many", "a plan of 3 rows has 4"),
            Problem("channels[3]", "wrong", "valid"),
            Problem("rows[3]", "wrong", "valid"),
            Problem("rows[2].sd", "wrong", "valid"),
        ]
        error = PlanError.invalid(ODD, problems)
        self.assertEqual(
            str(error),
            "\n".join(
                [
                    f"{ODD.channels[4].source}: channels[4] (beyond the rows): a "
                    "channel too many; a plan of 3 rows has 4",
                    f'{ODD.channels[3].source}: channels[3] (below "| M1\\n '
                    'M2\\r\\x00"): wrong; valid',
                    "rows[3]: wrong; valid",
                    "rows[2].sd: wrong; valid",
                    "",
                    "Plan:",
                    ODD.describe(),
                ]
            ),
        )

    def test_plan_errors_are_rows_errors(self) -> None:
        self.assertTrue(issubclass(PlanError, RowsError))
        self.assertTrue(issubclass(RowsError, ValueError))
        error = PlanError.invalid(OTA, [Problem("rows[1]", "wrong", "valid")])
        copied = pickle.loads(pickle.dumps(error))
        self.assertEqual(str(copied), str(error))
        self.assertEqual(copied.problems, error.problems)
        self.assertEqual(PlanError("edit").problems, ())


def _held(*items: Item) -> tuple[PartialRow, ...]:
    """The rows that `items` state, read as `Layout.rows` reads them: the
    row strings' sources from the call that holds them."""
    frame = inspect.currentframe()
    assert frame is not None
    caller: FrameType | None = frame.f_back
    return rows_of(items, caller)


def _row_strings() -> tuple[str, ...]:
    """Row strings, as a block's helper might return them."""
    return ("MB1 | MB1", "MB2 | MB2")


def _cached(name: str, text: str) -> None:
    """Puts `text` in `linecache` as the text of file `name`, as if it had
    been read when its code was loaded."""
    linecache.cache[name] = (len(text), None, text.splitlines(True), name)


class _Holder:
    """Holds items in a method's call, as `Layout` does."""

    def held(self, *items: Item) -> tuple[PartialRow, ...]:
        """The rows that `items` state, as `_held` reads them."""
        frame = inspect.currentframe()
        assert frame is not None
        return rows_of(items, frame.f_back)


class ItemsTest(unittest.TestCase):
    """The items that blocks write their rows as: `tap`, `row` and row
    strings, which `rows_of` reads into a partial plan's rows."""

    maxDiff = None

    def test_tap_and_row_make_statements(self) -> None:
        self.assertEqual(tap("vdd"), Taps("vdd"))
        self.assertEqual(
            row("M1 M2 | M1 M2", sd="up"),
            Transistors(("M1", "M2"), ("M1", "M2"), sd="up"),
        )
        self.assertEqual(row("M5"), Transistors(("M5",), sd=None))
        self.assertEqual(
            row("M3       | M4", sd="down"), Transistors(("M3",), ("M4",), sd="down")
        )
        made, here = row("M1 | M2"), _here()
        self.assertEqual(made.source, here)
        made, here = tap("vss"), _here()
        self.assertEqual(made.source, here)

    def test_row_puts_dummies_at_its_ends(self) -> None:
        """None by default, as a row string has none; and dummies that
        aren't a whole number from 0 are an error at once, after the line
        of the call of `row`, as validation would refuse them in a plan to
        draw."""
        self.assertEqual(row("M5").dummies, 0)
        self.assertEqual(
            row("M4 M4 | M4 M4", dummies=1),
            Transistors(("M4", "M4"), ("M4", "M4"), sd=None, dummies=1),
        )
        self.assertEqual(
            row("M1 | M2", sd="up", dummies=2),
            Transistors(("M1",), ("M2",), sd="up", dummies=2),
        )
        for wrong, shown in ((-1, "-1"), (2.0, "2.0"), (False, "False")):
            with self.subTest(shown):
                with self.assertRaises(PlanError) as raised:
                    row("M1 | M2", dummies=cast(Any, wrong))
                given = "" if wrong is False else f", dummies={shown}"
                self.assertEqual(
                    str(raised.exception),
                    f'{_here(-4)}: row("M1 | M2"{given}): dummies is {shown}; a '
                    "row's dummies are a whole number from 0, the dummy fingers at "
                    "each of its ends",
                )

    def test_crossing_makes_a_place_among_the_rows(self) -> None:
        """Which stands where it is among the items, with the line that
        made it; what it doesn't give is left to the generator."""
        place, here = crossing("inp"), _here()
        self.assertEqual(
            place, CrossingPlace("inp", rising=None, style=None, pins=None)
        )
        self.assertEqual(place.source, here)
        self.assertEqual(
            crossing("inp", rising="inn", pins="both"),
            CrossingPlace("inp", rising="inn", style=None, pins="both"),
        )
        rows = rows_of([tap("vdd"), "M1 M2 | M1 M2", place, "M2 M1 | M2 M1"])
        self.assertIs(rows[2], place)
        self.assertEqual(len(rows), 4)
        with self.assertRaises(PlanError) as raised:
            crossing("inp", style=cast(Any, "sideways"))
        self.assertEqual(
            str(raised.exception),
            f'{_here(-3)}: crossing("inp", style="sideways"): style is '
            '"sideways"; the choices are "four_tracks" and "two_tracks", or None leaves it to '
            "the generator",
        )
        with self.assertRaises(PlanError) as raised:
            crossing("inp", pins=cast(Any, "all"))
        self.assertEqual(
            str(raised.exception),
            f'{_here(-3)}: crossing("inp", pins="all"): pins is "all"; the choices '
            'are "one" and "both", or None leaves it to the generator',
        )

    def test_a_row_string_is_a_row_whose_turning_is_open(self) -> None:
        """And statements are kept as they were made, sources and all."""
        stated = row("M5 M6 | M6 M5", sd="down")
        rows = rows_of([tap("vdd"), "M3 | M4", stated, "M7", tap("vss")])
        self.assertEqual(
            rows,
            (
                Taps("vdd"),
                Transistors(("M3",), ("M4",), sd=None),
                Transistors(("M5", "M6"), ("M6", "M5"), sd="down"),
                Transistors(("M7",), sd=None),
                Taps("vss"),
            ),
        )
        self.assertIs(rows[2], stated)
        self.assertIsNone(rows[1].source)

    def test_a_row_strings_source_is_its_line_in_the_call(self) -> None:
        """A row string among the call's arguments, or in a tuple written
        out after `*`, has its own line; one from a helper has the call's
        line and its index, as the syntax doesn't show where it was
        written; those after it are counted from the end."""
        line = int(_here(1).split(":")[1])
        rows = _held(
            tap("vdd"),
            "M3 | M4",
            *("M1 | M2", "M0 | M0"),
            *_row_strings(),
            "M5",  # a comment
            tap("vss"),
        )
        self.assertEqual(
            [r.source for r in rows],
            [
                f"plan_test.py:{line + 1}",
                f"plan_test.py:{line + 2}",
                f"plan_test.py:{line + 3}",
                f"plan_test.py:{line + 3}",
                f"plan_test.py:{line}, item 4",
                f"plan_test.py:{line}, item 5",
                f"plan_test.py:{line + 5}",
                f"plan_test.py:{line + 6}",
            ],
        )
        rows, here = _held("M1", "M2"), _here()
        self.assertEqual([r.source for r in rows], [here, here])

    def test_without_its_file_a_row_strings_source_is_the_calls_line(self) -> None:
        """In code that has no file, such as code given to `eval`, a row
        string has the call's line and its index; without a call, none."""
        names = {"_held": _held, "tap": tap}
        code = '_held(\n    tap("vdd"),\n    "M1",\n)'
        rows = eval(compile(code, "<generated>", "eval"), names)
        self.assertEqual(rows[1].source, "<generated>:1, item 1")
        self.assertIsNone(rows_of(["M1"])[0].source)

    def test_a_file_that_no_longer_holds_the_call_gives_the_calls_line(
        self,
    ) -> None:
        """A file whose call at the call's position has other strings, as
        when it changed after it was loaded: the row strings have the
        call's line and their indices, not the lines of strings that
        aren't theirs."""
        name = "/nowhere/stale_layout.py"
        stale = '_held(\n    "M3",\n    "M4",\n)\n'
        _cached(name, stale)
        self.addCleanup(linecache.cache.pop, name, None)
        code = compile('_held(\n    "M1",\n    "M2",\n)\n', name, "eval")
        rows = eval(code, {"_held": _held})
        self.assertEqual(
            [r.source for r in rows],
            ["stale_layout.py:1, item 0", "stale_layout.py:1, item 1"],
        )
        # The same file, holding the call as it ran.
        ran = '_held(\n    "M1",\n    "M2",\n)\n'
        _cached(name, ran)
        rows = eval(code, {"_held": _held})
        self.assertEqual(
            [r.source for r in rows], ["stale_layout.py:2", "stale_layout.py:3"]
        )

    def test_items_that_the_call_doesnt_show_give_the_calls_line(self) -> None:
        """A call that holds more items than its arguments show, as a
        `functools.partial` gives its own first: the row strings have the
        call's line and their indices, as their places among the written
        arguments aren't theirs among the items."""
        held = functools.partial(_held, "M0")
        first, second = "M1", "M2"
        line = int(_here(1).split(":")[1])
        rows = held(
            first,
            second,
        )
        self.assertEqual(
            [r.source for r in rows],
            [f"plan_test.py:{line}, item {k}" for k in range(3)],
        )

    def test_a_method_call_after_its_receiver_is_found_by_its_end(self) -> None:
        """Python moves the start of a method call's instruction to the
        method's name where that is on a later line than the receiver, so
        the call is found by where it ends; its line, for an error, is the
        method's name's."""
        holder = _Holder()
        # fmt: off
        line = int(_here(1).split(":")[1])
        rows = (
            holder
            .held(
                "M1",
                "M2",
            )
        )
        # fmt: on
        self.assertEqual(
            [r.source for r in rows],
            [f"plan_test.py:{line + 3}", f"plan_test.py:{line + 4}"],
        )
        # fmt: off
        line = int(_here(2).split(":")[1])
        with self.assertRaises(PlanError) as raised:
            (
                holder
                .held(
                    "M1",
                    cast(Any, 7),
                )
            )
        # fmt: on
        self.assertTrue(
            str(raised.exception).startswith(
                f"plan_test.py:{line + 2}: item 1 is an int"
            ),
            str(raised.exception),
        )

    def test_strings_that_arent_rows_are_errors(self) -> None:
        """At once, after the string's source, or the line of the call of
        `row`."""
        cases = {
            "M1 | M2 | M3": 'it has 2 axes; a row has at most one "|"',
            "M1|M2": '"M1|M2" isn\'t a device\'s name; "|", the axis, stands '
            'apart from the names, as in "M1 | M2"',
            "M1 M2 | M3": "it names 2 devices left of the axis and 1 right of it; a "
            "mirrored row names as many on each side, each the mirror image of the "
            "one at the mirrored place",
            "M1 | M2 M3": "it names 1 device left of the axis and 2 right of it; a "
            "mirrored row names as many on each side, each the mirror image of the "
            "one at the mirrored place",
            "": "it names no devices; a row names one or more",
            " | ": "it names no devices; a row names one or more",
            "tap vss": 'a row string names devices; write a tap row as tap("vss")',
            "tap": "a row string names devices; write a tap row as tap(net)",
            "M1 | M2  # the pair": "a row string names devices; write a comment "
            "after it, as Python's",
            "tap vdd\nMP\nMN\ntap vss": "a row string is one row; give each row "
            'as an item of its own, from the top down, as tap("vdd"), "M3 | M4", '
            '"M1 | M2", tap("vss")',
        }
        for text, message in cases.items():
            with self.subTest(text):
                with self.assertRaises(PlanError) as raised:
                    row(text, sd="up")
                self.assertEqual(
                    str(raised.exception),
                    f'{_here(-3)}: row({plan._quote(text)}, sd="up"): {message}',
                )
                with self.assertRaises(PlanError) as raised:
                    _held(tap("vdd"), text)
                self.assertEqual(
                    str(raised.exception),
                    f"{_here(-3)}: {plan._quote(text)}: {message}",
                )

    def test_a_turning_that_isnt_one_is_an_error(self) -> None:
        """At once, after the line of the call of `row`, as validation
        would refuse it in a plan to draw."""
        with self.assertRaises(PlanError) as raised:
            row("M1 | M2", sd=cast(Any, "Up"))
        self.assertEqual(
            str(raised.exception),
            f'{_here(-3)}: row("M1 | M2", sd="Up"): sd is "Up"; a row\'s sources '
            'and drains are "up" or "down", or None leaves its turning open',
        )

    def test_items_that_arent_rows_are_errors(self) -> None:
        """After the call's line: a plan, which is complete, and anything
        else that isn't an item."""
        cases: list[tuple[object, str]] = [
            (
                OTA,
                "item 1 is a RowsPlan; a plan is complete, so draw it alone, as "
                "layout.rows(plan)",
            ),
            (Twins("a", "b"), "item 1 is a Twins"),
            (7, "item 1 is an int"),
            (
                (tap("vdd"),),
                "item 1 is a tuple; write * before it to put its rows among the items",
            ),
        ]
        for item, message in cases:
            with self.subTest(message):
                with self.assertRaises(PlanError) as raised:
                    _held("M1", cast(Any, item))
                self.assertEqual(
                    str(raised.exception),
                    f"{_here(-3)}: {message}; an item is a row string, such as "
                    '"M1 | M2", a row that tap(...) or row(...) makes, a '
                    "crossing(...) or a group(...)",
                )

    def test_a_row_whose_turning_is_open_lists_as_code(self) -> None:
        """Such a plan isn't one to draw or to store, but messages list it,
        and the listing reads back."""
        rows = (*OTA.rows[:2], row("M1 | M2"), *OTA.rows[3:])
        p = dataclasses.replace(OTA, rows=rows)
        self.assertIn('row("M1 | M2"),  # rows[2]', p.describe())
        names = {name: getattr(plan, name) for name in plan.__all__}
        self.assertEqual(eval(p.describe(), dict(names)), p)


def _grouped_rows(*items: Item) -> Group:
    """A group of `items`, named "pair", made as a block makes one."""
    return group(name="pair", rows=items)


class GroupsTest(unittest.TestCase):
    """Groups of a plan's rows: the item that makes one, its listing, the
    cell's rows, the edits that name a group or a row of the cell, and the
    messages that name a statement in a group by its path."""

    maxDiff = None

    def assertFails(self, message: str) -> Any:
        """Checks that the block raises a PlanError of `message`, after the
        test's line."""
        return self.assertRaisesRegex(
            PlanError, r"^plan_test\.py:\d+: " + re.escape(message) + "$"
        )

    def test_group_makes_a_group(self) -> None:
        """Its rows read as a call's items, each row string a row whose
        turning is open; its extent shared and its columns any unless given;
        and the line of its call as its source."""
        stated = row("M2 M1 | M2 M1", sd="up")
        here = _here(1)
        made = group(name="quad", rows=("M1 M2 | M1 M2", crossing("i1"), stated))
        self.assertEqual(
            made,
            Group(
                "quad",
                (
                    Transistors(("M1", "M2"), ("M1", "M2"), sd=None),
                    CrossingPlace("i1", rising=None, style=None, pins=None),
                    stated,
                ),
                extent="shared",
                columns="any",
            ),
        )
        self.assertEqual(made.source, here)
        self.assertIs(made.rows[2], stated)
        inner = group(name="inner", rows=("M1",))
        outer = group(name="outer", extent="shared", rows=(tap("vss"), inner))
        self.assertIs(outer.rows[1], inner)
        self.assertEqual(outer.extent, "shared")
        self.assertEqual(
            rows_of([tap("vdd"), outer, "M5"])[1], outer, "an item among items"
        )

    def test_a_groups_row_strings_take_their_lines(self) -> None:
        """In its `rows=`, as among a call's arguments: each its own line,
        those from a helper behind `*` the group's line and their index,
        and those of a `rows=` that isn't a tuple written out the group's
        line and their index too."""
        line = int(_here(1).split(":")[1])
        made = group(
            name="pair",
            rows=(
                "M1 | M2",
                *_row_strings(),
                "M2 | M1",  # a comment
            ),
        )
        self.assertEqual(
            [r.source for r in made.rows],
            [
                f"plan_test.py:{line + 3}",
                f"plan_test.py:{line}, item 1",
                f"plan_test.py:{line}, item 2",
                f"plan_test.py:{line + 5}",
            ],
        )
        line = int(_here(1).split(":")[1])
        made = group(name="pair", rows=_row_strings())
        self.assertEqual(
            [r.source for r in made.rows],
            [f"plan_test.py:{line}, item 0", f"plan_test.py:{line}, item 1"],
        )
        # A group in a group: each reads its own rows.
        line = int(_here(1).split(":")[1])
        outer = group(
            name="outer",
            rows=(
                "M0",
                group(
                    name="inner",
                    rows=("M1",),
                ),
            ),
        )
        inner = outer.rows[1]
        assert isinstance(inner, Group)
        self.assertEqual(outer.rows[0].source, f"plan_test.py:{line + 3}")
        self.assertEqual(inner.source, f"plan_test.py:{line + 4}")
        self.assertEqual(inner.rows[0].source, f"plan_test.py:{line + 6}")

    def test_group_refuses_at_once_what_no_plan_takes(self) -> None:
        """After its line: a name that isn't letters, digits and "_", a
        choice that isn't one, rows that aren't a tuple, a string as rows
        where a tuple of one row was meant, and an item that isn't one."""
        with self.assertFails(
            'group(name="the pair", ...): name is "the pair"; a group\'s name is '
            'letters, digits and "_"'
        ):
            group(name="the pair", rows=("M1",))
        with self.assertFails(
            'group(name="pair", extent="own", ...): extent is "own"; the only '
            'choice is "shared"'
        ):
            group(name="pair", extent=cast(Any, "own"), rows=("M1",))
        with self.assertFails(
            'group(name="pair", columns="none", ...): columns is "none"; the '
            'choices are "any" and "clear"'
        ):
            group(name="pair", columns=cast(Any, "none"), rows=("M1",))
        with self.assertFails(
            'group(name="pair", ...): rows is a str; for one row, write '
            'rows=("M1 | M2",); a group\'s rows are a tuple'
        ):
            group(name="pair", rows=cast(Any, "M1 | M2"))
        with self.assertFails(
            'group(name="pair", ...): rows is a list; a group\'s rows are a tuple'
        ):
            group(name="pair", rows=cast(Any, ["M1"]))
        with self.assertRaisesRegex(
            PlanError, r"^plan_test\.py:\d+: item 1 is an int; an item is a row "
        ):
            group(name="pair", rows=("M1", cast(Any, 7)))
        with self.assertRaisesRegex(
            PlanError, r'^plan_test\.py:\d+: "M1 \| M2 \| M3": it has 2 axes'
        ):
            group(name="pair", rows=("M1 | M2 | M3",))
        with self.assertRaisesRegex(
            PlanError, r"^plan_test\.py:\d+: there are no rows"
        ):
            group(name="pair", rows=())

    def test_groups_print_as_code_that_makes_them(self) -> None:
        """A group as the item that makes it, with `columns=` where it isn't
        "any"; one that the item can't make (its name, a choice, no rows,
        rows that aren't a tuple) as its constructor. Either reads back,
        alone and in a plan's listing."""
        quad = GROUPED.group("quad")
        self.assertEqual(
            repr(quad),
            'group(name="quad", columns="clear", rows=(row("M1 M2 | M1 M2", '
            'sd="up"), row("M2 M1 | M2 M1", sd="up")))',
        )
        one = Group("pair", (Taps("vss"),), extent="shared", columns="any")
        self.assertEqual(repr(one), 'group(name="pair", rows=(tap("vss"),))')
        names = {name: getattr(plan, name) for name in plan.__all__}
        odd: list[Group] = [
            Group("a b", (Taps("vss"),), extent="shared", columns="any"),
            Group("pair", (), extent="shared", columns="any"),
            Group("pair", (Taps("vss"),), extent=cast(Any, "own"), columns="any"),
            Group("pair", (Taps("vss"),), extent="shared", columns=cast(Any, 7)),
            Group("pair", cast(Any, [Taps("vss")]), extent="shared", columns="any"),
            Group(cast(Any, None), (Taps("vss"),), extent="shared", columns="any"),
        ]
        for statement in [quad, one, *odd]:
            with self.subTest(statement=statement):
                self.assertEqual(eval(repr(statement), dict(names)), statement)
                p = dataclasses.replace(OTA, rows=(statement,))
                self.assertEqual(eval(p.describe(), dict(names)), p)
        self.assertEqual(
            repr(odd[0]),
            'Group("a b", (tap("vss"),), extent="shared", columns="any")',
        )

    def test_describe_lists_groups_with_their_rows(self) -> None:
        """Each group over several lines, its rows inside it; each row with
        its path, and the cell's row where they differ; each channel with
        the cell's rows it is between, and the group that it is in."""
        listing = GROUPED.describe()
        self.assertIn(
            """\
    rows=(
        tap("vdd"),  # rows[0]
        group(  # rows[1]
            name="core",
            rows=(
                row("M3 | M4", sd="down"),  # rows[1].rows[0] (the cell's row 1)
                group(  # rows[1].rows[1]
                    name="quad",
                    columns="clear",
                    rows=(
                        row("M1 M2 | M1 M2", sd="up"),  # rows[1].rows[1].rows[0] (the cell's row 2)
                        row("M2 M1 | M2 M1", sd="up"),  # rows[1].rows[1].rows[1] (the cell's row 3)
                    ),
                ),
            ),
        ),
        row("M0 | M0", sd="down", dummies=1),  # rows[2] (the cell's row 4)
        tap("vss"),  # rows[3] (the cell's row 5)
    ),""",
            listing,
        )
        self.assertIn(
            """\
        tracks("t / vdd / o1(R) o2(L) o1(L) o2(R)"),  # channels[2], between "M3 | M4" and "M1 M2 | M1 M2", in core
        tracks("t o1(L) o1(R) o2(L) o2(R) / i1(L) i2(R) i1(R) i2(L)"),  # channels[3], between "M1 M2 | M1 M2" and "M2 M1 | M2 M1", in quad
        tracks("bias i1(R) i2(L) i1(L) i2(R)"),  # channels[4], between "M2 M1 | M2 M1" and "M0 | M0"
""",
            listing,
        )
        # But for the rows' and the channels' comments, the rows' listing is
        # QUAD's.
        self.assertEqual(
            listing.split("    twins=")[1],
            QUAD.describe()
            .split("    twins=")[1]
            .replace(
                '"M3 | M4" and "M1 M2 | M1 M2"',
                '"M3 | M4" and "M1 M2 | M1 M2", in core',
            )
            .replace(
                '"M1 M2 | M1 M2" and "M2 M1 | M2 M1"',
                '"M1 M2 | M1 M2" and "M2 M1 | M2 M1", in quad',
            ),
        )

    def test_the_cells_rows_are_the_groups_rows_in_their_places(self) -> None:
        self.assertEqual(GROUPED.cell_rows(), QUAD.rows)
        self.assertEqual(QUAD.cell_rows(), QUAD.rows)
        self.assertEqual(cell_of(GROUPED.rows), QUAD.rows)
        self.assertEqual(
            [(g.path, g.group.name, g.first, g.last) for g in grouped(GROUPED.rows)],
            [("rows[1]", "core", 1, 3), ("rows[1].rows[1]", "quad", 2, 3)],
        )
        self.assertEqual(grouped(QUAD.rows), ())
        # A partial plan's places are no rows of the cell.
        partial = (
            Taps("vdd"),
            group(name="pair", rows=("M1", crossing("i1"), "M2")),
            Taps("vss"),
        )
        self.assertEqual(len(cell_of(partial)), 4)
        self.assertEqual([(g.first, g.last) for g in grouped(partial)], [(1, 2)])

    def test_a_group_and_its_rows_by_name(self) -> None:
        self.assertEqual(GROUPED.group("quad").name, "quad")
        self.assertEqual(GROUPED.row_of("quad"), 2)
        self.assertEqual(GROUPED.row_of("quad", 1), 3)
        self.assertEqual(GROUPED.row_of("core", 0), 1)
        self.assertEqual(
            GROUPED.row_name(2), "rows[1].rows[1].rows[0] (the cell's row 2)"
        )
        self.assertEqual(GROUPED.row_name(0), "rows[0]")
        self.assertEqual(QUAD.row_name(4), "rows[4]")
        with self.assertFails(
            'group("pair"): the plan has no group pair; its groups are core and quad'
        ):
            GROUPED.group("pair")
        with self.assertFails(
            'row_of("pair", 0): the plan has no group pair; it has none'
        ):
            QUAD.row_of("pair")
        with self.assertFails(
            'row_of("quad", 2): group quad has no row 2; its rows are 0 to 1'
        ):
            GROUPED.row_of("quad", 2)
        twice = dataclasses.replace(
            QUAD,
            rows=(
                Group("q", QUAD.rows[:3], extent="shared", columns="any"),
                Group("q", QUAD.rows[3:], extent="shared", columns="any"),
            ),
        )
        with self.assertFails(
            'group("q"): rows[0] and rows[1] are all named q; name each group once'
        ):
            twice.group("q")

    def test_with_row_numbers_the_cells_rows(self) -> None:
        """In a group or not; the groups around it keep their sources."""
        edited, here = GROUPED.with_row(3, sd="down"), _here()
        quad = edited.group("quad")
        self.assertEqual(
            quad.rows[1], Transistors(("M2", "M1"), ("M2", "M1"), sd="down")
        )
        self.assertEqual(quad.rows[1].source, here)
        self.assertEqual(quad.source, GROUPED.group("quad").source)
        self.assertEqual(edited.cell_rows(), QUAD.with_row(3, sd="down").rows)
        tail = GROUPED.with_row(4, dummies=2).cell_rows()[4]
        self.assertEqual(tail, dataclasses.replace(QUAD.rows[4], dummies=2))
        has = (
            "the plan's rows of transistors are rows[1].rows[0] (the cell's row 1), "
            "rows[1].rows[1].rows[0] (the cell's row 2), rows[1].rows[1].rows[1] "
            "(the cell's row 3) and rows[2] (the cell's row 4)"
        )
        with self.assertFails(f'with_row(6, sd="up"): the cell has no row 6; {has}'):
            GROUPED.with_row(6, sd="up")
        with self.assertFails(
            f'with_row(5, sd="up"): rows[3] (the cell\'s row 5) is tap("vss"), which '
            f"has no sources and drains to turn; {has}"
        ):
            GROUPED.with_row(5, sd="up")

    def test_group_rows_puts_rows_in_a_new_group(self) -> None:
        """Rows of one list of the plan, and groups whole, in a group
        inside the innermost group that holds them all; the channels as
        they were."""
        wrapped, here = QUAD.group_rows("quad", 2, 3, columns="clear"), _here()
        self.assertEqual(wrapped.source, here)
        self.assertEqual(wrapped.cell_rows(), QUAD.rows)
        self.assertEqual(wrapped.channels, QUAD.channels)
        self.assertEqual(wrapped.group("quad").rows, QUAD.rows[2:4])
        self.assertEqual(wrapped.group("quad").source, here)
        self.assertEqual(wrapped.group_rows("core", 1, 3), GROUPED)
        # Inside the innermost group that holds them, and around a group
        # whole.
        inner = GROUPED.group_rows("upper", 2, 2)
        self.assertEqual(
            [g.path for g in grouped(inner.rows)],
            ["rows[1]", "rows[1].rows[1]", "rows[1].rows[1].rows[0]"],
        )
        around = GROUPED.group_rows("all", 0, 5)
        self.assertEqual(
            [g.group.name for g in grouped(around.rows)], ["all", "core", "quad"]
        )
        self.assertEqual(
            GROUPED.group_rows("column", 1, 4).group("column").rows,
            GROUPED.rows[1:3],
        )
        with self.assertFails(
            'group_rows("x", 1, 2): the cell\'s rows 1 to 2 would cut group quad in '
            "two; group rows of one list of the plan, and groups whole"
        ):
            GROUPED.group_rows("x", 1, 2)
        with self.assertFails(
            'group_rows("x", 3, 4): the cell\'s rows 3 to 4 would cut group core in '
            "two; group rows of one list of the plan, and groups whole"
        ):
            GROUPED.group_rows("x", 3, 4)
        with self.assertFails(
            'group_rows("quad", 4, 4): the plan has a group quad; name each group once'
        ):
            GROUPED.group_rows("quad", 4, 4)
        with self.assertFails(
            'group_rows("x", 3, 6): the cell\'s rows are 0 to 5, so they have no rows '
            "3 to 6; give the first and the last of the rows to group, from the top"
        ):
            GROUPED.group_rows("x", 3, 6)
        with self.assertFails(
            'group_rows("x y", 1, 1): name is "x y"; a group\'s name is letters, '
            'digits and "_"'
        ):
            QUAD.group_rows("x y", 1, 1)

    def test_with_group_changes_what_attaches_to_it(self) -> None:
        edited, here = GROUPED.with_group("quad", extent="shared"), _here()
        self.assertEqual(edited, GROUPED)
        any_columns = GROUPED.with_group("quad", columns="any")
        self.assertEqual(any_columns.group("quad").columns, "any")
        self.assertEqual(any_columns.with_group("quad", columns="clear"), GROUPED)
        self.assertEqual(edited.group("quad").source, here)
        self.assertEqual(edited.group("core").source, GROUPED.group("core").source)
        with self.assertFails(
            'with_group("quad"): give extent, the group\'s extent, columns, or both'
        ):
            GROUPED.with_group("quad")
        with self.assertFails(
            'with_group("quad", columns="none"): columns is "none"; the choices '
            'are "any" and "clear"'
        ):
            GROUPED.with_group("quad", columns=cast(Any, "none"))
        with self.assertFails(
            'with_group("pair", extent="shared"): the plan has no group pair; its '
            "groups are core and quad"
        ):
            GROUPED.with_group("pair", extent="shared")

    def test_problems_in_groups_name_their_statements_by_their_paths(self) -> None:
        """A row in a group by its path and the cell's row, a row after a
        group by its path and the cell's row too, a group by its name, after
        its path if it is in another group, and a channel by the cell's rows
        and the group it is in."""
        p = dataclasses.replace(
            GROUPED,
            rows=(
                GROUPED.rows[0],
                dataclasses.replace(GROUPED.rows[1], source="quad_layout.py:21"),
                *GROUPED.rows[2:],
            ),
            source="quad_layout.py:20",
        )
        problems = [
            Problem("rows[1].rows[1].rows[0]", "wrong", "valid"),
            Problem("rows[2]", "wrong", ""),
            Problem("rows[1]", "wrong", ""),
            Problem("rows[1].rows[1]", "wrong", ""),
            Problem("rows[1].rows[2]", "wrong", ""),
            Problem("rows[1].rows[0].sd", "wrong", ""),
            Problem("channels[3]", "wrong", ""),
        ]
        # The statements that this file made have its lines as sources.
        rendered = str(PlanError.invalid(p, problems)).split("\n\nPlan:\n")[0]
        self.assertEqual(
            re.sub(r"^plan_test\.py:\d+: ", "", rendered, flags=re.MULTILINE),
            "\n".join(
                [
                    'rows[1].rows[1].rows[0] (the cell\'s row 2): row("M1 M2 | M1 M2", '
                    'sd="up"): wrong; valid',
                    'rows[2] (the cell\'s row 4): row("M0 | M0", sd="down", '
                    "dummies=1): wrong",
                    'quad_layout.py:21: group(name="core", ...): wrong',
                    'rows[1].rows[1]: group(name="quad", ...): wrong',
                    "rows[1].rows[2]: wrong",
                    "rows[1].rows[0].sd: wrong",
                    'channels[3] (below "M1 M2 | M1 M2", in quad): wrong',
                ]
            ),
        )

    def test_to_proto_refuses_what_a_stored_groups_rows_cant_be(self) -> None:
        """A crossing's place in a group, which completing takes out, and
        rows that aren't a tuple, which validation refuses too."""
        place = CrossingPlace("i1", rising=None, style=None, pins=None)
        quad = GROUPED.group("quad")
        held = dataclasses.replace(quad, rows=(quad.rows[0], place, quad.rows[1]))
        p = GROUPED.with_group("quad", extent="shared")
        p = dataclasses.replace(
            p,
            rows=(
                p.rows[0],
                dataclasses.replace(
                    GROUPED.group("core"), rows=(GROUPED.group("core").rows[0], held)
                ),
                *p.rows[2:],
            ),
        )
        with self.assertRaises(PlanError) as raised:
            to_proto(p)
        self.assertEqual(
            str(raised.exception).split(": ", 1)[1],
            'to_proto(plan): rows[1].rows[1].rows[1], crossing("i1"), is a '
            "crossing's place, which only a partial plan has, and the proto can't "
            "hold, as a stored plan is complete; complete the plan first, as "
            "layout.plan_rows does, which makes it a Crossing with its channel",
        )
        listed = dataclasses.replace(quad, rows=cast(Any, list(quad.rows)))
        p = dataclasses.replace(GROUPED, rows=(GROUPED.rows[0], listed))
        with self.assertRaises(PlanError) as raised:
            to_proto(p)
        self.assertEqual(
            str(raised.exception).split(": ", 1)[1],
            "to_proto(plan): rows[1].rows is a list; a group's rows are a tuple",
        )


if __name__ == "__main__":
    unittest.main()
