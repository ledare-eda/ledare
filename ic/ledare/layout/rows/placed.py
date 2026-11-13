"""Plain values of native rows that the rows' placement (native.py) and the
routing lowering both read, apart from the placement: the gaps between rows
and between frames as a layout states them (`AtLeast`, `at_least`, `auto`,
`Gap`), where frames side by side are aligned (`Align`), the latch-up
reaches and steps that placement measures (`Reach`, `Apart`, `StepReach`,
`Stepped`), the error of rows that can't be placed as declared
(`RowsError`), which `AtLeast` raises, and what both read of the gaps and
the frames (`free`, `adjacent`, `aligned`). native.py and declarations.py
re-export them.
"""

from __future__ import annotations

from collections.abc import Sequence
from dataclasses import dataclass
from itertools import pairwise
from typing import Literal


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

# Where frames side by side are aligned (Layout.place_frames): their top
# rows' tops level, their bottom rows' bottoms, or the middles of the rails
# of the rows named, one in each frame, left to right.
Align = Literal["top", "bottom"] | tuple[str, ...]


@dataclass(frozen=True)
class Reach:
    """The one rule between rows that keeps them together: row ``upper``'s
    offset is at most ``most`` nm above row ``lower``'s, so that a
    transistor row stays within the PDK's latch-up distance of the tap rows
    that hold it there (`taps.holds`): the row and the tap row that holds it
    alone, or the two tap rows that hold it together."""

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
    return tuple(
        (i, i + 1)
        for i, (upper, lower) in enumerate(pairwise(frames))
        if upper == lower
    )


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
    own: dict[str, list[int]] = {}
    for i, frame in enumerate(row_frames):
        own.setdefault(frame, []).append(i)
    named = align if isinstance(align, tuple) else ()
    return tuple(
        own[f][0]
        if align == "top"
        else own[f][-1]
        if align == "bottom"
        else next(i for i in own[f] if row_names[i] == named[k])
        for k, f in enumerate(frames)
    )
