"""Explicit placement plans and stack-local routing choices (plan.proto).

`Plan` owns an immutable placement graph, a `Stack` or a `Beside` composition. A stack
lists rows, taps and serial annotation groups from the top down, and owns
its turnings, twins, crossings, ports, columns and channel orders. Geometry
is derived from these choices, the schematic and the PDK. Local channel k
is above flattened row k; the final channel is below the bottom row.

`stack(name, rows=...)` reads Python row items. A bare string leaves its
turning open, `row` can state it, and `crossing` places a crossing between
rows. Completion fills those choices. Storage and drawing require a complete
plan. `to_proto` / `from_proto` preserve labels, plan-local IDs and explicit
choices, rejecting unknown fields and malformed identities.

A stack's `row`, `tap` and `group` selectors return current typed references.
Labels are local and unique through serial annotations; constructors and
editors check ownership without a global registry. Row/group edits require
exact current objects. Immutable replacement retains logical lineage; a new
constructor creates a distinct occurrence. `Plan.with_placement` preserves
retained IDs and allocates fresh ones without recycling removed IDs.
Independent variants never mutate one another.

Local routing editors return new stacks and change only named choices.
Validation checks their schematic-dependent consequences. `describe` lists
constructor code that reproduces choices (fresh ID history). Source metadata
records each declaration's line for diagnostics and is excluded from storage
and equality. Bare strings in `rows=` are located through the caller's AST.
`RowsError` covers layout failures; `PlanError` covers invalid declarations,
conversion and validation, including paths through serial annotations.
"""

from __future__ import annotations

import ast
import functools
import inspect
import itertools
import linecache
import os
import re
from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass, field, replace
from types import FrameType
from typing import Literal, NamedTuple, TypeVar, cast, get_args

from google.protobuf.descriptor import Descriptor, EnumDescriptor
from google.protobuf.message import Message
from google.protobuf.unknown_fields import UnknownFieldSet

from ic.ledare.layout.rows import plan_pb2

__all__ = [
    "Passive",
    "PassiveTerminal",
    "PassiveStack",
    "resistor",
    "capacitor",
    "passive_stack",
    "leaves",
    "CellRow",
    "Channel",
    "Columns",
    "Crossing",
    "CrossingPlace",
    "Edge",
    "Extent",
    "Group",
    "Grouped",
    "Item",
    "Part",
    "PartialRow",
    "Pins",
    "PlanError",
    "Plan",
    "Port",
    "Problem",
    "Reach",
    "Row",
    "RowsError",
    "Stack",
    "Beside",
    "BodyRegion",
    "TapCoverage",
    "beside",
    "stacks",
    "Terminal",
    "Sd",
    "Seg",
    "Shield",
    "Spacing",
    "Source",
    "Style",
    "Taps",
    "Transistors",
    "Twins",
    "cell_of",
    "columns_from_proto",
    "alignment_from_proto",
    "crossing",
    "from_proto",
    "group",
    "grouped",
    "pins_from_proto",
    "reach_from_proto",
    "row",
    "rows_of",
    "segs",
    "style_from_proto",
    "stack",
    "tap",
    "to_proto",
    "tracks",
]


class RowsError(ValueError):
    """The rows can't be laid out as drawn or planned."""


@dataclass(frozen=True)
class Problem:
    """What is wrong with one statement of a plan: plain data, which
    `PlanError.invalid` renders, and `PlanError.invalid_native` for native
    placement's rows."""

    # The statement: "rows[2]", "twins[0]", "crossings[1]", "ports[0]",
    # "columns[5]", "channels[3]"; "" for the plan as a whole (in
    # `invalid_native`'s error of a frame, "frames[1]"). Any other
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
    the plan as `describe` lists it; from native placement
    (`invalid_native`), a line "Rows:" and its rows instead, as `place_rows`
    takes them, or "Rows of frame('core', ...):" and a frame's, as
    `place_frames` takes them. From an edit, a helper or a conversion: the
    call's line, the call, what is wrong, and what the plan has or what
    would be valid."""

    def __init__(self, message: str, problems: Sequence[Problem] = ()) -> None:
        super().__init__(message)
        # Validation's, their paths among native placement's rows for
        # `invalid_native`'s, or within a frame's; () for an edit's, a
        # helper's or a conversion's.
        self.problems: tuple[Problem, ...] = tuple(problems)

    @classmethod
    def invalid(cls, plan: Stack, problems: Sequence[Problem]) -> PlanError:
        """The error of `plan`, which has `problems`."""
        lines = [_rendered(plan, problem) for problem in problems]
        return cls("\n".join(lines) + "\n\nPlan:\n" + plan.describe(), problems)

    @classmethod
    def invalid_native(
        cls,
        rows: Sequence[object],
        plan: Stack,
        problems: Sequence[Problem],
        frame: str = "",
        index: int = 0,
    ) -> PlanError:
        """The error of native placement's `rows`, as `place_rows` takes
        them, with `problems` of `plan`, the plan of their rows of
        transistors and taps: as `invalid`'s, but with the problems' paths
        numbered among `rows`, a problem of them all named
        `place_rows(...)`, and, after a line "Rows:", each of `rows` with its
        path, passive rows included, which a plan can't hold. Given the
        name of a `frame`, the ``index``th of `place_frames`' frames, the
        rows are that frame's, as `place_frames` takes them: every path is
        within it ("frames[1].rows[2]", and "frames[1]" for a problem of
        them all, which is named `frame('core', ...)`), and the line before
        the rows is "Rows of frame('core', ...):"."""
        held = [k for k, row in enumerate(rows) if any(row is r for r in plan.rows)]
        whole = f"frames[{index}]" if frame else ""
        within = f"{whole}." if frame else ""
        named = f"frame({frame!r}, ...)" if frame else "place_rows(...)"

        def held_row(path: str) -> re.Match[str] | None:
            """The start of `path`, if it is a row of the plan."""
            found = _ROW.match(path)
            return found if found and int(found[1]) < len(held) else None

        def numbered(problem: Problem) -> Problem:
            if not problem.path:
                return replace(problem, path=whole)
            found = held_row(problem.path)
            if found is None:
                return replace(problem, path=within + problem.path)
            path = f"rows[{held[int(found[1])]}]" + problem.path[found.end() :]
            return replace(problem, path=within + path)

        renumbered = [numbered(problem) for problem in problems]
        # A row's statement is found in the plan; any other path is printed
        # as it is, so numbered among `rows`.
        lines = [
            f"{named}: " + new.wrong + (f"; {new.valid}" if new.valid else "")
            if not old.path
            else _rendered(
                plan,
                old if _ROWS_PATH.fullmatch(old.path) and held_row(old.path) else new,
            )
            for old, new in zip(problems, renumbered, strict=True)
        ]
        header = f"Rows of {named}:" if frame else "Rows:"
        listing = [f"    {row!r},  # {within}rows[{k}]" for k, row in enumerate(rows)]
        return cls("\n".join([*lines, "", header, *listing]), renumbered)


Part = Literal["", "L", "R", "X"]  # whole, left, right, across
Sd = Literal["up", "down"]  # sources and drains up or down
Style = Literal["four_tracks", "two_tracks"]
Pins = Literal["one", "both"]  # a crossing port's pins: one side's, or both
# How far a port's pins reach: over the cell's height, or from what the
# column joins to the top or the bottom edge.
Reach = Literal["full", "top", "bottom"]
# Where the schematic says that a parent joins a port, at an edge of the
# cell: intent, not the plan's, which a port's `reach` must keep. The rows'
# pins are columns, which reach the top and bottom edges only.
Edge = Literal["top", "bottom", "left", "right"]
# A group's extent: "shared", the rows around it and its own drawn as if it
# weren't a group. (An extent of its own, "own", isn't built yet.)
Extent = Literal["shared"]
# Which nets' columns may cross a group's rows: "any"; or "clear", only its
# own nets' (its devices' terminals and bulks, and its tap rows' nets),
# which keeps the others beside its rows' diffusion.
Columns = Literal["any", "clear"]

# A group's name: letters, digits and "_".
_NAME = re.compile(r"[A-Za-z0-9_]+")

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
class _Node(_Statement):
    # An in-memory edit lineage, never serialized or used to order nodes.
    # replace() preserves it; independently constructed nodes get new ones.
    _identity: object = field(default_factory=object, compare=False, kw_only=True)


@dataclass(frozen=True, repr=False)
class Taps(_Node):
    """A row of taps on `net`: substrate taps if it is the bulk of NMOS
    rows, well taps if it is the bulk of PMOS rows."""

    net: str
    name: str = field(default="", kw_only=True)

    def __repr__(self) -> str:
        return _call("tap", self.net, name=self.name or None)


@dataclass(frozen=True, repr=False)
class Transistors(_Node):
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
    name: str = field(default="", kw_only=True)

    def terminal(
        self,
        device: str,
        pin: Literal["g", "d", "s", "b"],
        *,
        segment: Literal["whole", "left", "right"] = "whole",
    ) -> Terminal:
        """All occurrences of a device terminal in this row and segment."""
        if pin not in ("g", "d", "s", "b"):
            raise _failed(_caller(), "terminal", f"unknown MOS terminal {pin!r}")
        if segment not in ("whole", "left", "right"):
            raise _failed(_caller(), "terminal", f"unknown segment {segment!r}")
        if segment != "whole" and self.right is None:
            raise _failed(
                _caller(), "terminal", "an unmirrored row has only a whole segment"
            )
        names = (
            self.left
            if segment == "left"
            else self.right or ()
            if segment == "right"
            else self.left + (self.right or ())
        )
        if device not in names:
            raise _failed(
                _caller(),
                "terminal",
                f"row {self.name or repr(self)} has no {device} in its {segment} segment",
            )
        return Terminal(self, device, pin, segment)

    def __repr__(self) -> str:
        try:
            text = _row_text(self)
            sides = _row(text)
        except (_Wrong, TypeError):
            pass
        else:
            if (
                sides == (self.left, self.right)
                and (self.sd is None or self.sd in get_args(Sd))
                and _whole(self.dummies)
            ):
                return _call(
                    "row",
                    text,
                    sd=self.sd,
                    dummies=self.dummies or None,
                    name=self.name or None,
                )
        right = "" if self.right is None else f", {_code(self.right)}"
        sd = "None" if self.sd is None else _quote(self.sd)
        dummies = f", dummies={self.dummies!r}" if self.dummies != 0 else ""
        name = f", name={self.name!r}" if self.name else ""
        return f"Transistors({_code(self.left)}{right}, sd={sd}{dummies}{name})"


# A row of the cell: a plan's rows are these and groups of them.
CellRow = Taps | Transistors


@dataclass(frozen=True)
class Terminal:
    """A checked row occurrence; net and geometry are resolved with the schematic."""

    row: Transistors
    device: str
    pin: Literal["g", "d", "s", "b"]
    segment: Literal["whole", "left", "right"]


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
    `style` is how they cross, "four_tracks" on four tracks of their own,
    or "two_tracks", one per net, with different surroundings;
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


@dataclass(frozen=True, repr=False)
class Group(_Node):
    """A run of a plan's rows that the plan treats as one, named `name`,
    and what attaches to it (proposals/groups.md): `rows`, from the top
    down, which may be groups of their own, and in a partial plan places
    where pairs cross, which completing takes out; its extent, "shared",
    the only one so far, which draws the rows around it and its own as if
    it weren't a group (their taps, implants and wells reach across it);
    and its columns: "any", any net's column crossing its rows as it would
    without the group, or "clear", only the columns of its nets (its
    devices' terminals and bulks, and its tap rows' nets) crossing its
    span, its rows in y and the extent of their diffusion in x, which the
    library keeps the others' off, pins included, wherever their extents
    meet its rows. Its name is unique in its plan, of letters,
    digits and "_", and it holds a row of transistors, in it or in a group
    inside it, which validation checks. `repr` gives the item that makes
    it, `group(...)`, or its constructor where the item can't make it."""

    name: str
    rows: tuple[PartialRow, ...]
    extent: Extent = field(kw_only=True)
    columns: Columns = field(kw_only=True)

    def __repr__(self) -> str:
        head, arguments = _group_parts(self)
        return f"{head}({', '.join(arguments)})"


_Selected = TypeVar("_Selected", Taps, Transistors, Group)


# A row of a plan, from the top down: a row of the cell, or a group of them.
Row = Taps | Transistors | Group

# A partial plan's rows, from the top down: rows, each turning open or
# stated, and the places where pairs of nets cross the axis.
PartialRow = Row | CrossingPlace

