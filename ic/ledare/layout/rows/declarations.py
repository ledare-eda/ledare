"""Rows of transistors and of taps as a layout declares them for native
placement (`Layout.place_rows`, `Layout.place_frames`): `row` and `tap`
make them (`Transistors`, `Taps`), and the errors of rows that can't be
placed (`RowsError`, and `DeclarationError` for a declaration that is
wrong).

Each declaration records the line that made it (its `source`), for
messages to name; it is excluded from equality.
`DeclarationError.invalid_native` renders the problems that `checking`
finds in the rows (`Problem`), each after its row's source and
declaration, then the rows as `place_rows` or a frame took them.
"""

from __future__ import annotations

import inspect
import os
import re
from collections.abc import Sequence
from dataclasses import dataclass, field, replace
from types import FrameType
from typing import Literal, get_args

from ic.ledare.layout import mos

__all__ = [
    "CellRow",
    "DeclarationError",
    "Edge",
    "Problem",
    "RowsError",
    "Sd",
    "Source",
    "Taps",
    "Transistors",
    "located",
    "parse_row",
    "ring",
    "row",
    "tap",
    "tap_item",
]


class RowsError(ValueError):
    """The rows can't be placed as declared."""


@dataclass(frozen=True)
class Problem:
    """What is wrong with one of the rows of transistors and taps: plain
    data, which `DeclarationError.invalid_native` renders."""

    # The row, "rows[2]", by its number among the rows of transistors and
    # taps; "" for the rows as a whole. Any other path, such as one past the
    # last row or one into a row ("rows[2].sd"), names no row, and is
    # printed as it is, without a source; so a problem of part of a row has
    # the row's path, and says in `wrong` which part is wrong.
    path: str
    wrong: str  # what is wrong
    valid: str  # what would be valid; "" if there is nothing to add


class DeclarationError(RowsError):
    """A declaration of rows that is wrong. From native placement
    (`invalid_native`): each problem on a line, as "{source}: {row}:
    {wrong}; {valid}", without "{source}: " if the row has none and without
    "; {valid}" if `valid` is ""; then an empty line, a line "Rows:" and the
    rows, as `place_rows` takes them, or "Rows of frame('core', ...):" and a
    frame's, as `place_frames` takes them. From `row` or `tap`: the call's
    line, the call, and what is wrong."""

    def __init__(self, message: str, problems: Sequence[Problem] = ()) -> None:
        super().__init__(message)
        # Native placement's, their paths among its rows, or within a
        # frame's; () for a declaration's.
        self.problems: tuple[Problem, ...] = tuple(problems)

    @classmethod
    def invalid_native(
        cls,
        rows: Sequence[object],
        cells: Sequence[CellRow],
        problems: Sequence[Problem],
        frame: str = "",
        index: int = 0,
    ) -> DeclarationError:
        """The error of native placement's `rows`, as `place_rows` takes
        them, with `problems` of `cells`, their rows of transistors and
        taps, which the problems' paths number: each problem of a row after
        its source and its declaration, the paths numbered among `rows`, a
        problem of them all named `place_rows(...)`, and, after a line
        "Rows:", each of `rows` with its path, passive rows included. Given
        the name of a `frame`, the ``index``th of `place_frames`' frames,
        the rows are that frame's, as `place_frames` takes them: every path
        is within it ("frames[1].rows[2]", and "frames[1]" for a problem of
        them all, which is named `frame('core', ...)`), and the line before
        the rows is "Rows of frame('core', ...):"."""
        held = [k for k, row in enumerate(rows) if any(row is r for r in cells)]
        whole = f"frames[{index}]" if frame else ""
        within = f"{whole}." if frame else ""
        named = f"frame({frame!r}, ...)" if frame else "place_rows(...)"

        def held_row(path: str) -> int | None:
            """The row of `cells` that `path` is, if it is one."""
            found = _ROW.fullmatch(path)
            return int(found[1]) if found and int(found[1]) < len(held) else None

        def numbered(problem: Problem) -> Problem:
            if not problem.path:
                return replace(problem, path=whole)
            found = _ROW.match(problem.path)
            if found is None or int(found[1]) >= len(held):
                return replace(problem, path=within + problem.path)
            path = f"rows[{held[int(found[1])]}]" + problem.path[found.end() :]
            return replace(problem, path=within + path)

        renumbered = [numbered(problem) for problem in problems]
        lines: list[str] = []
        for old, new in zip(problems, renumbered, strict=True):
            text = new.wrong + (f"; {new.valid}" if new.valid else "")
            k = held_row(old.path)
            if not old.path:
                lines.append(f"{named}: {text}")
            elif k is not None:
                lines.append(located(cells[k].source, f"{cells[k]!r}: {text}"))
            else:
                lines.append(f"{new.path}: {text}")
        header = f"Rows of {named}:" if frame else "Rows:"
        listing = [f"    {row!r},  # {within}rows[{k}]" for k, row in enumerate(rows)]
        return cls("\n".join([*lines, "", header, *listing]), renumbered)


