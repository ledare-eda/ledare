"""Plans of transistors in rows (plan.proto): every decision that the rows'
layout depends on beyond the rows library's rules, as data; and the rows'
errors.

A plan (`RowsPlan`) states relations, not positions: which way each row is
turned (`Transistors.sd`), how many dummy fingers stand at each of its
ends (`Transistors.dummies`), which nets without an image are twins
(`Twins`), in which channel each pair of nets that cross the axis crosses
and which pair crosses lower in a channel, which net of a pair rises and
which of their columns are pins (`Crossing`), how far each port's pins
reach (`Port`), the order in which the columns are placed (`columns`), and
each channel's tracks from the bottom up, in bands (`Channel`). The
library computes the rest from the schematic and the PDK's rules: the
fingers of each place, the flips, the columns' x, the tracks' indices and
every shape. Rows and channels are listed from the top down, as a block's
items list rows: channel k is above row k, and the last is below the
bottom row.

The statements are frozen dataclasses, and their choices `Literal`s. A
choice that a producer might make otherwise is a required keyword (`sd`,
`style`, `pins`, `reach`), so that a plan written in code states it, as a
stored plan does. A crossing's `channel` defaults to 0, above the top row,
which is where every crossing was before plans stated a channel, and a
row's `dummies` to 0, none, as no row had any before plans stated them;
the library's contract fixes both, so they can't change. `to_proto` and
`from_proto` convert a plan to the message and back without loss, but for
where its statements were written; and `from_proto` refuses a message that
states what this module doesn't know (an unknown enum value or field),
rather than drop it.

Where the schematic says that a parent joins a port (`Edge`) is intent,
not part of the plan: validation checks that a port's `reach` keeps it.

Each statement (a row, a pair of twins, a crossing, a port, a channel, and
the plan itself) has a `source`, which doesn't take part in equality and isn't
stored: where it was written, for messages. A statement made outside this
package gets the file and line of the call that made it
(`"ota_layout.py:31"`), from the stack: the first caller whose module isn't
in the package, so that a helper such as `tracks` names its own caller's
line. Code in the package states each statement's source: `rows_of` a
row string's line in the block's file (below), the tests' pictures their
lines ("line 4"), and the generator (`generating`) none for what it
decides; `from_proto` gives none. A segment (`Seg`) is a tuple and has
none, so messages name a column by its index. The rows' messages put a
statement's source before what they say of it (`located`).

The edits (`with_row`, `with_twins`, `crossing`, `crossings_from_bottom`,
`port`, `with_columns`, `with_tracks`) return a new plan, with the edit's
line on what they change and on the plan. An edit raises a `PlanError` at
once for what is wrong whatever the schematic, which the plan doesn't
hold: something the plan doesn't have (a row or channel past the last, a
tap row to turn or to put dummies beside, a net that crosses nothing, a
port that no `Port` names), a net in two crossings or a port in two
`Port`s, which names no one pair, a crossing named twice or left out of a
new order, or named in it before one of a lower channel, a segment listed
twice, dummies that aren't a whole number from 0, and a pair of twins
that isn't two names, pairs a net with itself or shares a name with
another pair. Whether the result is a valid plan, validation decides.
Wherever an edit or a helper takes several segments, a string is labels
separated by spaces (`segs("inn out(L)")`), and a channel's bands are
separated by "/" (`tracks("tail out x / vdd")`); a label that names no
segment is a `PlanError`, and so is an empty band in such a string.
`segs`, `tracks` and `Seg.parse` check nothing else, and the statements'
constructors nothing at all: a plan made directly, even with
`tracks("a a")` or `Seg("a b")` in it, is validation's, as a stored one
is.

`describe` lists a plan as code, a statement per line, each as its
`__repr__` prints it: rows as the items that make them (`tap("vdd")`,
`row("M3 | M4", sd="up")`, an open turning as `row("M3 | M4")`), or as
their constructors where an item can't make them. Evaluated with this
module's names in scope, the listing gives the plan back, partial and
invalid plans included.

A block writes its rows as items (`Item`), from the top down, which
`rows_of` reads into a partial plan's rows: a row string, "M5 M6 | M6 M5",
is a row of transistors (device names from left to right, and "|" the
axis) whose turning is open (`sd` None); `tap("vdd")` is a row of taps; and
`row("M5 M6 | M6 M5", sd="down")` a row of transistors with options, here
its turning stated, as `row("M4 M4 | M4 M4", dummies=1)` states a dummy
finger at each of its ends. `crossing("inp")`, among the rows, is no row but a
place (`CrossingPlace`): the pair of nets that `inp` is in crosses the
axis in the channel where the item stands. A partial plan's rows
(`PartialRow`) are rows and such places. The generator
(`generating.complete`) completes a partial plan: it keeps what the rows
state and decides the rest, the open turnings among it, and makes each
place the plan's `Crossing` in its channel. A plan with an open turning,
or with a place among its rows, is partial: validation refuses to draw it,
and `to_proto` to store it. A row string's source is
its line in the call that holds it (`rows_of`), found from the call's
position, which Python keeps for each instruction, and the syntax tree of
its file.

`RowsError` is the error of rows that can't be laid out, from every stage
of the package; `PlanError` that of a plan that can't be made, converted
or drawn. Validation (`validating.validate`) finds `Problem`s (a path into
the plan, what is wrong and what would be valid), plain data that
`PlanError.invalid` renders with the statements they name and where those
were written.
"""

from __future__ import annotations

import ast
import functools
import inspect
import itertools
import linecache
import os
import re
from collections.abc import Mapping, Sequence
from dataclasses import dataclass, field, replace
from types import FrameType
from typing import Literal, NamedTuple, TypeVar, cast, get_args

from google.protobuf.descriptor import Descriptor, EnumDescriptor
from google.protobuf.message import Message
from google.protobuf.unknown_fields import UnknownFieldSet

from ic.ledare.layout.rows import plan_pb2

__all__ = [
    "Channel",
    "Crossing",
    "CrossingPlace",
    "Edge",
    "Item",
    "Part",
    "PartialRow",
    "Pins",
    "PlanError",
    "Port",
    "Problem",
    "Reach",
    "Row",
    "RowsError",
    "RowsPlan",
    "Sd",
    "Seg",
    "Source",
    "Style",
    "Taps",
    "Transistors",
    "Twins",
    "crossing",
    "from_proto",
    "pins_from_proto",
    "reach_from_proto",
    "row",
    "rows_of",
    "segs",
    "style_from_proto",
    "tap",
    "to_proto",
    "tracks",
]


class RowsError(ValueError):
    """The rows can't be laid out as drawn or planned."""


@dataclass(frozen=True)
class Problem:
    """What is wrong with one statement of a plan: plain data, which
    `PlanError.invalid` renders."""

    # The statement: "rows[2]", "twins[0]", "crossings[1]", "ports[0]",
    # "columns[5]", "channels[3]"; "" for the plan as a whole. Any other
    # path, such as one past the last statement or one into a statement
    # ("rows[2].sd"), names no statement, and is printed as it is, without
    # a source; so a problem of part of a statement has the statement's
    # path, and says in `wrong` which part is wrong.
    path: str
    wrong: str  # what is wrong
    valid: str  # what would be valid; "" if there is nothing to add