# What a block writes its rows as, from the top down (see the module's
# docstring and `rows_of`): a row string, a row that `tap` or `row` made,
# a place that `crossing` made, or a group that `group` made.
Item = str | Taps | Transistors | CrossingPlace | Group


@dataclass(frozen=True)
class Grouped:
    """A group of a plan where it stands: its `path` among the plan's rows
    ("rows[2]", "rows[2].rows[1]"), the `group`, and the first and the
    last of the cell's rows that it holds, from the top (`last` is
    `first - 1` for a group that holds none)."""

    path: str
    group: Group
    first: int
    last: int


def cell_of(rows: Sequence[PartialRow]) -> tuple[CellRow, ...]:
    """The cell's rows of a plan's or a partial plan's `rows`, from the top
    down: the rows with each group's rows in their places, without
    crossings' places."""
    cells, _ = _walk(rows)
    return tuple(row for _, row in cells)


def grouped(rows: Sequence[PartialRow]) -> tuple[Grouped, ...]:
    """The groups of a plan's or a partial plan's `rows`, each where it
    stands, a group before the groups inside it."""
    _, groups = _walk(rows)
    return tuple(groups)


def _walk(
    rows: Sequence[PartialRow],
) -> tuple[list[tuple[str, CellRow]], list[Grouped]]:
    """The cell's rows of `rows`, each with its path among them, and their
    groups, each where it stands (see `Grouped`). A group's rows that
    aren't a tuple or a list, which only code that isn't type-checked can
    give, hold no row."""
    cells: list[tuple[str, CellRow]] = []
    groups: list[Grouped] = []

    def visit(items: Sequence[object], prefix: str) -> None:
        for k, item in enumerate(items):
            path = f"{prefix}rows[{k}]"
            if isinstance(item, Group):
                first, at = len(cells), len(groups)
                groups.append(Grouped(path, item, first, first - 1))
                held = item.rows if isinstance(item.rows, (tuple, list)) else ()
                visit(held, f"{path}.")
                groups[at] = Grouped(path, item, first, len(cells) - 1)
            elif isinstance(item, (Taps, Transistors)):
                cells.append((path, item))

    visit(rows, "")
    return cells, groups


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
    keeps either, or none; no reach keeps "left" or "right", which the
    rows refuse."""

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


@dataclass(frozen=True, repr=False)
class Shield(_Statement):
    """Columns of `net` and its image flanked by grounded/supply columns."""

    net: str
    by: str = field(kw_only=True)

    def __repr__(self) -> str:
        return f"Shield({_quote(self.net)}, by={_quote(self.by)})"


@dataclass(frozen=True, repr=False)
class Spacing(_Statement):
    """Minimum column separation between two sets of nets and their images."""

    a: str | tuple[str, ...]
    b: str | tuple[str, ...]
    pitches: int = field(kw_only=True)

    def __post_init__(self) -> None:
        super().__post_init__()
        groups: list[tuple[str, ...]] = []
        for group in (self.a, self.b):
            nets = (group,) if isinstance(group, str) else group
            if (
                not isinstance(nets, tuple)
                or not nets
                or any(
                    not isinstance(net, str) or not net or net.isspace() for net in nets
                )
            ):
                raise _failed(
                    self.source,
                    "Spacing",
                    "each side needs a net or a nonempty tuple of nets",
                )
            groups.append(tuple(sorted(set(nets))))
        if set(groups[0]) & set(groups[1]):
            raise _failed(
                self.source, "Spacing", "the two sets of nets must be disjoint"
            )
        if type(self.pitches) is not int or not 1 <= self.pitches <= 2**32 - 1:
            raise _failed(
                self.source, "Spacing", "pitches must be a positive uint32 integer"
            )
        a, b = sorted(groups)
        object.__setattr__(self, "a", a)
        object.__setattr__(self, "b", b)

    def __repr__(self) -> str:
        a = self.a[0] if len(self.a) == 1 else self.a
        b = self.b[0] if len(self.b) == 1 else self.b
        return _call("Spacing", a, b, pitches=self.pitches)


@dataclass(frozen=True, kw_only=True, repr=False)
class Stack(_Node):
    """A plan of transistors in rows (see the module's docstring and
    plan.proto)."""

    rows: tuple[PartialRow, ...]  # from the top down
    name: str = "core"
    twins: tuple[Twins, ...] = ()
    # From the lowest up: in a channel by their order there, and a crossing
    # in a lower channel (a higher number) before any in a higher one.
    crossings: tuple[Crossing, ...] = ()
    ports: tuple[Port, ...] = ()  # each port of the rows once
    columns: tuple[Seg, ...] = ()  # in placing order
    channels: tuple[Channel, ...] = ()  # from the top down, len(rows) + 1
    shields: tuple[Shield, ...] = ()
    spacings: tuple[Spacing, ...] = ()

    def __post_init__(self) -> None:
        super().__post_init__()
        if wrong := _name_wrong(self.name):
            raise _failed(self.source, "stack", wrong)
        names: dict[str, _Node] = {}
        seen: set[object] = set()
        for node in _nodes(self):
            if node._identity in seen:
                raise _failed(
                    self.source,
                    "stack",
                    "one layout object is placed twice; construct a separate row for each occurrence",
                )
            seen.add(node._identity)
            if node is self:
                continue
            name = node.name
            if name:
                if wrong := _name_wrong(name):
                    raise _failed(node.source, "stack", wrong)
                if name in names:
                    raise _failed(
                        node.source,
                        "stack",
                        f"duplicate label {name!r} in stack {self.name!r}",
                    )
                names[name] = node

    def row(self, name: str) -> Transistors:
        """Select a transistor row in this stack, through serial annotations."""
        return self._select(name, Transistors)

    def tap(self, name: str) -> Taps:
        """Select a tap row in this stack."""
        return self._select(name, Taps)

    def _select(self, name: str, kind: type[_Selected]) -> _Selected:
        found = [node for node in _nodes(self)[1:] if node.name == name and name]
        if found and isinstance(found[0], kind):
            return found[0]
        choices = (
            ", ".join(
                repr(node.name)
                for node in _nodes(self)[1:]
                if isinstance(node, kind) and node.name
            )
            or "none"
        )
        detail = (
            f"{name!r} is {type(found[0]).__name__}, not {kind.__name__}"
            if found
            else f"no {kind.__name__} named {name!r}"
        )
        raise _failed(
            _caller(), f"stack {self.name!r}", f"{detail}; available: {choices}"
        )

    def index(self, row: CellRow) -> int:
        """The local row index for an exact row reference, never a same-label copy."""
        for k, candidate in enumerate(self.cell_rows()):
            if candidate is row:
                return k
        raise _failed(
            _caller(),
            f"stack {self.name!r}",
            "row reference does not belong to this stack",
        )

    def cell_rows(self) -> tuple[CellRow, ...]:
        """The cell's rows, from the top down: the plan's rows with each
        group's rows in their places. The rows that channels, crossings'
        channels and `with_row` count."""
        return cell_of(self.rows)

    def row_name(self, k: int) -> str:
        """The cell's row `k`, as messages name it: by its path among the
        plan's rows, and the cell's row where they differ, "rows[3]",
        "rows[2].rows[1] (the cell's row 3)"."""
        cells, _ = _walk(self.rows)
        return _cell_name(cells[k][0], k)

    def group(self, name: str) -> Group:
        """The group named `name`."""
        return self._select(name, Group)

    def with_row(
        self,
        row: CellRow,
        *,
        sd: Sd | None = None,
        dummies: int | None = None,
    ) -> Stack:
        """Edit this exact row, preserving its logical identity in the new stack."""
        return self._with_row_index(self.index(row), sd=sd, dummies=dummies)

    def group_rows(
        self,
        name: str,
        first: CellRow,
        last: CellRow,
        *,
        extent: Extent = "shared",
        columns: Columns = "any",
    ) -> Stack:
        """Wrap an owned, contiguous row range in a serial annotation."""
        return self._group_indices(
            name, self.index(first), self.index(last), extent=extent, columns=columns
        )

    def with_group(
        self,
        group: Group,
        *,
        extent: Extent | None = None,
        columns: Columns | None = None,
    ) -> Stack:
        """Edit an annotation selected from this stack."""
        if not any(node is group for node in _nodes(self)):
            raise _failed(
                _caller(), "with_group", "group reference does not belong to this stack"
            )
        return self._with_group_name(group.name, extent=extent, columns=columns)

    def _group_row_index(self, name: str, k: int = 0) -> int:
        """The number among the cell's rows, from the top, of group `name`'s
        row `k` (from 0, its first row from the top). Channel k is above the
        cell's row k, so `row_of("pair", 1)` is also the channel above the
        group's second row."""
        source = _caller()
        call = _call("row_of", name, k)
        found = self._grouped(name, source, call)
        count = found.last - found.first + 1
        if not 0 <= k < count:
            rows = f"its rows are 0 to {count - 1}" if count else "it holds no rows"
            raise _failed(source, call, f"group {name} has no row {k}; {rows}")
        return found.first + k

    def _with_row_index(
        self, row: int, *, sd: Sd | None = None, dummies: int | None = None
    ) -> Stack:
        """The cell's row `row` (from the top, from 0) turned as `sd` says,
        with `dummies` dummy fingers at each outer end, as far as they are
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
        cells, groups = _walk(self.rows)
        turnable = [
            _cell_name(path, k)
            for k, (path, r) in enumerate(cells)
            if isinstance(r, Transistors)
        ]
        has = (
            f"the plan's rows of transistors are {_and(turnable)}"
            if turnable
            else "the plan has no rows of transistors"
        )
        if not 0 <= row < len(cells):
            missing = (
                f"the cell has no row {row}"
                if groups
                else f"the plan has no rows[{row}]"
            )
            raise _failed(source, call, f"{missing}; {has}")
        path, old = cells[row]
        if not isinstance(old, Transistors):
            what = (
                "sources and drains to turn"
                if dummies is None
                else "transistors to put dummies beside"
                if sd is None
                else "sources and drains to turn or transistors to put dummies beside"
            )
            raise _failed(
                source,
                call,
                f"{_cell_name(path, row)} is {old!r}, which has no {what}; {has}",
            )
        new = replace(
            old,
            sd=old.sd if sd is None else sd,
            dummies=old.dummies if dummies is None else dummies,
            source=source,
        )
        return replace(self, rows=_put(self.rows, path, new), source=source)

    def _group_indices(
        self,
        name: str,
        first: int,
        last: int,
        *,
        extent: Extent = "shared",
        columns: Columns = "any",
    ) -> Stack:
        """The cell's rows `first` to `last` (from the top, from 0) in a new
        group named `name`, with `extent` and `columns`. They must be the
        whole of neighbouring statements of one list of the plan's rows:
        rows of it, and groups of it whole, as a group can't be cut in two.
        Wrapping adds no row, so the channels stay as they are. A name that
        isn't letters, digits and "_", or that a group of the plan has, is
        refused."""
        source = _caller()
        call = _call(
            "group_rows",
            name,
            first,
            last,
            extent=None if extent == "shared" else extent,
            columns=None if columns == "any" else columns,
        )
        wrong = _name_wrong(name) or _choices_wrong(extent, columns)
        if wrong:
            raise _failed(source, call, wrong)
        cells, groups = _walk(self.rows)
        if any(g.group.name == name for g in groups):
            raise _failed(
                source, call, f"the plan has a group {name}; name each group once"
            )
        if not 0 <= first <= last < len(cells):
            raise _failed(
                source,
                call,
                f"the cell's rows are 0 to {len(cells) - 1}, so they have no rows "
                f"{first} to {last}; give the first and the last of the rows to "
                "group, from the top",
            )
        a, b = _indices(cells[first][0]), _indices(cells[last][0])
        # The list that holds both, and the statements of it that hold them.
        common = 0
        while common < min(len(a), len(b)) - 1 and a[common] == b[common]:
            common += 1
        low, high = a[common], b[common]
        prefix = "".join(f"rows[{k}]." for k in a[:common])
        held = [
            k
            for k, (path, _) in enumerate(cells)
            if any(
                path == f"{prefix}rows[{j}]" or path.startswith(f"{prefix}rows[{j}].")
                for j in range(low, high + 1)
            )
        ]
        if held != list(range(first, last + 1)):
            # The groups that hold the first row from before it, or the last
            # row to after it.
            ends = (f"{prefix}rows[{low}]", f"{prefix}rows[{high}]")
            cut = [
                g.group.name
                for g in groups
                if g.path in ends and (g.first < first or g.last > last)
            ]
            names = _and([f"group {name}" for name in cut]) if cut else "a group"
            raise _failed(
                source,
                call,
                f"the cell's rows {first} to {last} would cut {names} in two; "
                "group rows of one list of the plan, and groups whole",
            )

        def wrap(items: tuple[PartialRow, ...]) -> tuple[PartialRow, ...]:
            held = items[low : high + 1]
            new = Group(name, held, extent=extent, columns=columns, source=source)
            return items[:low] + (new,) + items[high + 1 :]

        rows = _changed(self.rows, a[:common], wrap)
        return replace(self, rows=rows, source=source)

    def _with_group_name(
        self,
        name: str,
        *,
        extent: Extent | None = None,
        columns: Columns | None = None,
    ) -> Stack:
        """Group `name` with `extent` and `columns`, as far as they are
        given; at least one of them is."""
        source = _caller()
        call = _call("with_group", name, extent=extent, columns=columns)
        if extent is None and columns is None:
            raise _failed(
                source, call, "give extent, the group's extent, columns, or both"
            )
        wrong = _choices_wrong(extent, columns)
        if wrong:
            raise _failed(source, call, wrong)
        found = self._grouped(name, source, call)
        old = found.group
        new = replace(
            old,
            extent=old.extent if extent is None else extent,
            columns=old.columns if columns is None else columns,
            source=source,
        )
        return replace(self, rows=_put(self.rows, found.path, new), source=source)

    def _grouped(self, name: str, source: Source, call: str) -> Grouped:
        """Group `name` where it stands; a PlanError if the plan has none,
        or more than one."""
        groups = grouped(self.rows)
        found = [g for g in groups if g.group.name == name]
        if not found:
            names = [g.group.name for g in groups]
            has = (
                f"its groups are {_and(names)}"
                if len(names) > 1
                else f"its only group is {names[0]}"
                if names
                else "it has none"
            )
            raise _failed(source, call, f"the plan has no group {name}; {has}")
        if len(found) > 1:
            raise _failed(
                source,
                call,
                f"{_and([g.path for g in found])} are all named {name}; name each "
                "group once",
            )
        return found[0]

    def with_twins(self, *pairs: str) -> Stack:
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
    ) -> Stack:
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

    def crossings_from_bottom(self, *nets: str) -> Stack:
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

    def port(self, net: str, *, reach: Reach) -> Stack:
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

    def shield(self, net: str, *, by: str) -> Stack:
        """Flank every column of `net` and its image by `by`, a pitch away.

        State shields before completing the stack so column placement can
        reserve them. The schematic and tap-rail requirements are validated
        when the stack is completed or drawn.
        """
        source = _caller()
        call = _call("shield", net, by=by)
        for held in self.shields:
            if held.net == net:
                if held.by == by:
                    return self
                raise _failed(source, call, f"{net} is already shielded by {held.by}")
        return replace(
            self,
            shields=(*self.shields, Shield(net, by=by, source=source)),
            source=source,
        )

    def spacing(
        self, a: str | tuple[str, ...], b: str | tuple[str, ...], *, pitches: int
    ) -> Stack:
        """Keep columns of the two net sets at least `pitches` apart.

        Applies where their extents overlap, also to the simultaneous routing
        images/twins of both sets. State it before completing the stack so
        track ordering can use the constrained column positions.
        """
        source = _caller()
        statement = Spacing(a, b, pitches=pitches, source=source)
        if statement in self.spacings:
            return self
        return replace(self, spacings=(*self.spacings, statement), source=source)

    def with_columns(self, columns: str | Sequence[Seg]) -> Stack:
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

    def with_tracks(self, channel: int, tracks: str | Channel) -> Stack:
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
        with its path, `# rows[k]`, and the cell's row where that differs
        (`# rows[2].rows[1] (the cell's row 3)`); a group lists its rows
        inside it, with its path on its first line. Each channel has one
        with its index and the cell's rows it is above, between or below
        ("beyond the rows" past the last), whose names are quoted as string
        literals, and the group it is in, if both rows are in one. Rows
        print as `tap(...)`, `row(...)` and `group(...)`, or their
        constructors where an item can't make them. Evaluated with this
        module's names in scope, the listing gives the plan back, partial
        and invalid plans included, whatever names it holds."""
        cells, groups = _walk(self.rows)
        at = {path: k for k, (path, _) in enumerate(cells)}
        rows = _listing(self.rows, "", at)
        cell_rows = [row for _, row in cells]
        channels = [
            f"{channel!r},  # channels[{k}], {_between(cell_rows, k)}"
            + _within(groups, k)
            for k, channel in enumerate(self.channels)
        ]
        lines = ["Stack(", f"    name={self.name!r},"]
        lines += _listed("rows", rows)
        lines += _listed("twins", [f"{twins!r}," for twins in self.twins])
        lines += _listed("crossings", [f"{c!r}," for c in self.crossings])
        lines += _listed("ports", [f"{p!r}," for p in self.ports])
        if self.shields:
            lines += _listed("shields", [f"{s!r}," for s in self.shields])
        if self.spacings:
            lines += _listed("spacings", [f"{s!r}," for s in self.spacings])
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