Sd = Literal["up", "down"]  # sources and drains up or down
# Where the schematic says that a parent joins a port, at an edge of the
# cell: intent, which the cell's pins must keep (`pinning`), and the sides
# on which a cell abuts its neighbours (`abutment`).
Edge = Literal["top", "bottom", "left", "right"]

# Where a declaration was written: "" until `__post_init__` sets it from
# the caller, None for nowhere that a message can name.
Source = str | None

# A path of one of the rows: "rows[2]".
_ROW = re.compile(r"rows\[(\d+)\]")


@dataclass(frozen=True, repr=False)
class _Statement:
    """A declaration, and where it was written (see the module's
    docstring)."""

    source: Source = field(default="", compare=False, kw_only=True)

    def __post_init__(self) -> None:
        if self.source == "":
            object.__setattr__(self, "source", _caller())


@dataclass(frozen=True, repr=False)
class Taps(_Statement):
    """A row of taps on `net`: substrate taps if it is the bulk of NMOS
    rows, well taps if it is the bulk of PMOS rows. `rail_width` is the
    requested height of its metal rail in nm, or None for the PDK's least;
    placement keeps the via enclosures and the grid that the rail needs.
    `contact_rows` is how many rows of contacts the tap holds along it, 1
    by default, the tap as tall as holds them (`mos.tap_row`); `repr`
    gives it only where it isn't 1. `width` is the tap's least width
    across its length in nm, its height in a row and its width in a ring's
    column, None for what its rows of contacts need; a tap of a width holds
    as many rows of contacts as fit in it. `ring` names the guard ring of which
    the tap is the top or the bottom (`ring`), "" for none, which `repr`
    leaves out; `around`, the ring that that ring surrounds, a ring of the
    other region's taps, "" for none: its taps are the other region's
    (`planning`), whatever transistors' bulk its net is."""

    net: str
    name: str = field(default="", kw_only=True)
    rail_width: int | None = field(default=None, kw_only=True)
    contact_rows: int = field(default=1, kw_only=True)
    width: int | None = field(default=None, kw_only=True)
    ring: str = field(default="", kw_only=True)
    around: str = field(default="", kw_only=True)

    def __post_init__(self) -> None:
        super().__post_init__()
        if self.rail_width is not None and (
            not _whole(self.rail_width) or self.rail_width == 0
        ):
            raise _failed(
                self.source,
                repr(self),
                f"rail_width is {_code(self.rail_width)}; a rail's width is "
                "a positive whole number of nanometres, or None for the PDK's least",
            )
        if not _whole(self.contact_rows) or self.contact_rows == 0:
            raise _failed(
                self.source,
                repr(self),
                f"contact_rows is {_code(self.contact_rows)}; a tap's contact "
                "rows are a whole number from 1",
            )
        if self.width is not None and (not _whole(self.width) or self.width == 0):
            raise _failed(
                self.source,
                repr(self),
                f"width is {_code(self.width)}; a tap's width is a positive "
                "whole number of nanometres, or None for what its contacts need",
            )
        if self.width is not None and self.contact_rows != 1:
            raise _failed(
                self.source,
                repr(self),
                "a tap of a width holds as many rows of contacts as fit in it: "
                "state its width or its contact_rows, not both",
            )

    def __repr__(self) -> str:
        return _call(
            "tap",
            self.net,
            name=self.name or None,
            rail_width=self.rail_width,
            contact_rows=None if self.contact_rows == 1 else self.contact_rows,
            width=self.width,
            ring=self.ring or None,
            around=self.around or None,
        )