class PlanError(RowsError):
    """A plan that can't be made, converted or drawn. From validation
    (`invalid`): each problem on a line, as "{source}: {statement}: {wrong};
    {valid}", without "{source}: " if the statement has none and without
    "; {valid}" if `valid` is ""; then an empty line, a line "Plan:", and
    the plan as `describe` lists it. From an edit, a helper or a
    conversion: the call's line, the call, what is wrong, and what the plan
    has or what would be valid."""

    def __init__(self, message: str, problems: Sequence[Problem] = ()) -> None:
        super().__init__(message)
        # Validation's; () for an edit's, a helper's or a conversion's.
        self.problems: tuple[Problem, ...] = tuple(problems)

    @classmethod
    def invalid(cls, plan: RowsPlan, problems: Sequence[Problem]) -> PlanError:
        """The error of `plan`, which has `problems`."""
        lines = [_rendered(plan, problem) for problem in problems]
        return cls("\n".join(lines) + "\n\nPlan:\n" + plan.describe(), problems)


Part = Literal["", "L", "R", "X"]  # whole, left, right, across
Sd = Literal["up", "down"]  # sources and drains up or down
Style = Literal["four_tracks"]
Pins = Literal["one", "both"]  # a crossing port's pins: one side's, or both
# How far a port's pins reach: over the cell's height, or from what the
# column joins to the top or the bottom edge.
Reach = Literal["full", "top", "bottom"]
# Where the schematic says that a parent joins a port, at the cell's top or
# bottom edge: intent, not the plan's, which a port's `reach` must keep.
Edge = Literal["top", "bottom"]

# Where a statement was written: "" until `__post_init__` sets it from the
# caller, None for nowhere that a message can name.
Source = str | None

# A segment's label: a net's name, and its part in parentheses unless it is
# the whole net. Net names have no spaces, parentheses or "/", which
# separate labels, parts and bands.
_LABEL = re.compile(r"([^\s()/]+)(?:\(([LRX])\))?")
_PART_OF: Mapping[str, Part] = {"": "", "L": "L", "R": "R", "X": "X"}


class Seg(NamedTuple):
    """A net, or the part of one that the library routes on its own: ""
    the whole net, "L" and "R" the sides of a net split at the axis, "X"
    the track that joins the sides of a split net whose image isn't.

    `str` gives its label, "outn(L)", which `parse` reads; `repr` the call
    that makes it, `Seg("outn", "L")`."""

    net: str
    part: Part = ""

    @staticmethod
    def parse(label: str) -> Seg:
        """The segment that `label` names: "outn(L)" is Seg("outn", "L"),
        and "outn" Seg("outn")."""
        try:
            return _parsed(label)
        except _Wrong as wrong:
            raise _failed(_caller(), _call("Seg.parse", label), wrong) from None

    def __str__(self) -> str:
        return f"{self.net}({self.part})" if self.part else self.net

    def __repr__(self) -> str:
        if self.part:
            return f"Seg({_quote(self.net)}, {_quote(self.part)})"
        return f"Seg({_quote(self.net)})"


@dataclass(frozen=True, repr=False)
class _Statement:
    """A statement of a plan, and where it was written (see the module's
    docstring)."""

    source: Source = field(default="", compare=False, kw_only=True)

    def __post_init__(self) -> None:
        if self.source == "":
            object.__setattr__(self, "source", _caller())


@dataclass(frozen=True, repr=False)
class Taps(_Statement):
    """A row of taps on `net`: substrate taps if it is the bulk of NMOS
    rows, well taps if it is the bulk of PMOS rows."""

    net: str

    def __repr__(self) -> str:
        return tap_item(self.net)


@dataclass(frozen=True, repr=False)
class Transistors(_Statement):
    """A row of the schematic's MOSFETs, from left to right: `left`, the
    whole row or the left half of a mirrored one, and `right`, a mirrored
    row's right half, as many as `left` (None if the row isn't mirrored).
    Devices at mirrored places are mirror images, of one size, or one device
    on the axis. A device's fingers (fingers x multiplier) are split evenly
    between all its places in the plan. `sd` is which way the row is
    turned: its sources and drains up and its gates down, or the other
    way; or None, open, in a partial plan, which the generator completes
    (see the module's docstring). `dummies` is how many dummy fingers the
    library draws at each outer end of the row's diffusion (each half's, if
    it is mirrored), sharing the end finger's outer region: their sources
    and drains on that region's net and their gates on the row's bulk.
    It defaults to 0, none, as every row was before plans stated dummies,
    which the library's contract fixes; `repr` gives it only where it
    isn't 0."""

    left: tuple[str, ...]
    right: tuple[str, ...] | None = None
    sd: Sd | None = field(kw_only=True)
    dummies: int = field(default=0, kw_only=True)

    def __repr__(self) -> str:
        try:
            text = _row_text(self)
            sides = _row(text)
        except (_Wrong, TypeError):
            pass
        else:
            if sides == (self.left, self.right) and (
                self.sd is None or self.sd in get_args(Sd)
            ):
                return _call("row", text, sd=self.sd)
        right = "" if self.right is None else f", {_code(self.right)}"
        sd = "None" if self.sd is None else _quote(self.sd)
        dummies = f", dummies={self.dummies!r}" if self.dummies != 0 else ""
        return f"Transistors({_code(self.left)}{right}, sd={sd}{dummies})"


Row = Taps | Transistors


@dataclass(frozen=True, repr=False)
class Twins(_Statement):
    """Two nets without an image whose columns and tracks the library
    places as each other's mirror images."""

    first: str
    second: str

    def __repr__(self) -> str:
        return f"Twins({_quote(self.first)}, {_quote(self.second)})"


@dataclass(frozen=True, repr=False)
class Crossing(_Statement):
    """Two split nets that are each other's image, crossing the axis in
    channel `channel` (from the top: 0 above the top row), above its other
    tracks: `rising` crosses lower (on four tracks, it steps up from the
    lowest track just left of the axis), and `falling` is its image.
    `style` is how they cross, "four_tracks" on four tracks of their own;
    `pins`, if they are ports, which of their columns are pins: "one", the
    rising net's left column and the falling net's right one, so that the
    pins follow `rising`; or "both", both columns of each net, so that a
    parent can join either side without passing through the crossing. How
    far the pins reach is each port's `Port`. `channel` defaults to 0,
    where every crossing was before plans stated a channel, which the
    library's contract fixes; `repr` gives it only where it isn't 0."""

    rising: str
    falling: str
    style: Style = field(kw_only=True)
    pins: Pins = field(kw_only=True)
    channel: int = field(default=0, kw_only=True)

    def __repr__(self) -> str:
        channel = f", channel={self.channel!r}" if self.channel != 0 else ""
        return (
            f"Crossing({_quote(self.rising)}, {_quote(self.falling)}, "
            f"style={_quote(self.style)}, pins={_quote(self.pins)}{channel})"
        )


@dataclass(frozen=True, repr=False)
class CrossingPlace(_Statement):
    """Where the pair of nets that `net` is in crosses the axis: in the
    channel where it stands among a partial plan's rows, which only a
    partial plan has (`crossing` makes one). The generator makes it the
    plan's `Crossing` in that channel (`generating.complete`), with
    `rising`, `style` and `pins` as given, and as it decides them where
    they are None. `repr` gives the item that makes it, or its constructor
    for choices that the item refuses."""

    net: str
    rising: str | None = field(kw_only=True)
    style: Style | None = field(kw_only=True)
    pins: Pins | None = field(kw_only=True)

    def __repr__(self) -> str:
        if (self.style is not None and self.style not in get_args(Style)) or (
            self.pins is not None and self.pins not in get_args(Pins)
        ):
            return (
                f"CrossingPlace({_quote(self.net)}, rising={_code(self.rising)}, "
                f"style={_code(self.style)}, pins={_code(self.pins)})"
            )
        return _call(
            "crossing", self.net, rising=self.rising, style=self.style, pins=self.pins
        )