@dataclass(frozen=True, kw_only=True)
class Passive(_Node):
    """One schematic passive, using the existing intrinsic drawing rules."""

    name: str
    kind: Literal["resistor", "capacitor"]
    flipped: bool = False
    contacts: Literal["left", "right"] = "right"

    def __post_init__(self) -> None:
        super().__post_init__()
        _connection_name(self.name)
        if self.kind not in ("resistor", "capacitor"):
            raise _failed(self.source, self.name, "invalid passive kind")
        if not isinstance(self.flipped, bool) or self.contacts not in ("left", "right"):
            raise _failed(self.source, self.name, "invalid passive orientation")
        if (self.kind == "capacitor" and self.flipped) or (
            self.kind == "resistor" and self.contacts != "right"
        ):
            raise _failed(
                self.source, self.name, "orientation does not apply to this passive"
            )

    def terminal(self, pin: Literal["a", "b", "body"]) -> PassiveTerminal:
        if pin not in ("a", "b", "body") or (pin == "body" and self.kind != "resistor"):
            raise _failed(_caller(), self.name, "invalid passive terminal")
        return PassiveTerminal(self, pin)

    def describe(self) -> str:
        return (
            f"resistor({self.name!r}, flipped={self.flipped!r})"
            if self.kind == "resistor"
            else f"capacitor({self.name!r}, contacts={self.contacts!r})"
        )


@dataclass(frozen=True)
class PassiveTerminal:
    device: Passive
    pin: Literal["a", "b", "body"]


@dataclass(frozen=True, kw_only=True, repr=False)
class PassiveStack(_Node):
    """Passive drawings top to bottom, with optional straight adjacent joins.

    A join aligns terminal centres in x and connects vertically on the higher
    terminal metal. It never searches for a detour. Other adjacent devices
    align their drawing centres. Clearances and all access/via footprints
    participate in placement before the enclosing composition is packed.
    """

    name: str
    devices: tuple[Passive, ...]
    joins: tuple[tuple[PassiveTerminal, PassiveTerminal], ...] = ()

    def __post_init__(self) -> None:
        super().__post_init__()
        _connection_name(self.name)
        if (
            not isinstance(self.devices, tuple)
            or not self.devices
            or any(not isinstance(d, Passive) for d in self.devices)
        ):
            raise _failed(
                self.source, self.name, "passive stack needs a tuple of devices"
            )
        if len({d.name for d in self.devices}) != len(self.devices) or len(
            {d._identity for d in self.devices}
        ) != len(self.devices):
            raise _failed(self.source, self.name, "duplicate passive device")
        if not isinstance(self.joins, tuple):
            raise _failed(self.source, self.name, "joins must be a tuple")
        used: set[object] = set()
        for pair in self.joins:
            if (
                not isinstance(pair, tuple)
                or len(pair) != 2
                or any(not isinstance(t, PassiveTerminal) for t in pair)
            ):
                raise _failed(
                    self.source, self.name, "a join needs two passive terminals"
                )
            a, b = pair
            for t in pair:
                t.device.terminal(t.pin)
            if not any(
                a.device is x and b.device is y
                for x, y in zip(self.devices, self.devices[1:])
            ):
                raise _failed(
                    self.source,
                    self.name,
                    "join terminals must belong to adjacent current devices, upper then lower",
                )
            if a.device._identity in used:
                raise _failed(
                    self.source, self.name, "one straight join per adjacent device pair"
                )
            used.add(a.device._identity)

    def join(self, upper: PassiveTerminal, lower: PassiveTerminal) -> PassiveStack:
        return replace(self, joins=(*self.joins, (upper, lower)))

    def device(self, name: str) -> Passive:
        for d in self.devices:
            if d.name == name:
                return d
        raise _failed(_caller(), self.name, f"no passive device named {name}")

    def with_device(self, old: Passive, new: Passive) -> PassiveStack:
        """Replace a current device and rebind this stack's join terminals."""
        if not any(d is old for d in self.devices):
            raise _failed(_caller(), self.name, "passive device is foreign or stale")
        return replace(
            self,
            devices=tuple(new if d is old else d for d in self.devices),
            joins=tuple(
                (
                    replace(a, device=new) if a.device is old else a,
                    replace(b, device=new) if b.device is old else b,
                )
                for a, b in self.joins
            ),
        )

    def describe(self) -> str:
        parts = ", ".join(d.describe() for d in self.devices)
        text = f"passive_stack({self.name!r}, {parts})"
        if self.joins:
            joins = "".join(
                f".join(p.device({a.device.name!r}).terminal({a.pin!r}), p.device({b.device.name!r}).terminal({b.pin!r}))"
                for a, b in self.joins
            )
            text = f"(lambda p: p{joins})({text})"
        return text

    def __repr__(self) -> str:
        return self.describe()


def resistor(name: str, *, flipped: bool = False) -> Passive:
    return Passive(name=name, kind="resistor", flipped=flipped, source=_caller())


def capacitor(name: str, *, contacts: Literal["left", "right"] = "right") -> Passive:
    return Passive(name=name, kind="capacitor", contacts=contacts, source=_caller())


def passive_stack(name: str, *devices: Passive) -> PassiveStack:
    return PassiveStack(name=name, devices=devices, source=_caller())


@dataclass(frozen=True, kw_only=True, repr=False)
class Beside(_Node):
    """Independent frames in left-to-right order, with one vertical datum."""

    name: str
    children: tuple[Stack | PassiveStack | Beside, ...]
    align: Literal["bottom", "top"] = "bottom"
    min_gap: int = 0

    def __post_init__(self) -> None:
        super().__post_init__()
        if not isinstance(self.name, str) or not re.fullmatch(
            r"[A-Za-z_][A-Za-z_0-9]*", self.name
        ):
            raise _failed(self.source, "beside", "name must be an identifier")
        if not isinstance(self.children, tuple) or len(self.children) < 2:
            raise _failed(self.source, self.name, "beside needs at least two children")
        if any(not isinstance(c, (Stack, PassiveStack, Beside)) for c in self.children):
            raise _failed(
                self.source, self.name, "children must be stacks or compositions"
            )
        if self.align not in ("bottom", "top"):
            raise _failed(self.source, self.name, "alignment must be bottom or top")
        if not _whole(self.min_gap) or not 0 <= self.min_gap < 2**63:
            raise _failed(
                self.source,
                self.name,
                "minimum gap must be nonnegative integer nanometers",
            )
        names = [c.name for c in self.children]
        if len(set(names)) != len(names):
            raise _failed(self.source, self.name, "duplicate child label")
        identities = [n._identity for n in _nodes(self)]
        if len(set(identities)) != len(identities):
            raise _failed(
                self.source, self.name, "a placement or row occurs more than once"
            )

    def stack(self, name: str) -> Stack:
        """Select a direct child stack; nested compositions are separate scopes."""
        for child in self.children:
            if child.name == name:
                if isinstance(child, Stack):
                    return child
                raise _failed(
                    _caller(), self.name, f"{name} is a composition, not a stack"
                )
        raise _failed(_caller(), self.name, f"no child stack named {name}")

    def passives(self, name: str) -> PassiveStack:
        for child in self.children:
            if child.name == name and isinstance(child, PassiveStack):
                return child
        raise _failed(_caller(), self.name, f"no child passive stack named {name}")

    def with_child(
        self,
        child: Stack | PassiveStack | Beside,
        replacement: Stack | PassiveStack | Beside,
    ) -> Beside:
        """Replace this exact direct child; a foreign or stale reference fails."""
        if not any(c is child for c in self.children):
            raise _failed(
                _caller(), self.name, "child does not belong to this composition"
            )
        return replace(
            self,
            children=tuple(replacement if c is child else c for c in self.children),
        )

    def describe(self) -> str:
        children = ",\n".join(
            "    " + c.describe().replace("\n", "\n    ") for c in self.children
        )
        return f"beside({self.name!r},\n{children},\n    align={self.align!r}, min_gap={self.min_gap},\n)"

    def __repr__(self) -> str:
        return self.describe()