@dataclass(frozen=True, repr=False)
class Transistors(_Statement):
    """A row of the schematic's MOSFETs, from left to right: `left`, the
    whole row or the left half of a mirrored one, and `right`, a mirrored
    row's right half, as many as `left` (None if the row isn't mirrored).
    Devices at mirrored places are mirror images, of one size, or one device
    on the axis. A device's fingers (fingers x multiplier) are split evenly
    between all its places in the rows. `sd` is which way the row is
    turned: its sources and drains up and its gates down, or the other
    way, which native placement requires. `dummies` is how many dummy
    fingers the library draws at each outer end of the row's diffusion
    (each half's, if it is mirrored), sharing the end finger's outer
    region: their sources and drains on that region's net and their gates
    on the row's bulk. It defaults to 0, none; `repr` gives it only where
    it isn't 0. `marks` are the marks between neighbouring devices of
    `left` (`mos.MARKS`): "~" that they share their diffusion, stepped
    where their widths differ, "/" that they don't, "" neither, which
    shares it where their facing ends are on one net and their fingers of
    one width; one fewer than `left`, or none, which is no mark anywhere.
    A mirrored row's right half has the same marks at the mirrored
    places. `butted` is whether the library butts a tap of the other
    implant, on the row's bulk, against each outer end of its diffusion
    (each half's, if it is mirrored) whose region is on the bulk, a source
    tied to its body, of which it has one at least (`mos.mos_row`); False
    by default, which `repr` leaves out."""

    left: tuple[str, ...]
    right: tuple[str, ...] | None = None
    sd: Sd | None = field(kw_only=True)
    dummies: int = field(default=0, kw_only=True)
    name: str = field(default="", kw_only=True)
    marks: tuple[str, ...] = field(default=(), kw_only=True)
    butted: bool = field(default=False, kw_only=True)

    def __repr__(self) -> str:
        try:
            text = _row_text(self)
            sides = _row(text)
        except (_Wrong, TypeError, ValueError):
            pass
        else:
            if (
                sides == (self.left, self.right, self.marks)
                and (self.sd is None or self.sd in get_args(Sd))
                and _whole(self.dummies)
            ):
                return _call(
                    "row",
                    text,
                    sd=self.sd,
                    dummies=self.dummies or None,
                    butted=self.butted or None,
                    name=self.name or None,
                )
        right = "" if self.right is None else f", {_code(self.right)}"
        sd = "None" if self.sd is None else _quote(self.sd)
        dummies = f", dummies={self.dummies!r}" if self.dummies != 0 else ""
        butted = f", butted={self.butted!r}" if self.butted else ""
        name = f", name={self.name!r}" if self.name else ""
        marks = f", marks={_code(self.marks)}" if self.marks else ""
        return (
            f"Transistors({_code(self.left)}{right}, sd={sd}{dummies}{butted}"
            f"{name}{marks})"
        )


# A row of transistors or of taps.
CellRow = Taps | Transistors


def tap(
    net: str,
    *,
    name: str = "",
    rail_width: int | None = None,
    contact_rows: int = 1,
    width: int | None = None,
) -> Taps:
    """A row of taps on `net`: tap("vdd", name="top", rail_width=nm).
    Omit `rail_width` for the PDK's least rail height; an explicit height
    is positive integer nm that meets the via pads, the contacts and the
    grid; matched via enclosures may require a taller rail.
    `contact_rows=n` draws n rows of contacts along the tap, for a region
    whose channels need more contacts than one row holds (GF180MCU's
    LU.7), the tap as tall as holds them; omit it for one. `width=nm`
    draws the tap at least that wide across its length, as many rows of
    contacts in it as fit, for a guard ring of a width (GF180MCU's IO.2
    and IO.4); a ring's columns take its top tap's."""
    return Taps(
        net, name=name, rail_width=rail_width, contact_rows=contact_rows, width=width
    )