# A partial plan's rows, from the top down: rows, each turning open or
# stated, and the places where pairs of nets cross the axis.
PartialRow = Row | CrossingPlace

# What a block writes its rows as, from the top down (see the module's
# docstring and `rows_of`): a row string, a row that `tap` or `row` made,
# or a place that `crossing` made.
Item = str | Taps | Transistors | CrossingPlace


@dataclass(frozen=True, repr=False)
class Port(_Statement):
    """A port of the rows, `net`, and how far its pins reach: "full", over
    the cell's height, so that a parent may join it anywhere; "top", from
    the lowest place that its column joins up to the cell's top edge; or
    "bottom", from the highest place down to the bottom edge. The pins are
    its columns that are pins (of a net that crosses the axis, those that
    its `Crossing` chooses), and the column of its twin, if it has one,
    reaches as they do. The schematic says where a parent joins the port
    (`Edge`): "top" and "bottom" each keep only their own edge, and "full"
    keeps any."""

    net: str
    reach: Reach = field(kw_only=True)

    def __repr__(self) -> str:
        return f"Port({_quote(self.net)}, reach={_quote(self.reach)})"


@dataclass(frozen=True, repr=False)
class Channel(_Statement):
    """A channel's tracks, in bands from the bottom up (see plan.proto for
    how the library packs them). `tracks` makes one from a string."""

    bands: tuple[tuple[Seg, ...], ...] = ()

    def __repr__(self) -> str:
        if all(self.bands) and all(_writable(s) for b in self.bands for s in b):
            text = " / ".join(" ".join(map(str, band)) for band in self.bands)
            return f"tracks({_quote(text)})" if text else "tracks()"
        return f"Channel({_tuple([_segs_code(band) for band in self.bands])})"