def beside(
    name: str,
    *children: Stack | PassiveStack | Beside,
    align: Literal["bottom", "top"] = "bottom",
    min_gap: int = 0,
) -> Beside:
    """Compose local frames without changing their rows or routing choices."""
    return Beside(
        name=name, children=children, align=align, min_gap=min_gap, source=_caller()
    )


def leaves(
    placement: Stack | PassiveStack | Beside,
) -> tuple[Stack | PassiveStack, ...]:
    """All physical frames, including intrinsic passive assemblies."""
    if not isinstance(placement, Beside):
        return (placement,)
    return tuple(s for c in placement.children for s in leaves(c))


def stacks(placement: Stack | PassiveStack | Beside) -> tuple[Stack, ...]:
    """Leaf stacks in deterministic left-to-right order."""
    return tuple(s for s in leaves(placement) if isinstance(s, Stack))


@dataclass(frozen=True, kw_only=True)
class Access(_Node):
    """A terminal track or tap rail, exported to a bounded side landing."""

    name: str
    within: Stack | PassiveStack
    net: str
    anchor: Terminal | Taps | PassiveTerminal
    exit: Literal["left", "right"]
    technique: Literal["terminal_track", "rail_side", "passive_side"]
    balance: Literal["none", "local_mate"] = "none"

    def __post_init__(self) -> None:
        super().__post_init__()
        _connection_name(self.name)
        if (
            not isinstance(self.within, (Stack, PassiveStack))
            or not isinstance(self.net, str)
            or not self.net
        ):
            raise _failed(
                self.source, self.name, "access needs an owning stack and net"
            )
        if self.exit not in ("left", "right") or self.balance not in (
            "none",
            "local_mate",
        ):
            raise _failed(self.source, self.name, "invalid access exit or balance")
        if isinstance(self.anchor, PassiveTerminal):
            self.anchor.device.terminal(self.anchor.pin)
            if (
                not isinstance(self.within, PassiveStack)
                or not any(self.anchor.device is d for d in self.within.devices)
                or self.technique != "passive_side"
                or self.balance != "none"
            ):
                raise _failed(
                    self.source,
                    self.name,
                    "passive_side needs a current passive terminal and no mate",
                )
            return
        if not isinstance(self.within, Stack):
            raise _failed(self.source, self.name, "row access needs a transistor stack")
        if isinstance(self.anchor, Terminal):
            r = self.anchor.row
            r.terminal(self.anchor.device, self.anchor.pin, segment=self.anchor.segment)
            if self.technique != "terminal_track":
                raise _failed(
                    self.source, self.name, "terminal access requires terminal_track"
                )
        elif isinstance(self.anchor, Taps):
            r = self.anchor
            if self.technique != "rail_side" or self.balance != "none":
                raise _failed(
                    self.source,
                    self.name,
                    "tap access requires rail_side without a mate",
                )
        else:
            raise _failed(self.source, self.name, "anchor must be a terminal or tap")
        if not any(r is row for row in self.within.cell_rows()):
            raise _failed(
                self.source, self.name, "anchor is foreign or stale in its stack"
            )


@dataclass(frozen=True)
class Lane(_Node):
    """An ordered corridor lane; its coordinate is derived from the PDK."""

    name: str

    def __post_init__(self) -> None:
        super().__post_init__()
        _connection_name(self.name)


@dataclass(frozen=True, kw_only=True)
class Corridor(_Node):
    """Ordered routing lanes between adjacent direct composition children."""

    name: str
    within: Beside
    between: tuple[Stack | PassiveStack | Beside, Stack | PassiveStack | Beside]
    lanes: tuple[Lane, ...]

    def __post_init__(self) -> None:
        super().__post_init__()
        _connection_name(self.name)
        if (
            not isinstance(self.within, Beside)
            or not isinstance(self.between, tuple)
            or len(self.between) != 2
        ):
            raise _failed(
                self.source,
                self.name,
                "corridor needs two adjacent children of a composition",
            )
        if not any(
            a is self.between[0] and b is self.between[1]
            for a, b in zip(self.within.children, self.within.children[1:])
        ):
            raise _failed(
                self.source,
                self.name,
                "corridor children must be current, adjacent and left-to-right",
            )
        if (
            not isinstance(self.lanes, tuple)
            or not self.lanes
            or any(not isinstance(l, Lane) for l in self.lanes)
        ):
            raise _failed(self.source, self.name, "corridor needs a tuple of lanes")
        if len({l.name for l in self.lanes}) != len(self.lanes):
            raise _failed(self.source, self.name, "duplicate lane label")

    def lane(self, name: str) -> Lane:
        for lane in self.lanes:
            if lane.name == name:
                return lane
        raise _failed(
            _caller(),
            self.name,
            f"no lane {name!r}; available: {', '.join(l.name for l in self.lanes)}",
        )


@dataclass(frozen=True, kw_only=True)
class Route(_Node):
    """One same-net tree: m2 arms and an m3 trunk in an ordered lane."""

    name: str
    net: str
    endpoints: tuple[Access, ...]
    corridor: Corridor | None = None
    lane: Lane | None = None

    def __post_init__(self) -> None:
        super().__post_init__()
        _connection_name(self.name)
        if not isinstance(self.net, str) or not self.net:
            raise _failed(self.source, self.name, "route needs a net")
        if (
            not isinstance(self.endpoints, tuple)
            or len(self.endpoints) < 2
            or any(not isinstance(a, Access) for a in self.endpoints)
        ):
            raise _failed(self.source, self.name, "route needs at least two accesses")
        if len({a._identity for a in self.endpoints}) != len(self.endpoints):
            raise _failed(self.source, self.name, "duplicate route endpoint")
        if any(a.net != self.net for a in self.endpoints):
            raise _failed(self.source, self.name, "endpoint net differs from route net")
        if self.corridor is not None and not isinstance(self.corridor, Corridor):
            raise _failed(self.source, self.name, "invalid corridor")
        if self.lane is not None and (
            self.corridor is None
            or not any(self.lane is l for l in self.corridor.lanes)
        ):
            raise _failed(
                self.source, self.name, "lane is foreign or stale in its corridor"
            )


def _connection_name(name: str) -> None:
    if not isinstance(name, str) or not re.fullmatch(r"[A-Za-z_][A-Za-z_0-9]*", name):
        raise _failed(_caller(), "connection", "name must be an identifier")


def access(
    name: str,
    *,
    within: Stack | PassiveStack,
    net: str,
    anchor: Terminal | Taps | PassiveTerminal,
    exit: Literal["left", "right"],
    balance: Literal["none", "local_mate"] = "none",
) -> Access:
    return Access(
        name=name,
        within=within,
        net=net,
        anchor=anchor,
        exit=exit,
        technique="passive_side"
        if isinstance(anchor, PassiveTerminal)
        else "rail_side"
        if isinstance(anchor, Taps)
        else "terminal_track",
        balance=balance,
        source=_caller(),
    )


def corridor(
    name: str,
    *,
    within: Beside,
    between: tuple[Stack | PassiveStack | Beside, Stack | PassiveStack | Beside],
    lanes: tuple[str, ...],
) -> Corridor:
    return Corridor(
        name=name,
        within=within,
        between=between,
        lanes=tuple(Lane(n, source=None) for n in lanes),
        source=_caller(),
    )


def route(
    name: str,
    *,
    net: str,
    endpoints: tuple[Access, ...],
    corridor: Corridor | None = None,
    lane: Lane | None = None,
) -> Route:
    """Omitted corridor/lane choices are completed once, in declaration order."""
    return Route(
        name=name,
        net=net,
        endpoints=endpoints,
        corridor=corridor,
        lane=lane,
        source=_caller(),
    )


@dataclass(frozen=True, kw_only=True, repr=False)
class BodyRegion(_Node):
    """Binding membership of one local well or substrate service region.

    Substrate regions share the chip substrate; they do not isolate bodies.
    Members include every transistor and tap row in this region.
    """

    kind: Literal["well", "substrate"]
    bulk: str
    members: tuple[CellRow, ...]


@dataclass(frozen=True)
class TapCoverage:
    """The taps allowed to serve a transistor row; at least one must reach it."""

    row: Transistors
    taps: tuple[Taps, ...]


def _nodes(
    placement: Stack | PassiveStack | Beside,
) -> tuple[Stack | PassiveStack | Passive | Beside | Group | CellRow, ...]:
    """Deterministic preorder of the explicitly assembled placement graph."""
    if isinstance(placement, Beside):
        return (placement, *(n for child in placement.children for n in _nodes(child)))
    if isinstance(placement, PassiveStack):
        return (placement, *placement.devices)
    found: list[Stack | PassiveStack | Passive | Beside | Group | CellRow] = [placement]

    def visit(rows: Sequence[PartialRow]) -> None:
        for row in rows:
            if isinstance(row, (Taps, Transistors, Group)):
                found.append(row)
            if isinstance(row, Group) and isinstance(row.rows, (tuple, list)):
                visit(row.rows)

    visit(placement.rows)
    return tuple(found)