def row(
    names: str, *, sd: Sd, dummies: int = 0, butted: bool = False, name: str = ""
) -> Transistors:
    """A row of transistors: `names`, the schematic's devices from left to
    right, with "|", apart from the names, for the axis of a mirrored row,
    which names as many on each side, and a mark, apart from the names,
    between two neighbours where the row states their diffusion: "~" that
    they share it, stepped where their widths differ ("MD3 ~ M3"), "/"
    that they don't ("M7 / M5"), a mirrored row's right half the same
    marks at the mirrored places ("MD3 ~ M3 | M4 ~ MD4"); without a mark,
    neighbours share it where their facing ends are on one net and their
    fingers of one width. `sd` is its turning, required, as
    nothing chooses it for a row: its sources and drains up ("up") or down
    ("down"); and `dummies`, the dummy fingers at each outer end of its
    diffusion (each half's, if it is mirrored), none by default:
    row("M5 M6 | M6 M5", sd="down", name="pair"), row("M4 M4 | M4 M4",
    sd="up", dummies=1, name="mirror"); and `butted`, a tap of the other
    implant butted against each outer end of its diffusion (each half's, if
    it is mirrored) that is a source on the row's bulk, for GF180MCU's
    LU.8, none by default: row("MN", sd="up", butted=True). A
    string that isn't a row, an `sd` that is none of these, `dummies`
    that aren't a whole number from 0, and `butted` that isn't a bool, are
    a DeclarationError, after this call's line."""
    source = _caller()
    call = _call("row", names, sd=sd, dummies=dummies or None, butted=butted or None)
    try:
        left, right, marks = _row(names)
    except _Wrong as wrong:
        raise _failed(source, call, wrong) from None
    if sd not in get_args(Sd):
        raise _failed(
            source,
            call,
            f'sd is {_code(sd)}; a row\'s sources and drains are "up" or "down"',
        )
    if not _whole(dummies):
        raise _failed(source, call, _DUMMIES_WRONG.format(_code(dummies)))
    if not isinstance(butted, bool):
        raise _failed(
            source,
            call,
            f"butted is {_code(butted)}; whether a row's ends are butted to taps "
            "is True or False",
        )
    return Transistors(
        left,
        right,
        sd=sd,
        dummies=dummies,
        butted=butted,
        name=name,
        marks=marks,
        source=source,
    )