@dataclass(frozen=True, kw_only=True, repr=False)
class RowsPlan(_Statement):
    """A plan of transistors in rows (see the module's docstring and
    plan.proto)."""

    rows: tuple[Row, ...]  # from the top down
    twins: tuple[Twins, ...]
    # From the lowest up: in a channel by their order there, and a crossing
    # in a lower channel (a higher number) before any in a higher one.
    crossings: tuple[Crossing, ...]
    ports: tuple[Port, ...]  # each port of the rows once
    columns: tuple[Seg, ...]  # in placing order
    channels: tuple[Channel, ...]  # from the top down, len(rows) + 1

    def with_row(
        self, row: int, *, sd: Sd | None = None, dummies: int | None = None
    ) -> RowsPlan:
        """Row `row` (from the top, from 0) turned as `sd` says, with
        `dummies` dummy fingers at each outer end, as far as they are
        given; at least one of them is. Whether the dummies are a number
        that the library draws, validation decides."""
        source = _caller()
        call = _call("with_row", row, sd=sd, dummies=dummies)
        if sd is None and dummies is None:
            raise _failed(
                source,
                call,
                'give sd, the row\'s turning ("up" or "down"), dummies, the dummy '
                "fingers at each of its ends, or both",
            )
        if dummies is not None and not _whole(dummies):
            raise _failed(source, call, _DUMMIES_WRONG.format(_code(dummies)))
        turnable = [
            f"rows[{k}]" for k, r in enumerate(self.rows) if isinstance(r, Transistors)
        ]
        has = (
            f"the plan's rows of transistors are {_and(turnable)}"
            if turnable
            else "the plan has no rows of transistors"
        )
        if not 0 <= row < len(self.rows):
            raise _failed(source, call, f"the plan has no rows[{row}]; {has}")
        old = self.rows[row]
        if not isinstance(old, Transistors):
            what = (
                "sources and drains to turn"
                if dummies is None
                else "transistors to put dummies beside"
                if sd is None
                else "sources and drains to turn or transistors to put dummies beside"
            )
            raise _failed(
                source, call, f"rows[{row}] is {old!r}, which has no {what}; {has}"
            )
        new = replace(
            old,
            sd=old.sd if sd is None else sd,
            dummies=old.dummies if dummies is None else dummies,
            source=source,
        )
        rows = self.rows[:row] + (new,) + self.rows[row + 1 :]
        return replace(self, rows=rows, source=source)

    def with_twins(self, *pairs: str) -> RowsPlan:
        """Every pair of twins, each as two names: with_twins("out x"). The
        plan doesn't hold the schematic's nets, so this checks only that
        each pair is two names, that it doesn't pair a net with itself, and
        that no name is in two pairs."""
        source = _caller()
        call = _call("with_twins", *pairs)
        twins: list[Twins] = []
        paired: dict[str, str] = {}
        for pair in pairs:
            names = pair.split()
            if len(names) != 2:
                count = {0: "no net", 1: "one net"}.get(
                    len(names), f"{len(names)} nets"
                )
                raise _failed(
                    source,
                    call,
                    f"{_quote(pair)} names {count}; a pair of twins is two names, "
                    'as "out x"',
                )
            first, second = names
            if first == second:
                raise _failed(
                    source,
                    call,
                    f"{_quote(pair)} pairs {first} with itself; a net's twin is "
                    "another net",
                )
            for name in names:
                if name in paired:
                    raise _failed(
                        source,
                        call,
                        f"{name} is in {_quote(paired[name])} and {_quote(pair)}; "
                        "a net is in one pair of twins at most",
                    )
                paired[name] = pair
            twins.append(Twins(first, second, source=source))
        return replace(self, twins=tuple(twins), source=source)

    def crossing(
        self,
        net: str,
        *,
        rising: str | None = None,
        style: Style | None = None,
        pins: Pins | None = None,
        channel: int | None = None,
    ) -> RowsPlan:
        """The crossing that `net` is in, with `rising` the net that crosses
        lower, and `style`, `pins` and `channel` (from the top, from 0), as
        far as they are given. Under pins="one" the pins follow `rising`, so
        another rising net moves them to the other columns. A crossing moved
        to another channel keeps its place in the order among the crossings
        of that channel, which stay from the lowest up: the crossings are
        sorted by channel, from the bottom up, and otherwise keep their
        order."""
        source = _caller()
        call = _call(
            "crossing", net, rising=rising, style=style, pins=pins, channel=channel
        )
        k = self._crossing_of(net, source, call)
        if channel is not None and not 0 <= channel < len(self.channels):
            has = (
                f"its channels are channels[0] to channels[{len(self.channels) - 1}]"
                if self.channels
                else "it has none"
            )
            raise _failed(source, call, f"the plan has no channels[{channel}]; {has}")
        new = self.crossings[k]
        if rising is not None:
            pair = (new.rising, new.falling)
            if rising not in pair:
                raise _failed(
                    source,
                    call,
                    f"{rising} isn't in {net}'s crossing, {_pair(new)}; the net "
                    f"that rises is {pair[0]} or {pair[1]}",
                )
            if rising != new.rising:
                new = replace(new, rising=new.falling, falling=new.rising)
        if style is not None:
            new = replace(new, style=style)
        if pins is not None:
            new = replace(new, pins=pins)
        crossings = self.crossings
        if channel is not None and channel != new.channel:
            new = replace(new, channel=channel)
            # From the lowest up: lower channels, of higher numbers, first.
            changed = crossings[:k] + (new,) + crossings[k + 1 :]
            crossings = tuple(sorted(changed, key=lambda c: -c.channel))
        new = replace(new, source=source)
        k = next(
            j for j, c in enumerate(crossings) if new.rising in (c.rising, c.falling)
        )
        crossings = crossings[:k] + (new,) + crossings[k + 1 :]
        return replace(self, crossings=crossings, source=source)

    def crossings_from_bottom(self, *nets: str) -> RowsPlan:
        """The crossings in a new order, from the lowest up, each named by
        one of its nets: every crossing once, as an order of some would
        leave the others' places undefined, and those of lower channels
        (higher numbers) first, as a channel's crossings stand above those
        of the channels below it. So the order that the edit chooses is
        that of the crossings in each channel; `crossing(net, channel=)`
        moves one to another channel."""
        source = _caller()
        call = _call("crossings_from_bottom", *nets)
        order: list[int] = []
        for net in nets:
            k = self._crossing_of(net, source, call)
            if k in order:
                other = nets[order.index(k)]
                raise _failed(
                    source,
                    call,
                    f"{other} and {net} both name {_pair(self.crossings[k])}; name "
                    "every crossing once, by one of its nets",
                )
            order.append(k)
        left_out = [c for k, c in enumerate(self.crossings) if k not in order]
        if left_out:
            raise _failed(
                source,
                call,
                f"{_and([_pair(c) for c in left_out])} "
                f"{'is' if len(left_out) == 1 else 'are'} left out; name every "
                "crossing once, by one of its nets",
            )
        crossings = tuple(self.crossings[k] for k in order)
        for j in range(1, len(crossings)):
            before, after = crossings[j - 1], crossings[j]
            if after.channel > before.channel:
                raise _failed(
                    source,
                    call,
                    f"{_pair(after)} crosses in channels[{after.channel}], lower "
                    f"than {_pair(before)}, in channels[{before.channel}], which "
                    "is named before it; name the crossings from the lowest up: "
                    "those of lower channels, which have higher numbers, first",
                )
        return replace(self, crossings=crossings, source=source)

    def port(self, net: str, *, reach: Reach) -> RowsPlan:
        """Port `net`'s pins reaching as `reach` says. Whether the schematic
        lets them (see `Port`), validation decides."""
        source = _caller()
        call = _call("port", net, reach=reach)
        found = [k for k, p in enumerate(self.ports) if p.net == net]
        if not found:
            has = (
                f"the plan's ports are {_and([p.net for p in self.ports])}"
                if self.ports
                else "the plan has no ports"
            )
            raise _failed(source, call, f"no Port names {net}; {has}")
        if len(found) > 1:
            named = _and([f"ports[{k}]" for k in found])
            raise _failed(
                source, call, f"{net} is in {named}; a port is in one Port at most"
            )
        k = found[0]
        new = replace(self.ports[k], reach=reach, source=source)
        ports = self.ports[:k] + (new,) + self.ports[k + 1 :]
        return replace(self, ports=ports, source=source)

    def with_columns(self, columns: str | Sequence[Seg]) -> RowsPlan:
        """A new placing order for the columns: labels separated by spaces,
        as `segs` reads them, or segments. Which segment of a pair is listed
        is part of the plan (see plan.proto), so the new order may list
        segments that the old one didn't. A segment listed twice is refused;
        whether the segments are the rows', validation decides."""
        source = _caller()
        call = _call("with_columns", columns)
        try:
            order = _segs(columns) if isinstance(columns, str) else tuple(columns)
            _once(order, "column")
        except _Wrong as wrong:
            raise _failed(source, call, wrong) from None
        return replace(self, columns=order, source=source)

    def with_tracks(self, channel: int, tracks: str | Channel) -> RowsPlan:
        """A new order for channel `channel` (from the top, from 0): bands
        separated by "/", as `tracks` reads them, or a Channel. A segment
        listed twice is refused, and so, in a string, is an empty band;
        whether the segments are the channel's, validation decides."""
        source = _caller()
        call = _call("with_tracks", channel, tracks)
        if not 0 <= channel < len(self.channels):
            has = (
                f"its channels are channels[0] to channels[{len(self.channels) - 1}]"
                if self.channels
                else "it has none"
            )
            raise _failed(source, call, f"the plan has no channels[{channel}]; {has}")
        try:
            bands = _bands(tracks) if isinstance(tracks, str) else tracks.bands
            _once([s for band in bands for s in band], "track")
        except _Wrong as wrong:
            raise _failed(source, call, wrong) from None
        new = Channel(bands, source=source)
        channels = self.channels[:channel] + (new,) + self.channels[channel + 1 :]
        return replace(self, channels=channels, source=source)

    def describe(self) -> str:
        """The plan as code, a statement per line, each as its `__repr__`
        prints it. The columns are `segs(...)` and each channel
        `tracks(...)` where every label reads back and no band is empty;
        otherwise the columns are a tuple of `Seg(...)` (`()` if there are
        none), and the channel is `Channel(...)`. Each row has a comment
        `# rows[k]`, and each channel one with its index and the rows it is
        above, between or below ("beyond the rows" past the last), whose
        names are quoted as string literals. Rows print as `tap(...)` and
        `row(...)`, or their constructors where an item can't make them.
        Evaluated with this module's names in scope, the listing gives the
        plan back, partial and invalid plans included, whatever names it
        holds."""
        rows = [f"{row!r},  # rows[{k}]" for k, row in enumerate(self.rows)]
        channels = [
            f"{channel!r},  # channels[{k}], {_between(self.rows, k)}"
            for k, channel in enumerate(self.channels)
        ]
        lines = ["RowsPlan("]
        lines += _listed("rows", rows)
        lines += _listed("twins", [f"{twins!r}," for twins in self.twins])
        lines += _listed("crossings", [f"{c!r}," for c in self.crossings])
        lines += _listed("ports", [f"{p!r}," for p in self.ports])
        lines.append(f"    columns={_segs_code(self.columns)},")
        lines += _listed("channels", channels)
        lines.append(")")
        return "\n".join(lines)

    def __repr__(self) -> str:
        return self.describe()

    def _crossing_of(self, net: str, source: Source, call: str) -> int:
        """The index of the crossing that `net` is in."""
        found = [
            k for k, c in enumerate(self.crossings) if net in (c.rising, c.falling)
        ]
        if not found:
            has = (
                f"the plan's crossings are {_and([_pair(c) for c in self.crossings])}"
                if self.crossings
                else "the plan has no crossings"
            )
            raise _failed(source, call, f"{net} crosses nothing; {has}")
        if len(found) > 1:
            named = _and([f"crossings[{k}], {_pair(self.crossings[k])}" for k in found])
            raise _failed(
                source, call, f"{net} is in {named}; a net is in one crossing at most"
            )
        return found[0]


def segs(labels: str) -> tuple[Seg, ...]:
    """The segments that `labels`, separated by spaces, name:
    segs("inn out(L)")."""
    try:
        return _segs(labels)
    except _Wrong as wrong:
        raise _failed(_caller(), _call("segs", labels), wrong) from None


def tracks(bands: str = "") -> Channel:
    """A channel's bands from the bottom up, separated by "/", each of
    labels separated by spaces: tracks("tail out x / vdd") is two bands, and
    tracks() a channel without tracks."""
    try:
        parsed = _bands(bands)
    except _Wrong as wrong:
        raise _failed(_caller(), _call("tracks", bands), wrong) from None
    return Channel(parsed)


# --- Items ----------------------------------------------------------------


def tap(net: str) -> Taps:
    """A row of taps on `net`, as an item: tap("vdd")."""
    return Taps(net)


