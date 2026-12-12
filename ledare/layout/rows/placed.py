# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Plain values of native rows that the rows' placement (native.py) and the
routing lowering both read, apart from the placement: the gaps between rows
and between frames as a layout states them (`AtLeast`, `at_least`, `auto`,
`Gap`), where frames side by side are aligned (`Align`), the latch-up
reaches and steps that placement measures (`Reach`, `Apart`, `StepReach`,
`Stepped`), the records of the blocks that rows of cells place, their
matched groups and their channels (`MatchedGroup`, `MatchedMember`,
`PlacedChannels`), the error of rows that can't be placed as declared
(`RowsError`), which `AtLeast` raises, and what both read of the gaps and
the frames (`free`, `adjacent`, `aligned`). native.py and declarations.py
re-export them.

What both read of the gaps and the frames is the crates' that `adjacent`
and `aligned` call through ledare.layout._core: model/'s `row_gaps`
(model/row_gaps.rs) and the crate `placed` (rows/placed.rs); `free` is the
type of each gap, which only Python tells. The Rust holds the gaps and the reaches as data of its own, and
writes a gap as `AtLeast.__repr__` does (`placed::Gap`'s copy, which
mirrored_test holds to it).
"""

from __future__ import annotations

from collections.abc import Sequence
from dataclasses import dataclass
from typing import Literal

from ledare.layout import _core
from ledare.layout.geometry import Rect


class RowsError(ValueError):
    """The rows can't be placed as declared."""


@dataclass(frozen=True)
class AtLeast:
    """A gap between two rows' envelopes of at least ``nm``, which a
    lowering whose constraints need more room widens to the least that they
    need, the rows' order and x kept (``at_least``, ``auto``); a gap given
    as a number of nm is pinned."""

    nm: int

    def __post_init__(self) -> None:
        nm = self.nm
        if not isinstance(nm, int) or isinstance(nm, bool) or nm < 0:
            raise RowsError(
                f"at_least({nm!r}): a gap is nonnegative integer nanometres"
            )

    def __repr__(self) -> str:
        return "auto" if self.nm == 0 else f"at_least({self.nm})"


def at_least(nm: int) -> AtLeast:
    """A gap of at least ``nm``, nonnegative integer nanometres, which the
    lowering widens as far as the routing needs (see ``AtLeast``)."""
    return AtLeast(nm)


# A gap as narrow as the rules between the rows let it be, which the
# lowering widens as far as the routing needs.
auto = AtLeast(0)

# A gap as Layout.place_rows takes it: pinned, in nm, or at least that.
Gap = int | AtLeast


@dataclass(frozen=True)
class AlignLink:
    """One single-row vertical alignment link between two frames
    (`placed.proto`'s `Align.Link`): frame ``frame`` (1..n-1)'s ``row`` stays
    at its placed vertical offset from frame ``reference`` (its parent in a
    spanning tree rooted at frame 0)'s ``ref_row``."""

    frame: int
    reference: int
    row: str
    ref_row: str


# Where frames side by side are aligned (Layout.place_frames): their top
# rows' tops level, their bottom rows' bottoms, one named row per frame
# standing level (rails, single-subcell rows of cells, or self-image passive
# rows), or a tree of single-row links between frames.
Align = Literal["top", "bottom"] | tuple[str, ...] | tuple[AlignLink, ...]


@dataclass(frozen=True)
class Reach:
    """The one rule between rows that keeps them together: row ``upper``'s
    offset is at most ``most`` nm above row ``lower``'s, so that a
    transistor row stays within the PDK's latch-up distance of the tap rows
    that hold it there (rows/taps.rs's `holds`): the row and the tap row
    that holds it alone, or the two tap rows that hold it together."""

    lower: str
    upper: str
    most: int
    reason: str


@dataclass(frozen=True)
class Apart:
    """Row ``upper``'s offset at least ``least`` nm above row ``lower``'s: a
    space between n-type diffusion and an n-well that a step of a row's
    latch-up limit needs (`StepReach`), as the reason says."""

    lower: str
    upper: str
    least: int
    reason: str