@dataclass(frozen=True, kw_only=True, repr=False)
class Plan[Placement: Stack | Beside](_Statement):
    """A module placement graph of one stack or translated stack compositions.

    References are checked by object identity within this graph. Logical IDs
    belong to the plan and survive immutable edits; no global registry is used.
    """

    placement: Placement
    regions: tuple[BodyRegion, ...] = ()
    coverage: tuple[TapCoverage, ...] = ()
    accesses: tuple[Access, ...] = ()
    corridors: tuple[Corridor, ...] = ()
    routes: tuple[Route, ...] = ()
    _ids: tuple[tuple[object, int], ...] = field(default=(), compare=False, repr=False)
    _next_id: int = field(default=1, compare=False, repr=False)

    def __post_init__(self) -> None:
        super().__post_init__()
        if not isinstance(self.placement, (Stack, Beside)):
            raise _failed(self.source, "Plan", "placement must be a Stack or Beside")
        if not isinstance(self.regions, tuple) or any(
            not isinstance(r, BodyRegion) for r in self.regions
        ):
            raise _failed(
                self.source, "Plan", "regions must be a tuple of BodyRegion objects"
            )
        if not isinstance(self.coverage, tuple) or any(
            not isinstance(c, TapCoverage) for c in self.coverage
        ):
            raise _failed(
                self.source, "Plan", "coverage must be a tuple of TapCoverage objects"
            )
        if isinstance(self.placement, Stack) and (self.regions or self.coverage):
            raise _failed(
                self.source,
                "Plan",
                "explicit body choices currently require a composition",
            )
        for values, kind in (
            (self.accesses, Access),
            (self.corridors, Corridor),
            (self.routes, Route),
        ):
            if not isinstance(values, tuple) or any(
                not isinstance(v, kind) for v in values
            ):
                raise _failed(
                    self.source, "Plan", f"expected a tuple of {kind.__name__} objects"
                )
        if isinstance(self.placement, Stack) and (
            self.accesses or self.corridors or self.routes
        ):
            raise _failed(
                self.source,
                "Plan",
                "declared connections currently require a composition",
            )
        nodes = self._graph_nodes()
        if len({n._identity for n in nodes}) != len(nodes):
            raise _failed(self.source, "Plan", "a graph node occurs more than once")
        placements = _nodes(self.placement)
        for a in self.accesses:
            if not any(a.within is p for p in placements):
                raise _failed(self.source, a.name, "access stack is foreign or stale")
        for c in self.corridors:
            if not any(c.within is p for p in placements):
                raise _failed(
                    self.source, c.name, "corridor composition is foreign or stale"
                )
        for r in self.routes:
            if any(
                not any(a is declared for declared in self.accesses)
                for a in r.endpoints
            ):
                raise _failed(
                    self.source,
                    r.name,
                    "route endpoint is undeclared, foreign or stale",
                )
            if r.corridor is not None and not any(
                r.corridor is c for c in self.corridors
            ):
                raise _failed(
                    self.source,
                    r.name,
                    "route corridor is undeclared, foreign or stale",
                )
        for label, values in (("route", self.routes), ("corridor", self.corridors)):
            if len({v.name for v in values}) != len(values):
                raise _failed(self.source, "Plan", f"duplicate {label} label")
        if len({(a.within._identity, a.name) for a in self.accesses}) != len(
            self.accesses
        ):
            raise _failed(self.source, "Plan", "duplicate access label in a stack")
        rows = [n for n in nodes if isinstance(n, (Transistors, Taps))]
        for region in self.regions:
            if (
                region.kind not in ("well", "substrate")
                or not isinstance(region.bulk, str)
                or not region.bulk
                or not isinstance(region.members, tuple)
                or not region.members
            ):
                raise _failed(self.source, "Plan", "invalid body region")
            for member in region.members:
                if not isinstance(member, (Taps, Transistors)):
                    raise _failed(
                        self.source,
                        "Plan",
                        "body member must be a transistor or tap row",
                    )
                if not any(member is row for row in rows):
                    raise _failed(
                        self.source, "Plan", "body region has a foreign or stale member"
                    )
        for service in self.coverage:
            if (
                not isinstance(service.row, Transistors)
                or not isinstance(service.taps, tuple)
                or not service.taps
                or any(not isinstance(t, Taps) for t in service.taps)
            ):
                raise _failed(self.source, "Plan", "invalid tap coverage")
            if any(
                not any(ref is row for row in rows)
                for ref in (service.row, *service.taps)
            ):
                raise _failed(
                    self.source, "Plan", "tap coverage has a foreign or stale member"
                )
        assigned = dict(self._ids)
        ids = list(assigned.values())
        if (
            len(assigned) != len(self._ids)
            or len(set(ids)) != len(ids)
            or any(not isinstance(i, int) or not 0 < i < 2**64 for i in ids)
            or not isinstance(self._next_id, int)
            or not max(ids, default=0) < self._next_id < 2**64
        ):
            raise _failed(self.source, "Plan", "invalid or duplicate graph IDs")
        next_id = self._next_id
        for node in nodes:
            if node._identity not in assigned:
                assigned[node._identity] = next_id
                next_id += 1
        if next_id >= 2**64:
            raise _failed(self.source, "Plan", "graph IDs exhausted")
        current = {node._identity for node in nodes}
        object.__setattr__(
            self,
            "_ids",
            tuple((key, i) for key, i in assigned.items() if key in current),
        )
        object.__setattr__(self, "_next_id", next_id)

    def _graph_nodes(self) -> tuple[_Node, ...]:
        return (
            *_nodes(self.placement),
            *self.regions,
            *self.accesses,
            *(n for c in self.corridors for n in (c, *c.lanes)),
            *self.routes,
        )

    def id_of(
        self,
        node: Stack
        | PassiveStack
        | Passive
        | Beside
        | Group
        | CellRow
        | BodyRegion
        | Access
        | Corridor
        | Lane
        | Route,
    ) -> int:
        """The ID of this exact node in this graph version."""
        if not any(candidate is node for candidate in self._graph_nodes()):
            raise _failed(_caller(), "id_of", "reference does not belong to this plan")
        return dict(self._ids)[node._identity]

    def with_placement[Other: Stack | Beside](self, placement: Other) -> Plan[Other]:
        """Replace placement and rewrite internal references by retained lineage.

        Removing a referenced row fails; explicitly edit its region/coverage first.
        External references to replaced objects remain stale.
        """
        current = {n._identity: n for n in _nodes(placement)}

        def member[Member: _Node](old: Member) -> Member:
            new = current.get(old._identity)
            if new is None or type(new) is not type(old):
                raise _failed(
                    _caller(),
                    "with_placement",
                    "a referenced placement or body-region row was removed",
                )
            return cast("Member", new)

        accesses = tuple(
            replace(
                a,
                within=member(a.within),
                anchor=(
                    replace(a.anchor, row=member(a.anchor.row))
                    if isinstance(a.anchor, Terminal)
                    else replace(a.anchor, device=member(a.anchor.device))
                    if isinstance(a.anchor, PassiveTerminal)
                    else member(a.anchor)
                ),
            )
            for a in self.accesses
        )
        corridors = tuple(
            replace(
                c,
                within=member(c.within),
                between=(member(c.between[0]), member(c.between[1])),
            )
            for c in self.corridors
        )
        rebound = self._rewired(accesses=accesses, corridors=corridors)
        return Plan(
            placement=placement,
            regions=tuple(
                replace(r, members=tuple(member(m) for m in r.members))
                for r in self.regions
            ),
            coverage=tuple(
                TapCoverage(member(c.row), tuple(member(t) for t in c.taps))
                for c in self.coverage
            ),
            accesses=accesses,
            corridors=corridors,
            routes=rebound,
            _ids=self._ids,
            _next_id=self._next_id,
            source=self.source,
        )

    def _rewired(
        self, *, accesses: tuple[Access, ...], corridors: tuple[Corridor, ...]
    ) -> tuple[Route, ...]:
        refs = {
            n._identity: n
            for n in (*accesses, *corridors, *(l for c in corridors for l in c.lanes))
        }

        def current[Node: Access | Corridor | Lane](node: Node | None) -> Node | None:
            if node is None:
                return None
            found = refs.get(node._identity)
            if found is None or type(found) is not type(node):
                raise _failed(
                    _caller(),
                    "Plan",
                    "a referenced access, corridor or lane was removed",
                )
            return cast("Node", found)

        return tuple(
            replace(
                r,
                endpoints=tuple(cast("Access", current(a)) for a in r.endpoints),
                corridor=current(r.corridor),
                lane=current(r.lane),
            )
            for r in self.routes
        )

    def with_access(self, old: Access, new: Access) -> Plan[Placement]:
        if (
            not any(a is old for a in self.accesses)
            or new._identity is not old._identity
        ):
            raise _failed(
                _caller(),
                "with_access",
                "edit needs a current access and its retained identity",
            )
        accesses = tuple(new if a is old else a for a in self.accesses)
        return replace(
            self,
            accesses=accesses,
            routes=self._rewired(accesses=accesses, corridors=self.corridors),
        )

    def with_corridor(self, old: Corridor, new: Corridor) -> Plan[Placement]:
        if (
            not any(c is old for c in self.corridors)
            or new._identity is not old._identity
        ):
            raise _failed(
                _caller(),
                "with_corridor",
                "edit needs a current corridor and its retained identity",
            )
        corridors = tuple(new if c is old else c for c in self.corridors)
        return replace(
            self,
            corridors=corridors,
            routes=self._rewired(accesses=self.accesses, corridors=corridors),
        )

    def describe(self) -> str:
        if self.accesses or self.corridors or self.routes:
            return _connection_description(self)
        text = (
            Stack.describe(self.placement)
            if isinstance(self.placement, Stack)
            else Beside.describe(self.placement)
        )
        lines = text.splitlines()
        if not self.regions and not self.coverage:
            return "Plan(\n    placement=" + "\n    ".join(lines) + ",\n)"
        refs: dict[object, str] = {}

        def visit(node: Stack | PassiveStack | Beside, path: str) -> None:
            if isinstance(node, Stack):
                for k, row in enumerate(node.cell_rows()):
                    refs[row._identity] = f"{path}.cell_rows()[{k}]"
            elif isinstance(node, Beside):
                for k, child in enumerate(node.children):
                    visit(child, f"{path}.children[{k}]")

        visit(self.placement, "p")
        regions = [
            f"BodyRegion(kind={r.kind!r}, bulk={r.bulk!r}, members=("
            + ", ".join(refs[m._identity] for m in r.members)
            + ",))"
            for r in self.regions
        ]
        coverage = [
            f"TapCoverage({refs[c.row._identity]}, ("
            + ", ".join(refs[t._identity] for t in c.taps)
            + ",))"
            for c in self.coverage
        ]
        return (
            "(lambda p: Plan(placement=p,\n    regions=("
            + ",\n        ".join(regions)
            + ("," if regions else "")
            + "),\n    coverage=("
            + ",\n        ".join(coverage)
            + ("," if coverage else "")
            + "),\n))("
            + text
            + ")"
        )

    def __repr__(self) -> str:
        return self.describe()


def stack(name: str, *, rows: tuple[Item, ...]) -> Stack:
    """An explicit local placement/routing frame, with rows from top to bottom."""
    return Stack(name=name, rows=rows_of(rows, _frame()), source=_caller())


def _connection_description(plan: Plan) -> str:
    """Executable constructor text, with scoped bindings for shared references."""
    refs: dict[object, str] = {}

    def visit(node: Stack | PassiveStack | Beside, path: str) -> None:
        refs[node._identity] = path
        if isinstance(node, Stack):
            for k, r in enumerate(node.cell_rows()):
                refs[r._identity] = f"{path}.cell_rows()[{k}]"
        elif isinstance(node, PassiveStack):
            for k, d in enumerate(node.devices):
                refs[d._identity] = f"{path}.devices[{k}]"
        else:
            for k, c in enumerate(node.children):
                visit(c, f"{path}.children[{k}]")

    visit(plan.placement, "p")

    def ref(node: _Node) -> str:
        return refs[node._identity]

    def tuple_code(values: Sequence[str]) -> str:
        return "(" + "".join(v + "," for v in values) + ")"

    accesses = []
    for a in plan.accesses:
        t = a.anchor
        anchor = (
            f"{ref(t.row)}.terminal({t.device!r}, {t.pin!r}, segment={t.segment!r})"
            if isinstance(t, Terminal)
            else f"{ref(t.device)}.terminal({t.pin!r})"
            if isinstance(t, PassiveTerminal)
            else ref(t)
        )
        accesses.append(
            f"Access(name={a.name!r}, within={ref(a.within)}, net={a.net!r}, anchor={anchor}, exit={a.exit!r}, technique={a.technique!r}, balance={a.balance!r})"
        )
    corridors = [
        f"corridor({c.name!r}, within={ref(c.within)}, between=({ref(c.between[0])}, {ref(c.between[1])}), lanes={tuple(l.name for l in c.lanes)!r})"
        for c in plan.corridors
    ]
    for i, a in enumerate(plan.accesses):
        refs[a._identity] = f"a[{i}]"
    for i, c in enumerate(plan.corridors):
        refs[c._identity] = f"c[{i}]"
        for j, lane in enumerate(c.lanes):
            refs[lane._identity] = f"c[{i}].lanes[{j}]"
    routes = [
        f"route({r.name!r}, net={r.net!r}, endpoints={tuple_code([ref(a) for a in r.endpoints])}, corridor={ref(r.corridor) if r.corridor else 'None'}, lane={ref(r.lane) if r.lane else 'None'})"
        for r in plan.routes
    ]
    regions = [
        f"BodyRegion(kind={r.kind!r}, bulk={r.bulk!r}, members={tuple_code([ref(m) for m in r.members])})"
        for r in plan.regions
    ]
    coverage = [
        f"TapCoverage({ref(c.row)}, {tuple_code([ref(t) for t in c.taps])})"
        for c in plan.coverage
    ]
    return (
        f"(lambda p: (lambda a, c: Plan(placement=p, regions={tuple_code(regions)}, "
        f"coverage={tuple_code(coverage)}, accesses=a, corridors=c, routes={tuple_code(routes)}))"
        f"({tuple_code(accesses)}, {tuple_code(corridors)}))({plan.placement.describe()})"
    )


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


def tap(net: str, *, name: str = "") -> Taps:
    """A row of taps on `net`, as an item: tap("vdd")."""
    return Taps(net, name=name)


def row(
    names: str, *, sd: Sd | None = None, dummies: int = 0, name: str = ""
) -> Transistors:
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
    return Transistors(left, right, sd=sd, dummies=dummies, name=name, source=source)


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


def group(
    *,
    name: str,
    rows: tuple[Item, ...],
    extent: Extent | None = None,
    columns: Columns = "any",
) -> Group:
    """A group of rows, as an item among the rows: `rows`, items from the
    top down, which it reads as `rows_of` reads a call's (each row string a
    row whose turning is open, its source its line in `rows`), named `name`
    and with what attaches to it: `extent`, "shared" (and so if None), and
    `columns`, "any" or "clear": group(name="pair", columns="clear",
    rows=("M1 | M2",)). A
    name that isn't letters, digits and "_", a choice that isn't one, rows
    that aren't a tuple (as "M1 | M2" where ("M1 | M2",), a tuple of one
    row, was meant), and items that aren't rows, are a PlanError, after
    this call's line or the item's."""
    frame = _frame()
    source = None if frame is None else _call_line(frame)
    given = [f"name={_code(name)}"]
    if extent is not None:
        given.append(f"extent={_code(extent)}")
    if columns != "any":
        given.append(f"columns={_code(columns)}")
    call = f"group({', '.join(given)}, ...)"
    wrong = _name_wrong(name) or _choices_wrong(extent, columns)
    if not wrong and not isinstance(rows, tuple):
        hint = (
            f"; for one row, write rows=({_quote(rows)},)"
            if isinstance(rows, str)
            else ""
        )
        wrong = f"rows is {_a(type(rows).__name__)}{hint}; a group's rows are a tuple"
    if wrong:
        raise _failed(source, call, wrong)
    read = rows_of(rows, frame)
    return Group(name, read, extent=extent or "shared", columns=columns, source=source)