def row(names: str, *, sd: Sd | None = None, dummies: int = 0) -> Transistors:
    """A row of transistors as an item with options: `names` a row string
    (see `rows_of`); `sd` its turning, or None to leave it open for the
    generator, as a row string alone does; and `dummies`, the dummy fingers
    at each outer end of its diffusion (each half's, if it is mirrored),
    none by default: row("M5 M6 | M6 M5", sd="down"), row("M4 M4 | M4 M4",
    dummies=1). A string that isn't a row, an `sd` that is none of these,
    and `dummies` that aren't a whole number from 0, are a PlanError, after
    this call's line."""
    source = _caller()
    call = _call("row", names, sd=sd, dummies=dummies or None)
    try:
        left, right = _row(names)
    except _Wrong as wrong:
        raise _failed(source, call, wrong) from None
    if sd is not None and sd not in get_args(Sd):
        raise _failed(
            source,
            call,
            f'sd is {_code(sd)}; a row\'s sources and drains are "up" or "down", '
            "or None leaves its turning open",
        )
    if not _whole(dummies):
        raise _failed(source, call, _DUMMIES_WRONG.format(_code(dummies)))
    return Transistors(left, right, sd=sd, dummies=dummies, source=source)


# What is wrong with a row's dummies that aren't a whole number from 0.
_DUMMIES_WRONG = (
    "dummies is {}; a row's dummies are a whole number from 0, the dummy fingers "
    "at each of its ends"
)


def _whole(value: object) -> bool:
    """Whether `value` is a whole number from 0, as a row's dummies are: an
    int, not a bool."""
    return isinstance(value, int) and not isinstance(value, bool) and value >= 0


def crossing(
    net: str,
    *,
    rising: str | None = None,
    style: Style | None = None,
    pins: Pins | None = None,
) -> CrossingPlace:
    """Where the pair of nets that `net` is in crosses the axis, as an item
    among the rows: in the channel where the item stands, between the rows
    above and below it, above the channel's other tracks; with `rising`,
    the net of the pair that crosses lower, `style` and `pins` as given, or
    as the generator decides them where they are None:
    crossing("inp"). A `style` or `pins` that is none of the plan's choices
    is a PlanError, after this call's line."""
    source = _caller()
    call = _call("crossing", net, rising=rising, style=style, pins=pins)
    for name, value, choices in (
        ("style", style, get_args(Style)),
        ("pins", pins, get_args(Pins)),
    ):
        if value is not None and value not in choices:
            raise _failed(
                source,
                call,
                f"{name} is {_code(value)}; {_choices([_quote(c) for c in choices])}, "
                "or None leaves it to the generator",
            )
    return CrossingPlace(net, rising=rising, style=style, pins=pins, source=source)


def rows_of(
    items: Sequence[Item], call: FrameType | None = None
) -> tuple[PartialRow, ...]:
    """The rows that `items` state, from the top down, as a partial plan's:
    each row string a row of transistors whose turning is open, each row
    that `tap` or `row` made as it was made, and each place where a pair
    crosses that `crossing` made among them.

    A row string names devices, separated by spaces, from left to right,
    with at most one "|", the axis, between as many names on each side; and
    nothing else: a tap row is tap("vdd"), a comment Python's, and each row
    an item of its own.

    `call` is the frame of the code that holds the items in a call, such as
    `layout.rows(...)`, as it makes that call. A row string's source is its
    line in that call, which the call's position (Python keeps one for each
    instruction) and its file's syntax tree give; where they don't (a string
    from a helper, or from a `*` of anything but a tuple or a list written
    out, or in code without a file), its source is the call's line and the
    item's index from 0, "ota_layout.py:24, item 3". Without `call`, a row
    string has none. A string that isn't a row, an item that is neither a
    string nor a row, and no items at all, are a PlanError, after the
    string's source or the call's line."""
    where: Source = None
    lines: dict[int, int] = {}
    file = ""
    if call is not None:
        where, lines = _call_line(call), _lines(call, items)
        file = os.path.basename(call.f_code.co_filename)
    if not items:
        raise PlanError(
            located(where, "there are no rows; give them from the top down")
        )
    rows: list[PartialRow] = []
    for k, item in enumerate(items):
        if isinstance(item, (Taps, Transistors, CrossingPlace)):
            rows.append(item)
            continue
        if not isinstance(item, str):
            if isinstance(item, RowsPlan):
                hint = "; a plan is complete, so draw it alone, as layout.rows(plan)"
            elif isinstance(item, (tuple, list)):
                hint = "; write * before it to put its rows among the items"
            else:
                hint = ""
            raise PlanError(
                located(
                    where,
                    f"item {k} is {_a(type(item).__name__)}{hint}; an item is a row "
                    'string, such as "M1 | M2", a row that tap(...) or row(...) '
                    "makes, or a crossing(...)",
                )
            )
        if k in lines:
            source: Source = f"{file}:{lines[k]}"
        else:
            source = None if where is None else f"{where}, item {k}"
        try:
            left, right = _row(item)
        except _Wrong as wrong:
            raise PlanError(located(source, f"{_quote(item)}: {wrong}")) from None
        rows.append(Transistors(left, right, sd=None, source=source))
    return tuple(rows)


def _row(text: str) -> tuple[tuple[str, ...], tuple[str, ...] | None]:
    """The left and the right side of row string `text` (see `rows_of`),
    the right None for a row without an axis."""
    if "\n" in text or "\r" in text:
        raise _Wrong(
            "a row string is one row; give each row as an item of its own, from "
            'the top down, as tap("vdd"), "M3 | M4", "M1 | M2", tap("vss")'
        )
    if "#" in text:
        raise _Wrong(
            "a row string names devices; write a comment after it, as Python's"
        )
    words = text.split()
    if words and words[0] == "tap":
        taps = f"tap({_quote(words[1])})" if len(words) == 2 else "tap(net)"
        raise _Wrong(f"a row string names devices; write a tap row as {taps}")
    joined = [word for word in words if "|" in word and word != "|"]
    if joined:
        raise _Wrong(
            f"{_quote(joined[0])} isn't a device's name; \"|\", the axis, stands "
            'apart from the names, as in "M1 | M2"'
        )
    axes = words.count("|")
    if axes > 1:
        raise _Wrong(f'it has {axes} axes; a row has at most one "|"')
    if not axes:
        if not words:
            raise _Wrong("it names no devices; a row names one or more")
        return tuple(words), None
    k = words.index("|")
    left, right = tuple(words[:k]), tuple(words[k + 1 :])
    if not left and not right:
        raise _Wrong("it names no devices; a row names one or more")
    if len(left) != len(right):
        raise _Wrong(
            f"it names {len(left)} {'device' if len(left) == 1 else 'devices'} "
            f"left of the axis and {len(right)} right of it; a mirrored row names "
            "as many on each side, each the mirror image of the one at the "
            "mirrored place"
        )
    return left, right