def ring(*rows: CellRow, name: str) -> tuple[CellRow, ...]:
    """A guard ring around rows: `rows`, from the ring's top tap to its
    bottom tap, both `tap(...)` on one net, the rows between them the rows
    that the ring surrounds, which a block puts among its own with `*`:
    *ring(tap("vss", name="top"), row("M1 | M2", sd="up", name="pair"),
    tap("vss", name="bottom"), name="guard"). The two taps are stated as
    the ring's (`Taps.ring`), and placement joins their ends with columns
    of taps, so that the ring's tap is closed around the rows between them
    (`native.place`), which must be the ring's net's: transistors whose
    bulk it is, or its taps. Or the rows between them are one ring, of
    the other region's taps on another net, which this ring surrounds,
    as GF180MCU's I/O latch-up rules ask a second ring around the first
    (IO.1 a2, IO.3 a2): *ring(tap("vdd", name="outer_top"),
    *ring(tap("vss", name="top"), row("M1", name="m1"), tap("vss",
    name="bottom"), name="guard"), tap("vdd", name="outer_bottom"),
    name="outer"), its taps n-wells' taps around a ring of the
    substrate's, or the substrate's around a well's (`Taps.around`). Rows
    that aren't so are a DeclarationError, after this call's line; what the
    rows place checks (`checking`)."""
    source = _caller()
    call = _call("ring", *rows, name=name)
    if not isinstance(name, str) or not re.fullmatch(r"[A-Za-z0-9_]+", name):
        raise _failed(
            source,
            call,
            f"name is {_code(name)}; a ring's name is letters, digits or '_'",
        )
    if len(rows) < 3 or not all(isinstance(r, (Taps, Transistors)) for r in rows):
        raise _failed(
            source,
            call,
            "a ring is its top tap, the rows that it surrounds and its bottom "
            "tap: tap(...), one row(...) or more, tap(...)",
        )
    top, bottom = rows[0], rows[-1]
    if not isinstance(top, Taps) or not isinstance(bottom, Taps):
        raise _failed(
            source,
            call,
            "a ring's first and last rows are its taps, tap(...), at its top "
            "and its bottom",
        )
    if top.net != bottom.net:
        raise _failed(
            source,
            call,
            f"its top tap is on {top.net} and its bottom tap on {bottom.net}; "
            "a ring's taps are on one net",
        )
    if top.ring or bottom.ring:
        raise _failed(
            source, call, "its taps are another ring's already; rings don't share taps"
        )
    if not any(isinstance(r, Transistors) for r in rows[1:-1]):
        raise _failed(source, call, "a ring surrounds one row of transistors or more")
    inner = [r for r in rows[1:-1] if isinstance(r, Taps) and r.ring]
    around = ""
    if inner:
        first, last = rows[1], rows[-2]
        if isinstance(first, Taps) and first.around:
            raise _failed(
                source,
                call,
                f"ring {first.ring!r} surrounds a ring already; a ring around a "
                "ring is the outer of two",
            )
        if (
            not isinstance(first, Taps)
            or not isinstance(last, Taps)
            or first.ring != last.ring
            or not first.ring
            or len(inner) != 2
        ):
            raise _failed(
                source,
                call,
                "a ring surrounds rows, or one ring and nothing else beside it: "
                "*ring(tap(...), *ring(...), tap(...), name=...)",
            )
        if first.net == top.net:
            raise _failed(
                source,
                call,
                f"it surrounds ring {first.ring!r} on {top.net}, its own net; a "
                "ring around a ring is of the other region's taps, on another net",
            )
        around = first.ring
    return (
        replace(top, ring=name, around=around),
        *rows[1:-1],
        replace(bottom, ring=name, around=around),
    )


# What is wrong with a row's dummies that aren't a whole number from 0.
_DUMMIES_WRONG = (
    "dummies is {}; a row's dummies are a whole number from 0, the dummy fingers "
    "at each of its ends"
)


def _whole(value: object) -> bool:
    """Whether `value` is a whole number from 0, as a row's dummies are: an
    int, not a bool."""
    return isinstance(value, int) and not isinstance(value, bool) and value >= 0


# A row string's glyphs between names: the axis and the marks.
_MARKS = (mos.SHARE, mos.BREAK)
_GLYPHS = ("|", *_MARKS)


def parse_row(
    text: str,
) -> tuple[tuple[str, ...], tuple[str, ...] | None, tuple[str, ...]]:
    """The left and the right side of row string `text` (see `row`), the
    right None for a row without an axis, and the marks between the left
    side's neighbours, () where it has none; a `RowsError` if it isn't a
    row."""
    try:
        return _row(text)
    except _Wrong as wrong:
        raise RowsError(f"{_quote(text)}: {wrong}") from None


def _side(words: Sequence[str]) -> tuple[tuple[str, ...], tuple[str, ...]]:
    """The names of a side of a row string, its `words`, and the marks
    between them, "" where there is none."""
    names: list[str] = []
    marks: list[str] = []
    mark: str | None = None
    for word in words:
        if word in _MARKS:
            if not names or mark is not None:
                raise _Wrong(_MISPLACED.format(word))
            mark = word
            continue
        if names:
            marks.append(mark or "")
        names.append(word)
        mark = None
    if mark is not None:
        raise _Wrong(_MISPLACED.format(mark))
    return tuple(names), tuple(marks)