def rows_of(
    items: Sequence[Item], call: FrameType | None = None
) -> tuple[PartialRow, ...]:
    """The rows that `items` state, from the top down, as a partial plan's:
    each row string a row of transistors whose turning is open, each row
    that `tap` or `row` made and each group that `group` made as it was
    made, and each place where a pair crosses that `crossing` made among
    them.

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
        if isinstance(item, (Taps, Transistors, CrossingPlace, Group)):
            rows.append(item)
            continue
        if not isinstance(item, str):
            if isinstance(item, (Stack, Plan)):
                hint = "; draw a stack or plan alone, as layout.rows(core)"
            elif isinstance(item, (tuple, list)):
                hint = "; write * before it to put its rows among the items"
            else:
                hint = ""
            raise PlanError(
                located(
                    where,
                    f"item {k} is {_a(type(item).__name__)}{hint}; an item is a row "
                    'string, such as "M1 | M2", a row that tap(...) or row(...) '
                    "makes, a crossing(...) or a group(...)",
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
    """The items that each call in module `text` holds, as the arguments
    that give them, by the line and column where the call ends, which no
    two calls share; none if `text` isn't Python. A call's items are its
    positional arguments, or without those, the elements of the tuple
    written out as its `rows=`, as `group(...)` holds them; a `rows=` that
    isn't a tuple written out gives them as a `*` of it would. (Python
    moves the start of a method call's instruction to the method's name
    where that is on a later line than the call's start, so the end is
    what finds it.)"""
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
            arguments: tuple[ast.expr, ...] = tuple(node.args)
            rows = [k.value for k in node.keywords if k.arg == "rows"]
            if rows:
                value = rows[0]
                arguments = (
                    tuple(value.elts)
                    if isinstance(value, ast.Tuple)
                    else (ast.Starred(value=value, ctx=ast.Load()),)
                )
            calls[(node.end_lineno, node.end_col_offset)] = arguments
    return calls


# --- The proto ------------------------------------------------------------

_P = plan_pb2.Stack
_SDS: Mapping[Sd, plan_pb2.Stack.Sd] = {"up": _P.SD_UP, "down": _P.SD_DOWN}
_PARTS: Mapping[Part, plan_pb2.Stack.Part] = {
    "": _P.WHOLE,
    "L": _P.LEFT,
    "R": _P.RIGHT,
    "X": _P.ACROSS,
}
_STYLES: Mapping[Style, plan_pb2.Stack.Crossing.Style] = {
    "four_tracks": _P.Crossing.FOUR_TRACKS,
    "two_tracks": _P.Crossing.TWO_TRACKS,
}
_PINS: Mapping[Pins, plan_pb2.Stack.Crossing.Pins] = {
    "one": _P.Crossing.ONE,
    "both": _P.Crossing.BOTH,
}
_REACHES: Mapping[Reach, plan_pb2.Stack.Port.Reach] = {
    "full": _P.Port.FULL,
    "top": _P.Port.TOP,
    "bottom": _P.Port.BOTTOM,
}
_EXTENTS: Mapping[Extent, plan_pb2.Stack.Group.Extent] = {
    "shared": _P.Group.SHARED,
}
_COLUMNS: Mapping[Columns, plan_pb2.Stack.Group.Columns] = {
    "any": _P.Group.ANY,
    "clear": _P.Group.CLEAR,
}

# A choice of the plan's, and the enum value that stores it.
_Choice = TypeVar("_Choice", bound=str)
_Value = TypeVar("_Value", bound=int)


def _stack_to_proto(plan: Stack) -> plan_pb2.Stack:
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


def _stack_from_proto(message: plan_pb2.Stack) -> Stack:
    """The plan that `message` holds, with no sources. A PlanError for an
    unspecified or unknown choice and for a row without a kind, which have
    no Python form, and for a field that plan.proto doesn't have, such as
    one of a later plan.proto's in a binary message, which the plan would
    lose."""
    try:
        return _plan(message)
    except _Wrong as wrong:
        raise _failed(_caller(), "from_proto(message)", wrong) from None


def _stored_nodes(
    placement: plan_pb2.Stack,
) -> tuple[plan_pb2.Stack | plan_pb2.Stack.Row, ...]:
    found: list[plan_pb2.Stack | plan_pb2.Stack.Row] = [placement]

    def visit(rows: Sequence[plan_pb2.Stack.Row]) -> None:
        for row in rows:
            found.append(row)
            if row.WhichOneof("kind") == "group":
                visit(row.group.rows)

    visit(placement.rows)
    return tuple(found)


def _placement_message(
    placement: Stack | PassiveStack | Beside, plan: Plan
) -> plan_pb2.Stack | plan_pb2.PassiveStack | plan_pb2.Beside:
    if isinstance(placement, Stack):
        return _stack_to_proto(placement)
    if isinstance(placement, PassiveStack):
        passive_message = plan_pb2.PassiveStack(name=placement.name)
        for d in placement.devices:
            passive_message.devices.add(
                name=d.name,
                kind=plan_pb2.Passive.RESISTOR
                if d.kind == "resistor"
                else plan_pb2.Passive.CAPACITOR,
                flipped=d.flipped,
                contacts=plan_pb2.Access.LEFT
                if d.contacts == "left"
                else plan_pb2.Access.RIGHT,
            )
        for a, b in placement.joins:
            j = passive_message.joins.add()
            for terminal, saved in ((a, j.upper), (b, j.lower)):
                saved.device = plan.id_of(terminal.device)
                saved.pin = terminal.pin
        return passive_message
    message = plan_pb2.Beside(
        name=placement.name,
        min_gap_nm=placement.min_gap,
        align=(
            plan_pb2.Beside.BOTTOM
            if placement.align == "bottom"
            else plan_pb2.Beside.TOP
        ),
    )
    for child in placement.children:
        stored = _placement_message(child, plan)
        target = message.children.add()
        if isinstance(stored, plan_pb2.Stack):
            target.stack.CopyFrom(stored)
        elif isinstance(stored, plan_pb2.PassiveStack):
            target.passives.CopyFrom(stored)
        else:
            target.beside.CopyFrom(stored)
    return message


def _placement_nodes(
    message: plan_pb2.Stack | plan_pb2.PassiveStack | plan_pb2.Beside,
) -> tuple[
    plan_pb2.Stack
    | plan_pb2.PassiveStack
    | plan_pb2.Passive
    | plan_pb2.Beside
    | plan_pb2.Stack.Row,
    ...,
]:
    if isinstance(message, plan_pb2.Stack):
        return _stored_nodes(message)
    if isinstance(message, plan_pb2.PassiveStack):
        return (message, *message.devices)
    found: list[
        plan_pb2.Stack
        | plan_pb2.PassiveStack
        | plan_pb2.Passive
        | plan_pb2.Beside
        | plan_pb2.Stack.Row
    ] = [message]
    for child in message.children:
        kind = child.WhichOneof("kind")
        if kind is None:
            raise _Wrong("composition child has no placement")
        found.extend(
            _placement_nodes(
                child.stack
                if kind == "stack"
                else child.passives
                if kind == "passives"
                else child.beside
            )
        )
    return tuple(found)


def _placement_read(
    message: plan_pb2.Stack | plan_pb2.PassiveStack | plan_pb2.Beside,
) -> Stack | PassiveStack | Beside:
    if isinstance(message, plan_pb2.Stack):
        return _plan(message)
    if isinstance(message, plan_pb2.PassiveStack):
        _known(message, f"passive stack {message.name!r}")
        devices: list[Passive] = []
        for saved in message.devices:
            _known(saved, f"passive {saved.name!r}")
            devices.append(
                Passive(
                    name=saved.name,
                    kind=_from_enum(
                        plan_pb2.Passive.Kind.DESCRIPTOR,
                        {
                            "resistor": plan_pb2.Passive.RESISTOR,
                            "capacitor": plan_pb2.Passive.CAPACITOR,
                        },
                        saved.kind,
                        "passive kind",
                    ),
                    flipped=saved.flipped,
                    contacts=_from_enum(
                        plan_pb2.Access.Side.DESCRIPTOR,
                        {"left": plan_pb2.Access.LEFT, "right": plan_pb2.Access.RIGHT},
                        saved.contacts,
                        "passive contacts",
                    ),
                    source=None,
                )
            )
        by_id = {saved.id: d for d, saved in zip(devices, message.devices, strict=True)}

        def terminal(saved: plan_pb2.PassiveTerminal) -> PassiveTerminal:
            _known(saved, "passive join terminal")
            d = by_id.get(saved.device)
            if d is None:
                raise _Wrong("passive join refers to a foreign device")
            return d.terminal(cast('Literal["a", "b", "body"]', saved.pin))

        joins = []
        for j in message.joins:
            _known(j, "passive join")
            joins.append((terminal(j.upper), terminal(j.lower)))
        return PassiveStack(
            name=message.name, devices=tuple(devices), joins=tuple(joins), source=None
        )
    _known(message, f"composition {message.name!r}")
    choices: Mapping[Literal["bottom", "top"], int] = {
        "bottom": plan_pb2.Beside.BOTTOM,
        "top": plan_pb2.Beside.TOP,
    }
    align = _from_enum(
        plan_pb2.Beside.Alignment.DESCRIPTOR, choices, message.align, "alignment"
    )
    children: list[Stack | PassiveStack | Beside] = []
    for k, child in enumerate(message.children):
        _known(child, f"composition {message.name!r} children[{k}]")
        kind = child.WhichOneof("kind")
        if kind is None:
            raise _Wrong("composition child has no placement")
        children.append(
            _placement_read(
                child.stack
                if kind == "stack"
                else child.passives
                if kind == "passives"
                else child.beside
            )
        )
    return Beside(
        name=message.name,
        align=align,
        min_gap=message.min_gap_nm,
        children=tuple(children),
        source=None,
    )


def to_proto(plan: Plan) -> plan_pb2.Plan:
    """Store the placement graph with deterministic plan-local IDs."""
    if not isinstance(plan, Plan):
        raise _failed(_caller(), "to_proto", "expected Plan with an explicit placement")
    placement = _placement_message(plan.placement, plan)
    for node, message in zip(
        _nodes(plan.placement), _placement_nodes(placement), strict=True
    ):
        message.id = plan.id_of(node)
    result = plan_pb2.Plan(next_id=plan._next_id)
    if isinstance(placement, plan_pb2.Stack):
        result.placement.CopyFrom(placement)
    elif isinstance(placement, plan_pb2.Beside):
        result.beside.CopyFrom(placement)
    for region in plan.regions:
        result.regions.add(
            id=plan.id_of(region),
            kind=plan_pb2.BodyRegion.WELL
            if region.kind == "well"
            else plan_pb2.BodyRegion.SUBSTRATE,
            bulk=region.bulk,
            members=[plan.id_of(m) for m in region.members],
        )
    for coverage in plan.coverage:
        result.coverage.add(
            row=plan.id_of(coverage.row), taps=[plan.id_of(t) for t in coverage.taps]
        )
    for a in plan.accesses:
        saved = result.accesses.add(
            id=plan.id_of(a),
            name=a.name,
            within=plan.id_of(a.within),
            net=a.net,
            exit=plan_pb2.Access.LEFT if a.exit == "left" else plan_pb2.Access.RIGHT,
            technique={
                "terminal_track": plan_pb2.Access.TERMINAL_TRACK,
                "rail_side": plan_pb2.Access.RAIL_SIDE,
                "passive_side": plan_pb2.Access.PASSIVE_SIDE,
            }[a.technique],
            balance=plan_pb2.Access.NONE
            if a.balance == "none"
            else plan_pb2.Access.LOCAL_MATE,
        )
        if isinstance(a.anchor, Terminal):
            saved.terminal.row = plan.id_of(a.anchor.row)
            saved.terminal.device = a.anchor.device
            saved.terminal.pin = a.anchor.pin
            saved.terminal.segment = {
                "whole": _P.WHOLE,
                "left": _P.LEFT,
                "right": _P.RIGHT,
            }[a.anchor.segment]
        elif isinstance(a.anchor, PassiveTerminal):
            saved.passive.device = plan.id_of(a.anchor.device)
            saved.passive.pin = a.anchor.pin
        else:
            saved.tap = plan.id_of(a.anchor)
    for c in plan.corridors:
        saved = result.corridors.add(
            id=plan.id_of(c),
            name=c.name,
            within=plan.id_of(c.within),
            left=plan.id_of(c.between[0]),
            right=plan.id_of(c.between[1]),
        )
        for lane in c.lanes:
            saved.lanes.add(id=plan.id_of(lane), name=lane.name)
    for r in plan.routes:
        if r.corridor is None or r.lane is None:
            raise _failed(
                _caller(),
                r.name,
                "complete the route's corridor and lane before storage",
            )
        result.routes.add(
            id=plan.id_of(r),
            name=r.name,
            net=r.net,
            endpoints=[plan.id_of(a) for a in r.endpoints],
            corridor=plan.id_of(r.corridor),
            lane=plan.id_of(r.lane),
        )
    return result


def from_proto(message: plan_pb2.Plan) -> Plan:
    """Load one graph, rejecting missing/duplicate IDs and unknown fields."""
    if not isinstance(message, plan_pb2.Plan):
        raise _failed(_caller(), "from_proto", "expected ledare.Plan")
    try:
        _known(message, "the plan")
        kind = message.WhichOneof("root")
        if kind is None:
            raise _Wrong("the plan has no placement")
        stored = message.placement if kind == "placement" else message.beside
        placement = _placement_read(stored)
        if not isinstance(placement, (Stack, Beside)):
            raise _Wrong("the plan root must be a stack or composition")
        pairs = list(zip(_nodes(placement), _placement_nodes(stored), strict=True))
        ids = [(node._identity, saved.id) for node, saved in pairs]
        by_id: dict[int, _Node] = {saved.id: node for node, saved in pairs}

        def member[Member: _Node](value: int, expected: type[Member]) -> Member:
            node = by_id.get(value)
            if not isinstance(node, expected):
                raise _Wrong(f"reference {value} does not name a {expected.__name__}")
            return node

        regions = []
        for k, saved in enumerate(message.regions):
            _known(saved, f"regions[{k}]")
            region = BodyRegion(
                kind=_from_enum(
                    plan_pb2.BodyRegion.Kind.DESCRIPTOR,
                    {
                        "well": plan_pb2.BodyRegion.WELL,
                        "substrate": plan_pb2.BodyRegion.SUBSTRATE,
                    },
                    saved.kind,
                    "body kind",
                ),
                bulk=saved.bulk,
                members=tuple(
                    member(i, Transistors)
                    if isinstance(by_id.get(i), Transistors)
                    else member(i, Taps)
                    for i in saved.members
                ),
                source=None,
            )
            regions.append(region)
            ids.append((region._identity, saved.id))
        coverage = []
        for k, saved in enumerate(message.coverage):
            _known(saved, f"coverage[{k}]")
            coverage.append(
                TapCoverage(
                    member(saved.row, Transistors),
                    tuple(member(i, Taps) for i in saved.taps),
                )
            )
        accesses = []
        for saved in message.accesses:
            _known(saved, f"access {saved.name}")
            if saved.WhichOneof("anchor") == "terminal":
                t = saved.terminal
                _known(t, f"access {saved.name} terminal")
                anchor: Terminal | Taps | PassiveTerminal = member(
                    t.row, Transistors
                ).terminal(
                    t.device,
                    cast('Literal["g", "d", "s", "b"]', t.pin),
                    segment=_from_enum(
                        _P.Part.DESCRIPTOR,
                        {"whole": _P.WHOLE, "left": _P.LEFT, "right": _P.RIGHT},
                        t.segment,
                        "terminal segment",
                    ),
                )
            elif saved.WhichOneof("anchor") == "tap":
                anchor = member(saved.tap, Taps)
            elif saved.WhichOneof("anchor") == "passive":
                _known(saved.passive, f"access {saved.name} passive terminal")
                anchor = member(saved.passive.device, Passive).terminal(
                    cast('Literal["a", "b", "body"]', saved.passive.pin)
                )
            else:
                raise _Wrong("access has no anchor")
            a = Access(
                name=saved.name,
                within=member(saved.within, PassiveStack)
                if isinstance(by_id.get(saved.within), PassiveStack)
                else member(saved.within, Stack),
                net=saved.net,
                anchor=anchor,
                exit=_from_enum(
                    plan_pb2.Access.Side.DESCRIPTOR,
                    {"left": plan_pb2.Access.LEFT, "right": plan_pb2.Access.RIGHT},
                    saved.exit,
                    "exit",
                ),
                technique=_from_enum(
                    plan_pb2.Access.Technique.DESCRIPTOR,
                    {
                        "terminal_track": plan_pb2.Access.TERMINAL_TRACK,
                        "rail_side": plan_pb2.Access.RAIL_SIDE,
                        "passive_side": plan_pb2.Access.PASSIVE_SIDE,
                    },
                    saved.technique,
                    "access technique",
                ),
                balance=_from_enum(
                    plan_pb2.Access.Balance.DESCRIPTOR,
                    {
                        "none": plan_pb2.Access.NONE,
                        "local_mate": plan_pb2.Access.LOCAL_MATE,
                    },
                    saved.balance,
                    "access balance",
                ),
                source=None,
            )
            accesses.append(a)
            ids.append((a._identity, saved.id))
            by_id[saved.id] = a
        corridors = []
        for saved in message.corridors:
            _known(saved, f"corridor {saved.name}")
            lanes = []
            for stored_lane in saved.lanes:
                _known(stored_lane, f"corridor {saved.name} lane {stored_lane.name}")
                lane = Lane(stored_lane.name, source=None)
                lanes.append(lane)
                ids.append((lane._identity, stored_lane.id))
                by_id[stored_lane.id] = lane
            left = (
                member(saved.left, Stack)
                if isinstance(by_id.get(saved.left), Stack)
                else member(saved.left, PassiveStack)
                if isinstance(by_id.get(saved.left), PassiveStack)
                else member(saved.left, Beside)
            )
            right = (
                member(saved.right, Stack)
                if isinstance(by_id.get(saved.right), Stack)
                else member(saved.right, PassiveStack)
                if isinstance(by_id.get(saved.right), PassiveStack)
                else member(saved.right, Beside)
            )
            c = Corridor(
                name=saved.name,
                within=member(saved.within, Beside),
                between=(left, right),
                lanes=tuple(lanes),
                source=None,
            )
            corridors.append(c)
            ids.append((c._identity, saved.id))
            by_id[saved.id] = c
        routes = []
        for saved in message.routes:
            _known(saved, f"route {saved.name}")
            r = Route(
                name=saved.name,
                net=saved.net,
                endpoints=tuple(member(i, Access) for i in saved.endpoints),
                corridor=member(saved.corridor, Corridor),
                lane=member(saved.lane, Lane),
                source=None,
            )
            routes.append(r)
            ids.append((r._identity, saved.id))
        return Plan(
            placement=placement,
            regions=tuple(regions),
            coverage=tuple(coverage),
            accesses=tuple(accesses),
            corridors=tuple(corridors),
            routes=tuple(routes),
            _ids=tuple(ids),
            _next_id=message.next_id,
            source=None,
        )
    except _Wrong as wrong:
        raise _failed(_caller(), "from_proto(message)", wrong) from None


def style_from_proto(value: int) -> Style:
    """A block parameter's `Stack.Crossing.Style` (an int at run time) as
    the plan's choice."""
    try:
        return _from_enum(_P.Crossing.Style.DESCRIPTOR, _STYLES, value, "style")
    except _Wrong as wrong:
        raise _failed(_caller(), _call("style_from_proto", value), wrong) from None