def _position(call: FrameType) -> tuple[int, int, int] | None:
    """The first line of the call that `call` is making, and the line and
    column (in UTF-8 bytes) where it ends, as Python keeps them for its
    instruction (PEP 657); None where it keeps none."""
    positions = call.f_code.co_positions()
    found = next(itertools.islice(positions, call.f_lasti // 2, None), None)
    if found is None:
        return None
    line, end, _, end_column = found
    if line is None or end is None or end_column is None:
        return None
    return line, end, end_column


def _call_line(call: FrameType) -> str:
    """The file and first line of the call that `call` is making:
    "ota_layout.py:24"."""
    position = _position(call)
    line = call.f_lineno if position is None else position[0]
    return f"{os.path.basename(call.f_code.co_filename)}:{line}"


def _lines(call: FrameType, items: Sequence[Item]) -> dict[int, int]:
    """The line of each of `items` that is a string written as an argument
    of the call that `call` is making, by index: directly, or in a tuple or
    a list written out after `*`. Of the items after a `*` of anything
    else, only those after the last such are counted, from the end; and
    none if the call's file can't be read, or doesn't hold the call as it
    ran."""
    position = _position(call)
    if position is None:
        return {}
    code = call.f_code
    text = "".join(linecache.getlines(code.co_filename, call.f_globals))
    arguments = _calls(text).get(position[1:])
    if arguments is None:
        return {}
    parts = [_written(argument) for argument in arguments]
    front: list[ast.expr] = []
    for part in parts:
        if part is None:
            break
        front += part
    back: list[ast.expr] = []
    if None in parts:
        for part in reversed(parts):
            if part is None:
                break
            back = part + back
        if len(front) + len(back) > len(items):
            return {}
    elif len(front) != len(items):
        return {}
    placed = [
        *enumerate(front),
        *((len(items) - len(back) + m, node) for m, node in enumerate(back)),
    ]
    lines: dict[int, int] = {}
    for k, node in placed:
        item = items[k]
        if isinstance(node, ast.Constant) and node.value != item:
            return {}
        if isinstance(item, str):
            lines[k] = node.lineno
    return lines


def _written(argument: ast.expr) -> list[ast.expr] | None:
    """The expressions that `argument` of a call gives it as arguments:
    itself, or those of a tuple or a list written out after `*`; None for
    a `*` of anything else, whose arguments the syntax doesn't show."""
    if not isinstance(argument, ast.Starred):
        return [argument]
    value = argument.value
    if not isinstance(value, (ast.Tuple, ast.List)):
        return None
    found: list[ast.expr] = []
    for element in value.elts:
        written = _written(element)
        if written is None:
            return None
        found += written
    return found


@functools.lru_cache(maxsize=16)
def _calls(text: str) -> Mapping[tuple[int, int], tuple[ast.expr, ...]]:
    """The arguments of each call in module `text`, by the line and column
    where the call ends, which no two calls share; none if `text` isn't
    Python. (Python moves the start of a method call's instruction to the
    method's name where that is on a later line than the call's start, so
    the end is what finds it.)"""
    try:
        tree = ast.parse(text)
    except (SyntaxError, ValueError):
        return {}
    calls: dict[tuple[int, int], tuple[ast.expr, ...]] = {}
    for node in ast.walk(tree):
        if (
            isinstance(node, ast.Call)
            and node.end_lineno is not None
            and node.end_col_offset is not None
        ):
            calls[(node.end_lineno, node.end_col_offset)] = tuple(node.args)
    return calls


# --- The proto ------------------------------------------------------------

_P = plan_pb2.RowsPlan
_SDS: Mapping[Sd, plan_pb2.RowsPlan.Sd] = {"up": _P.SD_UP, "down": _P.SD_DOWN}
_PARTS: Mapping[Part, plan_pb2.RowsPlan.Part] = {
    "": _P.WHOLE,
    "L": _P.LEFT,
    "R": _P.RIGHT,
    "X": _P.ACROSS,
}
_STYLES: Mapping[Style, plan_pb2.RowsPlan.Crossing.Style] = {
    "four_tracks": _P.Crossing.FOUR_TRACKS
}
_PINS: Mapping[Pins, plan_pb2.RowsPlan.Crossing.Pins] = {
    "one": _P.Crossing.ONE,
    "both": _P.Crossing.BOTH,
}
_REACHES: Mapping[Reach, plan_pb2.RowsPlan.Port.Reach] = {
    "full": _P.Port.FULL,
    "top": _P.Port.TOP,
    "bottom": _P.Port.BOTTOM,
}

# A choice of the plan's, and the enum value that stores it.
_Choice = TypeVar("_Choice", bound=str)
_Value = TypeVar("_Value", bound=int)


def to_proto(plan: RowsPlan) -> plan_pb2.RowsPlan:
    """`plan` as a message, without its statements' sources. A PlanError
    for a mirrored row with an empty right side, which the message can't
    hold, as an empty `right` reads as a row that isn't mirrored, for an
    open turning, as a stored plan is complete, for a choice that isn't
    its type's, and for dummies that aren't a whole number from 0 that the
    message can hold."""
    try:
        return _message(plan)
    except _Wrong as wrong:
        raise _failed(_caller(), "to_proto(plan)", wrong) from None


def from_proto(message: plan_pb2.RowsPlan) -> RowsPlan:
    """The plan that `message` holds, with no sources. A PlanError for an
    unspecified or unknown choice and for a row without a kind, which have
    no Python form, and for a field that plan.proto doesn't have, such as
    one of a later plan.proto's in a binary message, which the plan would
    lose."""
    try:
        return _plan(message)
    except _Wrong as wrong:
        raise _failed(_caller(), "from_proto(message)", wrong) from None


def style_from_proto(value: int) -> Style:
    """A block parameter's `RowsPlan.Crossing.Style` (an int at run time) as
    the plan's choice."""
    try:
        return _from_enum(_P.Crossing.Style.DESCRIPTOR, _STYLES, value, "style")
    except _Wrong as wrong:
        raise _failed(_caller(), _call("style_from_proto", value), wrong) from None


def pins_from_proto(value: int) -> Pins:
    """A block parameter's `RowsPlan.Crossing.Pins` (an int at run time) as
    the plan's choice."""
    try:
        return _from_enum(_P.Crossing.Pins.DESCRIPTOR, _PINS, value, "choice of pins")
    except _Wrong as wrong:
        raise _failed(_caller(), _call("pins_from_proto", value), wrong) from None


def reach_from_proto(value: int) -> Reach:
    """A block parameter's `RowsPlan.Port.Reach` (an int at run time) as the
    plan's choice."""
    try:
        return _from_enum(_P.Port.Reach.DESCRIPTOR, _REACHES, value, "reach")
    except _Wrong as wrong:
        raise _failed(_caller(), _call("reach_from_proto", value), wrong) from None


def _message(plan: RowsPlan) -> plan_pb2.RowsPlan:
    message = _P()
    for k, row in enumerate(plan.rows):
        if isinstance(row, Taps):
            message.rows.add(tap=row.net)
            continue
        if isinstance(row, CrossingPlace):
            raise _Wrong(
                f"rows[{k}], {row!r}, is a crossing's place, which only a partial "
                "plan has, and the proto can't hold, as a stored plan is complete; "
                "complete the plan first, as layout.plan_rows does, which makes it "
                "a Crossing with its channel"
            )
        if row.right == ():
            raise _Wrong(
                f"rows[{k}], {row!r}, is mirrored with an empty right side, which "
                "the proto can't hold, as an empty right side reads as a row that "
                "isn't mirrored; give the row right=None, or as many devices on "
                "the right as on the left"
            )
        if row.sd is None:
            raise _Wrong(
                f"rows[{k}], {row!r}, has its turning open, which the proto can't "
                "hold, as a stored plan is complete; complete the plan first, as "
                "layout.plan_rows does"
            )
        if not _whole(row.dummies) or row.dummies >= 2**32:
            raise _Wrong(
                f"rows[{k}].dummies is {_code(row.dummies)}; a row's dummies are a "
                "whole number from 0, the dummy fingers at each of its ends"
            )
        transistors = _P.Transistors(
            left=row.left,
            right=row.right or (),
            sd=_to_enum(_SDS, row.sd, f"rows[{k}].sd"),
            dummies=row.dummies,
        )
        message.rows.add(transistors=transistors)
    for twins in plan.twins:
        message.twins.add(first=twins.first, second=twins.second)
    for k, c in enumerate(plan.crossings):
        if not isinstance(c.channel, int) or c.channel < 0:
            raise _Wrong(
                f"crossings[{k}].channel is {_code(c.channel)}; a channel is a "
                "number from 0, the channel above the top row"
            )
        message.crossings.add(
            rising=c.rising,
            falling=c.falling,
            style=_to_enum(_STYLES, c.style, f"crossings[{k}].style"),
            pins=_to_enum(_PINS, c.pins, f"crossings[{k}].pins"),
            channel=c.channel,
        )
    for k, p in enumerate(plan.ports):
        message.ports.add(
            net=p.net, reach=_to_enum(_REACHES, p.reach, f"ports[{k}].reach")
        )
    for k, s in enumerate(plan.columns):
        message.columns.append(_segment(s, f"columns[{k}]"))
    for c, channel in enumerate(plan.channels):
        bands = message.channels.add().bands
        for b, band in enumerate(channel.bands):
            tracks = bands.add().tracks
            for t, s in enumerate(band):
                tracks.append(_segment(s, f"channels[{c}].bands[{b}][{t}]"))
    return message


def _segment(s: Seg, where: str) -> plan_pb2.RowsPlan.Segment:
    return _P.Segment(net=s.net, part=_to_enum(_PARTS, s.part, f"{where}.part"))


def _to_enum(values: Mapping[_Choice, _Value], choice: _Choice, where: str) -> _Value:
    if choice not in values:
        raise _Wrong(
            f"{where} is {_quote(choice)}; {_choices([_quote(v) for v in values])}"
        )
    return values[choice]


def _plan(message: plan_pb2.RowsPlan) -> RowsPlan:
    _known(message, "the plan")
    rows: list[Row] = []
    for k, row in enumerate(message.rows):
        _known(row, f"rows[{k}]")
        kind = row.WhichOneof("kind")
        if kind == "tap":
            rows.append(Taps(row.tap, source=None))
        elif kind == "transistors":
            t = row.transistors
            _known(t, f"rows[{k}].transistors")
            sd = _choice(_P.Sd.DESCRIPTOR, _SDS, t.sd, f"rows[{k}].transistors.sd")
            right = tuple(t.right) if t.right else None
            rows.append(
                Transistors(tuple(t.left), right, sd=sd, dummies=t.dummies, source=None)
            )
        else:
            raise _Wrong(f"rows[{k}] has no kind; a row is a tap or transistors")
    twins: list[Twins] = []
    for k, t in enumerate(message.twins):
        _known(t, f"twins[{k}]")
        twins.append(Twins(t.first, t.second, source=None))
    crossings: list[Crossing] = []
    for k, c in enumerate(message.crossings):
        _known(c, f"crossings[{k}]")
        style = _choice(
            _P.Crossing.Style.DESCRIPTOR, _STYLES, c.style, f"crossings[{k}].style"
        )
        pins = _choice(
            _P.Crossing.Pins.DESCRIPTOR, _PINS, c.pins, f"crossings[{k}].pins"
        )
        crossings.append(
            Crossing(
                c.rising,
                c.falling,
                style=style,
                pins=pins,
                channel=c.channel,
                source=None,
            )
        )
    ports: list[Port] = []
    for k, p in enumerate(message.ports):
        _known(p, f"ports[{k}]")
        reach = _choice(
            _P.Port.Reach.DESCRIPTOR, _REACHES, p.reach, f"ports[{k}].reach"
        )
        ports.append(Port(p.net, reach=reach, source=None))
    columns = tuple(_seg(s, f"columns[{k}]") for k, s in enumerate(message.columns))
    channels: list[Channel] = []
    for c, channel in enumerate(message.channels):
        _known(channel, f"channels[{c}]")
        bands: list[tuple[Seg, ...]] = []
        for b, band in enumerate(channel.bands):
            where = f"channels[{c}].bands[{b}]"
            _known(band, where)
            bands.append(
                tuple(
                    _seg(s, f"{where}.tracks[{t}]") for t, s in enumerate(band.tracks)
                )
            )
        channels.append(Channel(tuple(bands), source=None))
    return RowsPlan(
        rows=tuple(rows),
        twins=tuple(twins),
        crossings=tuple(crossings),
        ports=tuple(ports),
        columns=columns,
        channels=tuple(channels),
        source=None,
    )


def _seg(segment: plan_pb2.RowsPlan.Segment, where: str) -> Seg:
    _known(segment, where)
    part = _choice(_P.Part.DESCRIPTOR, _PARTS, segment.part, f"{where}.part")
    return Seg(segment.net, part)


def _known(message: Message, where: str) -> None:
    """Checks that `message`, at `where`, has only fields that plan.proto
    has. A binary message keeps those it doesn't as unknown fields, which
    the plan would lose, and so it keeps a field of a known number with
    another wire type (from a corrupt message, or a field whose type was
    changed, which plan.proto's rules forbid)."""
    unknown = sorted({f.field_number for f in UnknownFieldSet(message)})
    if unknown:
        # Message declares DESCRIPTOR None; the generated types set it.
        descriptor = cast(Descriptor, message.DESCRIPTOR)
        known = descriptor.fields_by_number.get(unknown[0])
        if known is not None:
            raise _Wrong(
                f"{where} has field {unknown[0]} with a wire type that plan.proto's "
                f"{known.name} = {known.number} doesn't have, so plan.py can't read it"
            )
        fields = [f"{f.name} = {f.number}" for f in descriptor.fields]
        has = (
            f"its only field is {fields[0]}"
            if len(fields) == 1
            else f"its fields are {_and(fields)}"
        )
        raise _Wrong(
            f"{where} has field {unknown[0]}, which plan.py doesn't know; {has}"
        )


def _choice(
    enum: EnumDescriptor, values: Mapping[_Choice, int], value: int, where: str
) -> _Choice:
    """The choice that enum `value` of field `where` stands for."""
    for choice, number in values.items():
        if number == value:
            return choice
    known = enum.values_by_number.get(value)
    named = known.name if known is not None else f"{value}"
    why = "which plan.py doesn't know" if value else "which chooses nothing"
    names = [enum.values_by_number[number].name for number in values.values()]
    raise _Wrong(f"{where} is {named}, {why}; {_choices(names)}")


def _from_enum(
    enum: EnumDescriptor, values: Mapping[_Choice, int], value: int, what: str
) -> _Choice:
    """The choice that a block parameter's enum `value` stands for."""
    for choice, number in values.items():
        if number == value:
            return choice
    known = enum.values_by_number.get(value)
    named = known.name if known is not None else f"{value}"
    wrong = f"a {what} that plan.py doesn't know" if value else f"no {what}"
    names = _or([enum.values_by_number[number].name for number in values.values()])
    raise _Wrong(f"{named} is {wrong}; give {names}")


def _choices(names: Sequence[str]) -> str:
    """What the choices of a field are, `names`."""
    if len(names) == 1:
        return f"the only choice is {names[0]}"
    return f"the choices are {_and(names)}"


# --- Labels and messages --------------------------------------------------


class _Wrong(Exception):
    """What is wrong with what was asked, and what would be valid: the end
    of a PlanError's message, which the public function that was called
    begins with its call."""


def _failed(source: Source, call: str, wrong: str | _Wrong) -> PlanError:
    """The PlanError of `call`, made at `source`."""
    return PlanError(located(source, f"{call}: {wrong}"))


def located(source: Source, text: str) -> str:
    """`text` after where its statement was written, as the rows' messages
    name it: "line 4: ..." for a picture's row; `text` alone for a
    statement without a source."""
    return f"{source}: {text}" if source else text


# The rows package: statements made in it state their sources rather than
# take them from the stack.
_PACKAGE = "ic.ledare.layout.rows"


def _caller() -> Source:
    """The file and line of the innermost call from outside the rows
    package, e.g. "ota_layout.py:31"; None if there is none. Skips this
    module's helpers and the `__init__` that `dataclasses` generates, whose
    file is "<string>" but whose globals are this module's."""
    frame = inspect.currentframe()
    while frame is not None:
        module = str(frame.f_globals.get("__name__", ""))
        if module != _PACKAGE and not module.startswith(_PACKAGE + "."):
            name = os.path.basename(frame.f_code.co_filename)
            return f"{name}:{frame.f_lineno}"
        frame = frame.f_back
    return None


def _parsed(label: str) -> Seg:
    match = _LABEL.fullmatch(label)
    if match is None:
        raise _Wrong(
            f"{_quote(label)} is no segment; a segment is a net's name, or the "
            "name and a part: net(L), net(R) or net(X)"
        )
    return Seg(match[1], _PART_OF[match[2] or ""])


def _segs(labels: str) -> tuple[Seg, ...]:
    return tuple(_parsed(label) for label in labels.split())


def _bands(text: str) -> tuple[tuple[Seg, ...], ...]:
    if not text.strip():
        return ()
    bands = tuple(_segs(band) for band in text.split("/"))
    for b, band in enumerate(bands):
        if not band:
            raise _Wrong(
                f'bands[{b}] is empty; "/" separates bands, each of one track or more'
            )
    return bands


def _once(listed: Sequence[Seg], what: str) -> None:
    """Checks that no segment is listed twice."""
    seen: set[Seg] = set()
    for s in listed:
        if s in seen:
            raise _Wrong(f"{s} is listed twice; list each {what} once")
        seen.add(s)


def _writable(s: Seg) -> bool:
    """Whether `s`'s label reads back as `s`."""
    match = _LABEL.fullmatch(str(s))
    return match is not None and Seg(match[1], _PART_OF[match[2] or ""]) == s


def _segs_code(listed: Sequence[Seg]) -> str:
    """`listed` as code: `segs("inn out(L)")` where the labels read back."""
    if listed and all(_writable(s) for s in listed):
        return f"segs({_quote(' '.join(map(str, listed)))})"
    return _tuple([repr(s) for s in listed])


def _quote(text: str) -> str:
    """`text` as a string literal, in double quotes unless it has some."""
    literal = repr(text)
    if literal.startswith("'") and '"' not in text:
        return f'"{literal[1:-1]}"'
    return literal


def _tuple(items: Sequence[str]) -> str:
    """The code of a tuple of `items`, themselves code."""
    if len(items) == 1:
        return f"({items[0]},)"
    return f"({', '.join(items)})"


def _code(value: object) -> str:
    """`value`, an argument of a call, as code."""
    if isinstance(value, str):
        return _quote(value)
    if isinstance(value, Seg):
        return repr(value)
    if isinstance(value, tuple):
        return _tuple([_code(v) for v in value])
    if isinstance(value, list):
        return f"[{', '.join(_code(v) for v in value)}]"
    return repr(value)


def _call(name: str, *args: object, **keywords: object) -> str:
    """The call of `name` with these arguments, as code; keywords that are
    None are left out, as not given."""
    given = [_code(a) for a in args]
    given += [f"{k}={_code(v)}" for k, v in keywords.items() if v is not None]
    return f"{name}({', '.join(given)})"


def _a(name: str) -> str:
    """`name` after its indefinite article: "a tuple", "an int"."""
    return f"{'an' if name[:1].lower() in tuple('aeiou') else 'a'} {name}"


def _and(items: Sequence[str]) -> str:
    return items[0] if len(items) == 1 else f"{', '.join(items[:-1])} and {items[-1]}"


def _or(items: Sequence[str]) -> str:
    return items[0] if len(items) == 1 else f"{', '.join(items[:-1])} or {items[-1]}"


def _pair(c: Crossing) -> str:
    return f"{c.rising}/{c.falling}"


def _listed(name: str, items: Sequence[str]) -> list[str]:
    """Field `name` of a plan listed as a tuple of `items`, each code with
    its comma, a line each."""
    if not items:
        return [f"    {name}=(),"]
    return [f"    {name}=(", *(f"        {item}" for item in items), "    ),"]


def tap_item(net: str) -> str:
    """A row of taps on `net` as items write it, tap("vss"): how the rows'
    messages name a tap row."""
    return _call("tap", net)


def _row_text(row: Transistors) -> str:
    """The names and axis of `row` joined as text, which may not read back."""
    words = list(row.left)
    if row.right is not None:
        words += ["|", *row.right]
    return " ".join(words)


def pictured(row: PartialRow) -> str:
    """`row` as items write it, without its options: tap("vdd"), or a row
    string, "M5 M6 | M6 M5"; its names in string literals, so that a name
    with a line break or a NUL can't end the comment that `describe` puts
    it in, or a message's line. How the rows' messages name a row where
    they name more than its statement. A crossing's place, which a plan to
    draw doesn't have among its rows, as its item: crossing("inp")."""
    if isinstance(row, Taps):
        return tap_item(row.net)
    if isinstance(row, CrossingPlace):
        return repr(row)
    return _quote(_row_text(row))


def _between(rows: Sequence[PartialRow], k: int) -> str:
    """Where channel k is: the rows it is between."""
    if not rows or k > len(rows):
        return "beyond the rows"
    if k == 0:
        return f"above {pictured(rows[0])}"
    if k == len(rows):
        return f"below {pictured(rows[-1])}"
    return f"between {pictured(rows[k - 1])} and {pictured(rows[k])}"


def channel_name(rows: Sequence[PartialRow], k: int) -> str:
    """Channel k of a plan with `rows`, as a message names it:
    "channels[3] (below "M1 | M2")"."""
    if not rows or k > len(rows):
        where = "beyond the rows"
    elif k == 0:
        where = f"above {pictured(rows[0])}"
    else:
        where = f"below {pictured(rows[k - 1])}"
    return f"channels[{k}] ({where})"


_PATH = re.compile(r"(rows|twins|crossings|ports|columns|channels)\[(\d+)\]")


def _rendered(plan: RowsPlan, problem: Problem) -> str:
    """`problem` as a line of a PlanError's message."""
    source, statement = _statement(plan, problem.path)
    text = f"{statement}: {problem.wrong}"
    if problem.valid:
        text += f"; {problem.valid}"
    return located(source, text)


def _statement(plan: RowsPlan, path: str) -> tuple[Source, str]:
    """The statement at `path` as a message names it, and its source."""
    if not path:
        return plan.source, "RowsPlan(...)"
    match = _PATH.fullmatch(path)
    if match is None:
        return None, path
    name, k = match[1], int(match[2])
    if name == "rows" and k < len(plan.rows):
        return plan.rows[k].source, repr(plan.rows[k])
    if name == "twins" and k < len(plan.twins):
        return plan.twins[k].source, repr(plan.twins[k])
    if name == "crossings" and k < len(plan.crossings):
        return plan.crossings[k].source, repr(plan.crossings[k])
    if name == "ports" and k < len(plan.ports):
        return plan.ports[k].source, repr(plan.ports[k])
    if name == "columns" and k < len(plan.columns):
        return None, f"{path} {plan.columns[k]}"
    if name == "channels" and k < len(plan.channels):
        return plan.channels[k].source, channel_name(plan.rows, k)
    return None, path
