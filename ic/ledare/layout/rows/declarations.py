"""Rows of transistors and of taps as a layout declares them for native
placement (`Layout.place_rows`, `Layout.place_frames`): `row` and `tap`
make them (`Transistors`, `Taps`), and the errors of rows that can't be
placed (`RowsError`, and `DeclarationError` for a declaration that is
wrong).

Each declaration records the line that made it (its `source`), for
messages to name; it is excluded from equality.
`DeclarationError.invalid_native` renders the problems that
`checking::native_problems` (rows/checking.rs) finds in the rows (`Problem`),
each after its row's source and declaration, then the rows as `place_rows`
or a frame took them.

What a declaration's constructor refuses, a row's pattern and the code
that `repr` gives are the rows' crate's (`crate`, rows/declarations.rs),
which reads these values: the constructors call it, after taking their
source from the stack, so that an error stands at the call that wrote the
row.
"""

from __future__ import annotations

import inspect
import os
import re
from collections.abc import Sequence
from dataclasses import dataclass, field, replace
from types import FrameType
from typing import Literal

from ic.ledare.layout.cell import Edge
from ic.ledare.layout.rows import _placement
from ic.ledare.layout.rows.placed import RowsError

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
    "crate",
    "located",
    "parse_row",
    "ring",
    "row",
    "tap",
    "tap_item",
]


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
        crate.check_taps(self)

    def __repr__(self) -> str:
        return crate.code(self)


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
        return crate.code(self)


# A row of transistors or of taps.
CellRow = Taps | Transistors

# The rows' crate (`ic.ledare.layout.rows._placement`), which reads these
# declarations and raises these errors: the declarations' checks and
# patterns and the mirroring (`mirroring`).
crate = _placement.Declarations(Taps, Transistors, DeclarationError, RowsError)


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
    left, right, marks = _sides(crate.row(names, sd, dummies, butted, source))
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
    rows place checks (`checking::native_problems` in rows/checking.rs)."""
    source = _caller()
    around = crate.ring(rows, name, source)
    top, bottom = rows[0], rows[-1]
    assert isinstance(top, Taps) and isinstance(bottom, Taps)
    return (
        replace(top, ring=name, around=around),
        *rows[1:-1],
        replace(bottom, ring=name, around=around),
    )


def parse_row(
    text: str,
) -> tuple[tuple[str, ...], tuple[str, ...] | None, tuple[str, ...]]:
    """The left and the right side of row string `text` (see `row`), the
    right None for a row without an axis, and the marks between the left
    side's neighbours, () where it has none; a `RowsError` if it isn't a
    row."""
    return _sides(crate.parse_row(text))


def _sides(
    sides: tuple[list[str], list[str] | None, list[str]],
) -> tuple[tuple[str, ...], tuple[str, ...] | None, tuple[str, ...]]:
    """A pattern's sides and marks, as the crate gives them, as tuples."""
    left, right, marks = sides
    return tuple(left), None if right is None else tuple(right), tuple(marks)


# --- Messages ---------------------------------------------------------------


def located(source: Source, text: str) -> str:
    """`text` after where its declaration was written, as the rows'
    messages name it: "ota_layout.py:31: ..."; `text` alone for a
    declaration without a source."""
    return _placement.located(source, text)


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


def tap_item(net: str) -> str:
    """A row of taps on `net` as a declaration writes it, tap("vss"): how
    the rows' messages name a tap row."""
    return _placement.tap_item(net)