def pins_from_proto(value: int) -> Pins:
    """A block parameter's `Stack.Crossing.Pins` (an int at run time) as
    the plan's choice."""
    try:
        return _from_enum(_P.Crossing.Pins.DESCRIPTOR, _PINS, value, "choice of pins")
    except _Wrong as wrong:
        raise _failed(_caller(), _call("pins_from_proto", value), wrong) from None


def reach_from_proto(value: int) -> Reach:
    """A block parameter's `Stack.Port.Reach` (an int at run time) as the
    plan's choice."""
    try:
        return _from_enum(_P.Port.Reach.DESCRIPTOR, _REACHES, value, "reach")
    except _Wrong as wrong:
        raise _failed(_caller(), _call("reach_from_proto", value), wrong) from None


def alignment_from_proto(value: int) -> Literal["bottom", "top"]:
    """A block parameter's Beside.Alignment as the Python placement choice."""
    choices: Mapping[Literal["bottom", "top"], int] = {
        "bottom": plan_pb2.Beside.BOTTOM,
        "top": plan_pb2.Beside.TOP,
    }
    try:
        return _from_enum(
            plan_pb2.Beside.Alignment.DESCRIPTOR, choices, value, "alignment"
        )
    except _Wrong as wrong:
        raise _failed(_caller(), _call("alignment_from_proto", value), wrong) from None


def columns_from_proto(value: int) -> Columns:
    """A block parameter's `Stack.Group.Columns` (an int at run time) as
    the plan's choice."""
    try:
        return _from_enum(_P.Group.Columns.DESCRIPTOR, _COLUMNS, value, "columns")
    except _Wrong as wrong:
        raise _failed(_caller(), _call("columns_from_proto", value), wrong) from None


def _message(plan: Stack) -> plan_pb2.Stack:
    message = _P(name=plan.name)
    for shield in plan.shields:
        message.shields.add(net=shield.net, by=shield.by)
    for spacing in plan.spacings:
        message.spacings.add(a=spacing.a, b=spacing.b, pitches=spacing.pitches)
    for k, row in enumerate(plan.rows):
        message.rows.append(_row_message(row, f"rows[{k}]"))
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


def _row_message(row: PartialRow, path: str) -> plan_pb2.Stack.Row:
    """The message of `row`, the statement at `path`."""
    if isinstance(row, Taps):
        return _P.Row(tap=row.net, name=row.name)
    if isinstance(row, CrossingPlace):
        raise _Wrong(
            f"{path}, {row!r}, is a crossing's place, which only a partial "
            "plan has, and the proto can't hold, as a stored plan is complete; "
            "complete the plan first, as layout.plan does, which makes it "
            "a Crossing with its channel"
        )
    if isinstance(row, Group):
        if not isinstance(row.rows, tuple):
            raise _Wrong(
                f"{path}.rows is {_a(type(row.rows).__name__)}; a group's rows are "
                "a tuple"
            )
        group = _P.Group(
            name=row.name,
            extent=_to_enum(_EXTENTS, row.extent, f"{path}.extent"),
            columns=_to_enum(_COLUMNS, row.columns, f"{path}.columns"),
        )
        for k, inner in enumerate(row.rows):
            group.rows.append(_row_message(inner, f"{path}.rows[{k}]"))
        return _P.Row(group=group)
    if row.right == ():
        raise _Wrong(
            f"{path}, {row!r}, is mirrored with an empty right side, which "
            "the proto can't hold, as an empty right side reads as a row that "
            "isn't mirrored; give the row right=None, or as many devices on "
            "the right as on the left"
        )
    if row.sd is None:
        raise _Wrong(
            f"{path}, {row!r}, has its turning open, which the proto can't "
            "hold, as a stored plan is complete; complete the plan first, as "
            "layout.plan does"
        )
    if not _whole(row.dummies) or row.dummies >= 2**32:
        raise _Wrong(
            f"{path}.dummies is {_code(row.dummies)}; a row's dummies are a "
            "whole number from 0, the dummy fingers at each of its ends"
        )
    transistors = _P.Transistors(
        left=row.left,
        right=row.right or (),
        sd=_to_enum(_SDS, row.sd, f"{path}.sd"),
        dummies=row.dummies,
    )
    return _P.Row(transistors=transistors, name=row.name)


def _segment(s: Seg, where: str) -> plan_pb2.Stack.Segment:
    return _P.Segment(net=s.net, part=_to_enum(_PARTS, s.part, f"{where}.part"))


def _to_enum(values: Mapping[_Choice, _Value], choice: _Choice, where: str) -> _Value:
    if choice not in values:
        raise _Wrong(
            f"{where} is {_quote(choice)}; {_choices([_quote(v) for v in values])}"
        )
    return values[choice]