@dataclass(frozen=True)
class StepReach:
    """A step of a row's latch-up limit as the solve takes it (`Stepped`):
    the limit (nm), its reach (`Reach`), and the spaces from an n-well that
    it needs, each a difference of rows' offsets (`Apart`)."""

    limit: int
    reach: Reach
    apart: tuple[Apart, ...]


@dataclass(frozen=True)
class Stepped:
    """Transistor row ``row``, whose latch-up limit steps as the rows move
    apart: its steps, from the least limit up, one of which the solve takes
    (decisions/rows.md, "As a lowering spreads the rows, ...")."""

    row: str
    steps: tuple[StepReach, ...]


@dataclass(frozen=True)
class MatchedMember:
    """A MOSFET member of a placed block's matched group (`MatchedGroup`,
    placed.proto's `MatchedMember`): ``member``, its path, "XC/M1"; its
    terminals' nets as the layout names them, sorted, each once, a net that
    the instances join to one of the layout's by that one and any other by
    its path, as the matching test (`Nets`) names them; the cell of the row
    of cells that holds it, ``instance``, the block that the row places, or,
    through a subcell, the block that the subcell places; the row that
    places it, which it moves
    with; and its fingers' channels where the rows put them, from the
    bottom left, as fingers.py recognises them in its block's own cell."""

    member: str
    nets: tuple[str, ...]
    instance: str
    row: str
    channels: tuple[Rect, ...]


@dataclass(frozen=True)
class MatchedGroup:
    """A matched group of a block that the rows of cells place, at any
    depth, inside subcells too, that asks for no unrelated conductors or
    for equal metal coverage over its gates and has two MOSFET members or
    more (placed.proto's `MatchedGroup`, rows/matched.rs): its name as the
    matching test names it, "XC/M1+M2"; every member by its path, in that
    order, as a waiver names a group whole; what it asks for; and its
    MOSFET members with their gates (``held``), in ``members``' order."""

    group: str
    members: tuple[str, ...]
    no_unrelated_conductors: bool
    equal_metal_coverage: bool
    held: tuple[MatchedMember, ...]


@dataclass(frozen=True)
class PlacedChannels:
    """The channels that one cell of a row of cells draws, at any depth, by
    provenance (placed.proto's `PlacedChannels`): the cell, as
    `MatchedMember.instance` names it, its row, and every diffusion shape of
    no net that its drawing and its blocks' drew, before any device is
    recognised, a dummy's and parallel devices' fingers among them, from
    the bottom left."""

    instance: str
    row: str
    channels: tuple[Rect, ...]


# What the placement's rows (`native.NativeRows`) and the lowering's own
# (`routing.lowering.rows.Rows`) both say of their gaps and their frames,
# from the same values, so that the two read them alike.


def free(gaps: Sequence[Gap]) -> tuple[bool, ...]:
    """Which of ``gaps``, as a layout states them, a lowering may widen:
    those at least a value (`AtLeast`)."""
    return tuple(isinstance(g, AtLeast) for g in gaps)


def adjacent(frames: Sequence[str]) -> tuple[tuple[int, int], ...]:
    """The rows of each gap between rows, the one above and the one below
    it, by their index among rows top to bottom, frame by frame, whose
    frames are ``frames``: each two neighbours of one frame."""
    return tuple(_core.adjacent(list(frames)))


def aligned(
    frames: Sequence[str],
    row_frames: Sequence[str],
    row_names: Sequence[str],
    align: Align | None,
) -> tuple[int, ...]:
    """Each frame's row that the alignment holds where it stands, by its
    index among the rows, whose frames are ``row_frames`` and whose names
    ``row_names``, for the frames ``frames``, left to right: its top row for
    frames aligned at their tops, its bottom row for those aligned at their
    bottoms, else the row of it that ``align`` names. Empty where one frame
    is placed."""
    return tuple(_core.aligned(list(frames), list(row_frames), list(row_names), align))