# What is wrong with a mark that isn't between two names.
_MISPLACED = (
    '"{}" stands between two devices\' names, as in "M1 ~ M2": a mark at a '
    "row's end, or beside its axis, where the nets decide, joins nothing"
)


def _row(
    text: str,
) -> tuple[tuple[str, ...], tuple[str, ...] | None, tuple[str, ...]]:
    """The left and the right side of row string `text` (see `row`), the
    right None for a row without an axis, and the marks between the left
    side's neighbours, () where it has none."""
    if "\n" in text or "\r" in text:
        raise _Wrong(
            "a row string is one row; declare each row with a row(...) of its "
            "own, from the top down"
        )
    if "#" in text:
        raise _Wrong(
            "a row string names devices; write a comment after it, as Python's"
        )
    words = text.split()
    if words and words[0] == "tap":
        taps = f"tap({_quote(words[1])})" if len(words) == 2 else "tap(net)"
        raise _Wrong(f"a row string names devices; write a tap row as {taps}")
    for word in words:
        glyph = next((g for g in _GLYPHS if g in word and word != g), None)
        if glyph is None:
            continue
        what = '"|", the axis,' if glyph == "|" else f'"{glyph}", a mark,'
        example = "M1 | M2" if glyph == "|" else f"M1 {glyph} M2"
        raise _Wrong(
            f"{_quote(word)} isn't a device's name; {what} stands apart from "
            f'the names, as in "{example}"'
        )
    axes = words.count("|")
    if axes > 1:
        raise _Wrong(f'it has {axes} axes; a row has at most one "|"')
    if not axes:
        left, marks = _side(words)
        if not left:
            raise _Wrong("it names no devices; a row names one or more")
        return left, None, marks if any(marks) else ()
    k = words.index("|")
    left, marks = _side(words[:k])
    right, right_marks = _side(words[k + 1 :])
    if not left and not right:
        raise _Wrong("it names no devices; a row names one or more")
    if len(left) != len(right):
        raise _Wrong(
            f"it names {len(left)} {'device' if len(left) == 1 else 'devices'} "
            f"left of the axis and {len(right)} right of it; a mirrored row names "
            "as many on each side, each the mirror image of the one at the "
            "mirrored place"
        )
    if right_marks != marks[::-1]:
        raise _Wrong(
            "its right half's marks aren't the mirror images of its left "
            'half\'s: a mirrored row is written "MD3 ~ M3 | M4 ~ MD4", each mark '
            "at the mirrored place, as the halves are drawn as mirror images"
        )
    return left, right, marks if any(marks) else ()


# --- Messages ---------------------------------------------------------------


class _Wrong(Exception):
    """What is wrong with what was asked, and what would be valid: the end
    of a DeclarationError's message, which the public function that was
    called begins with its call."""


def _failed(source: Source, call: str, wrong: str | _Wrong) -> DeclarationError:
    """The DeclarationError of `call`, made at `source`."""
    return DeclarationError(located(source, f"{call}: {wrong}"))


def located(source: Source, text: str) -> str:
    """`text` after where its declaration was written, as the rows'
    messages name it: "ota_layout.py:31: ..."; `text` alone for a
    declaration without a source."""
    return f"{source}: {text}" if source else text


# The rows package: declarations made in it state their sources rather than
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


def tap_item(net: str) -> str:
    """A row of taps on `net` as a declaration writes it, tap("vss"): how
    the rows' messages name a tap row."""
    return _call("tap", net)


def _row_text(row: Transistors) -> str:
    """The names, marks and axis of `row` joined as text, which may not
    read back."""
    marks = list(row.marks) or [""] * (len(row.left) - 1)

    def side(names: Sequence[str], between: Sequence[str]) -> list[str]:
        words = list(names[:1])
        for mark, name in zip(between, names[1:], strict=True):
            words += [mark, name] if mark else [name]
        return words

    words = side(row.left, marks)
    if row.right is not None:
        words += ["|", *side(row.right, marks[::-1])]
    return " ".join(words)