def _plan(message: plan_pb2.Stack) -> Stack:
    _known(message, "the plan")
    shields = []
    for k, shield in enumerate(message.shields):
        _known(shield, f"shields[{k}]")
        shields.append(Shield(shield.net, by=shield.by, source=None))
    spacings = []
    for k, spacing in enumerate(message.spacings):
        _known(spacing, f"spacings[{k}]")
        spacings.append(
            Spacing(
                tuple(spacing.a), tuple(spacing.b), pitches=spacing.pitches, source=None
            )
        )
    rows = [_row_from(row, f"rows[{k}]") for k, row in enumerate(message.rows)]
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
    return Stack(
        name=message.name,
        rows=tuple(rows),
        twins=tuple(twins),
        crossings=tuple(crossings),
        ports=tuple(ports),
        columns=columns,
        channels=tuple(channels),
        shields=tuple(shields),
        spacings=tuple(spacings),
        source=None,
    )


def _row_from(row: plan_pb2.Stack.Row, path: str) -> Row:
    """The statement that message `row`, at `path`, holds."""
    _known(row, path)
    kind = row.WhichOneof("kind")
    if kind == "tap":
        return Taps(row.tap, name=row.name, source=None)
    if kind == "transistors":
        t = row.transistors
        _known(t, f"{path}.transistors")
        sd = _choice(_P.Sd.DESCRIPTOR, _SDS, t.sd, f"{path}.transistors.sd")
        right = tuple(t.right) if t.right else None
        return Transistors(
            tuple(t.left), right, sd=sd, dummies=t.dummies, name=row.name, source=None
        )
    if kind == "group":
        if row.name:
            raise _Wrong(f"{path}: a group's label belongs to group.name")
        g = row.group
        where = f"{path}.group"
        _known(g, where)
        extent = _choice(
            _P.Group.Extent.DESCRIPTOR, _EXTENTS, g.extent, f"{where}.extent"
        )
        columns = _choice(
            _P.Group.Columns.DESCRIPTOR, _COLUMNS, g.columns, f"{where}.columns"
        )
        held = tuple(
            _row_from(inner, f"{where}.rows[{k}]") for k, inner in enumerate(g.rows)
        )
        return Group(g.name, held, extent=extent, columns=columns, source=None)
    raise _Wrong(f"{path} has no kind; a row is a tap, transistors or a group")


def _seg(segment: plan_pb2.Stack.Segment, where: str) -> Seg:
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


def _frame() -> FrameType | None:
    """The innermost frame from outside the rows package; None if there is
    none. Skips this module's helpers and the `__init__` that `dataclasses`
    generates, whose file is "<string>" but whose globals are this
    module's."""
    frame = inspect.currentframe()
    while frame is not None:
        module = str(frame.f_globals.get("__name__", ""))
        if module != _PACKAGE and not module.startswith(_PACKAGE + "."):
            return frame
        frame = frame.f_back
    return None


def _caller() -> Source:
    """The file and line of the innermost call from outside the rows
    package, e.g. "ota_layout.py:31"; None if there is none (see
    `_frame`)."""
    frame = _frame()
    if frame is None:
        return None
    return f"{os.path.basename(frame.f_code.co_filename)}:{frame.f_lineno}"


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


def _call(name: str, /, *args: object, **keywords: object) -> str:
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
    draw doesn't have among its rows, as its item: crossing("inp"); and a
    group by its name: group(name="pair", ...)."""
    if isinstance(row, Taps):
        return tap_item(row.net)
    if isinstance(row, CrossingPlace):
        return repr(row)
    if isinstance(row, Group):
        return f"group(name={_code(row.name)}, ...)"
    return _quote(_row_text(row))


def _between(rows: Sequence[CellRow], k: int) -> str:
    """Where channel k is: the cell's rows it is between."""
    if not rows or k > len(rows):
        return "beyond the rows"
    if k == 0:
        return f"above {pictured(rows[0])}"
    if k == len(rows):
        return f"below {pictured(rows[-1])}"
    return f"between {pictured(rows[k - 1])} and {pictured(rows[k])}"


def _within(groups: Sequence[Grouped], k: int) -> str:
    """ ", in pair", if channel k is between two of the cell's rows of a
    group, the innermost such group, pair; "" if it isn't."""
    inside = [g for g in groups if g.first < k <= g.last]
    return f", in {inside[-1].group.name}" if inside else ""


def channel_name(plan: Stack, k: int) -> str:
    """Channel k of `plan`, as a message names it, by the cell's rows:
    "channels[3] (below "M1 | M2")", and the group it is in, if both its
    rows are in one: "channels[4] (below "M1 | M2", in pair)"."""
    cells, groups = _walk(plan.rows)
    rows = [row for _, row in cells]
    if not rows or k > len(rows):
        where = "beyond the rows"
    elif k == 0:
        where = f"above {pictured(rows[0])}"
    else:
        where = f"below {pictured(rows[k - 1])}"
    return f"channels[{k}] ({where}{_within(groups, k)})"


def _cell_name(path: str, k: int) -> str:
    """The cell's row `k`, at `path` among the plan's rows, as messages
    name it: its path, and the cell's row where they differ,
    "rows[2].rows[1] (the cell's row 3)"."""
    return path if path == f"rows[{k}]" else f"{path} (the cell's row {k})"


def _indices(path: str) -> list[int]:
    """The indices of a path among a plan's rows: [2, 1] for
    "rows[2].rows[1]"."""
    return [int(k) for k in re.findall(r"\[(\d+)\]", path)]


def _changed(
    rows: tuple[PartialRow, ...],
    at: Sequence[int],
    change: Callable[[tuple[PartialRow, ...]], tuple[PartialRow, ...]],
) -> tuple[PartialRow, ...]:
    """A plan's `rows` with the list of rows that indices `at` lead to (the
    plan's own for [], group rows[2]'s for [2]) changed by `change`, each
    group on the way with its new rows and its own source."""

    def changed(
        items: tuple[PartialRow, ...], at: Sequence[int]
    ) -> tuple[PartialRow, ...]:
        if not at:
            return change(items)
        k = at[0]
        inner = items[k]
        assert isinstance(inner, Group), f"{inner!r} holds no rows"
        new = replace(inner, rows=changed(inner.rows, at[1:]))
        return items[:k] + (new,) + items[k + 1 :]

    return changed(rows, at)


def _put(
    rows: tuple[PartialRow, ...], path: str, new: PartialRow
) -> tuple[PartialRow, ...]:
    """A plan's `rows` with `new` in place of the statement at `path`."""
    at = _indices(path)
    k = at[-1]
    return _changed(rows, at[:-1], lambda items: items[:k] + (new,) + items[k + 1 :])


def _at(rows: Sequence[PartialRow], at: Sequence[int]) -> PartialRow | None:
    """The statement that indices `at` lead to among `rows`, None if they
    lead to none."""
    found: PartialRow | None = None
    items: Sequence[object] = rows
    for k in at:
        if not isinstance(items, (tuple, list)) or k >= len(items):
            return None
        item = items[k]
        if not isinstance(item, (Taps, Transistors, CrossingPlace, Group)):
            return None
        found = item
        items = item.rows if isinstance(item, Group) else ()
    return found


def _name_wrong(name: object) -> str:
    """What is wrong with a group's `name`; "" if nothing is."""
    if isinstance(name, str) and _NAME.fullmatch(name):
        return ""
    return f'name is {_code(name)}; a group\'s name is letters, digits and "_"'


def _choices_wrong(extent: object, columns: object) -> str:
    """What is wrong with a group's `extent` and `columns`, each None if not
    given; "" if nothing is."""
    for name, value, choices in (
        ("extent", extent, get_args(Extent)),
        ("columns", columns, get_args(Columns)),
    ):
        if value is not None and value not in choices:
            return f"{name} is {_code(value)}; {_choices([_quote(c) for c in choices])}"
    return ""


def _group_made(g: Group) -> bool:
    """Whether `group(...)` makes `g`: a name of letters, digits and "_",
    choices of the plan's, and rows that are a tuple of rows and places."""
    return (
        not _name_wrong(g.name)
        and not _choices_wrong(g.extent, g.columns)
        and isinstance(g.rows, tuple)
        and len(g.rows) > 0
        and all(
            isinstance(r, (Taps, Transistors, CrossingPlace, Group)) for r in g.rows
        )
    )


def _group_parts(g: Group) -> tuple[str, list[str]]:
    """The call that makes group `g`: its function and arguments, the rows
    last of the item's and second of the constructor's. `group(name=...,
    rows=(...))`, with `columns=` where it isn't "any", where the item
    makes it (its extent is then the item's, so it isn't given); and
    otherwise `Group(name, rows, extent=..., columns=...)`."""
    rows = (
        _tuple([repr(r) for r in g.rows])
        if isinstance(g.rows, tuple)
        else _code(g.rows)
    )
    if _group_made(g):
        arguments = [f"name={_quote(g.name)}"]
        if g.columns != "any":
            arguments.append(f"columns={_quote(g.columns)}")
        return "group", [*arguments, f"rows={rows}"]
    return "Group", [
        _code(g.name),
        rows,
        f"extent={_code(g.extent)}",
        f"columns={_code(g.columns)}",
    ]


def _listing(
    rows: Sequence[PartialRow], prefix: str, cells: Mapping[str, int]
) -> list[str]:
    """`rows`, at `prefix` among a plan's rows, as `describe` lists them, a
    line each and a group over several, without their indentation: each
    with its path and the cell's row where they differ (`cells`, the
    cell's row of each path that is one)."""
    lines: list[str] = []
    for k, row in enumerate(rows):
        path = f"{prefix}rows[{k}]"
        if not isinstance(row, Group):
            comment = _cell_name(path, cells[path]) if path in cells else path
            lines.append(f"{row!r},  # {comment}")
            continue
        head, arguments = _group_parts(row)
        lines.append(f"{head}(  # {path}")
        held = row.rows
        rows_at = len(arguments) - 1 if head == "group" else 1
        for j, argument in enumerate(arguments):
            if j != rows_at or not isinstance(held, (tuple, list)):
                lines.append(f"    {argument},")
                continue
            key = "rows=" if head == "group" else ""
            opening, closing = ("(", ")") if isinstance(held, tuple) else ("[", "]")
            lines.append(f"    {key}{opening}")
            lines += [f"        {line}" for line in _listing(held, f"{path}.", cells)]
            lines.append(f"    {closing},")
        lines.append("),")
    return lines


_PATH = re.compile(
    r"(twins|crossings|ports|columns|channels|shields|spacings)\[(\d+)\]"
)
# A path among a plan's rows: "rows[2]", "rows[2].rows[1]".
_ROWS_PATH = re.compile(r"rows\[\d+\](?:\.rows\[\d+\])*")
# A path's row among a plan's top-level rows, which it starts with.
_ROW = re.compile(r"^rows\[(\d+)\]")


def _rendered(plan: Stack, problem: Problem) -> str:
    """`problem` as a line of a PlanError's message."""
    source, statement = _statement(plan, problem.path)
    text = f"{statement}: {problem.wrong}"
    if problem.valid:
        text += f"; {problem.valid}"
    return located(source, text)


def _statement(plan: Stack, path: str) -> tuple[Source, str]:
    """The statement at `path` as a message names it, and its source: a
    row by its statement, after its path and the cell's row where they
    differ ("rows[2].rows[1] (the cell's row 3): ..."), and a group by its
    name, after its path if it is in another group."""
    if not path:
        return plan.source, "Stack(...)"
    if _ROWS_PATH.fullmatch(path):
        found = _at(plan.rows, _indices(path))
        if found is None:
            return None, path
        if isinstance(found, Group):
            named = pictured(found)
            return found.source, named if path.count("[") == 1 else f"{path}: {named}"
        cells, _ = _walk(plan.rows)
        k = next((k for k, (p, _) in enumerate(cells) if p == path), None)
        if path == f"rows[{k}]" or (k is None and path.count("[") == 1):
            return found.source, repr(found)
        where = path if k is None else _cell_name(path, k)
        return found.source, f"{where}: {found!r}"
    match = _PATH.fullmatch(path)
    if match is None:
        return None, path
    name, k = match[1], int(match[2])
    if name == "twins" and k < len(plan.twins):
        return plan.twins[k].source, repr(plan.twins[k])
    if name == "crossings" and k < len(plan.crossings):
        return plan.crossings[k].source, repr(plan.crossings[k])
    if name == "ports" and k < len(plan.ports):
        return plan.ports[k].source, repr(plan.ports[k])
    if name == "shields" and k < len(plan.shields):
        return plan.shields[k].source, repr(plan.shields[k])
    if name == "spacings" and k < len(plan.spacings):
        return plan.spacings[k].source, repr(plan.spacings[k])
    if name == "columns" and k < len(plan.columns):
        return None, f"{path} {plan.columns[k]}"
    if name == "channels" and k < len(plan.channels):
        return plan.channels[k].source, channel_name(plan, k)
    return None, path
