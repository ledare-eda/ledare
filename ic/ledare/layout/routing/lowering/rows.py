"""The native rows as the lowering reads them (decisions/authored_routing.md,
"The lowering is a pure function from data to data, ..."): frozen values of
their own (`Rows`, `Row`, `Frame`, `Contact`), which the lowering's caller
builds from the rows' placement's (`lowered.rows_of`), holding nothing that
the caller holds, the placement's plans and declarations among it. What they
say of their gaps and their frames, the placement says from the same values
(rows/placed.py: `free`, `adjacent`, `aligned`)."""

from __future__ import annotations

from collections.abc import Mapping
from dataclasses import dataclass
from typing import Literal

from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.rows.facing import Edges
from ic.ledare.layout.rows.placed import (
    Align,
    Gap,
    Reach,
    Stepped,
    adjacent,
    aligned,
    free,
)


@dataclass(frozen=True)
class Contact:
    """A row's named landing on its metal (the placement's `NativeContact`):
    its name; its metal's shape, a transistor contact's fixed-x window, a
    tap's whole rail or a passive device's terminal's metal; its region; its
    kind; its native escape's direction, None for a tap's rail and a
    terminal; and whether its metal is a matched device's, whose first via
    the lowering encloses by the PDK's figure."""

    name: str
    shape: Shape
    region: Rect
    kind: Literal["gate", "sd", "rail", "terminal"]
    up: bool | None
    matched: bool = False

    @property
    def obstacle(self) -> str:
        """The name of the contact's supporting rectangle among the rows'
        objects."""
        return "native." + self.name


@dataclass(frozen=True)
class Row:
    """A row as placed (the placement's `NativeRow`): its name, the
    declaration's; how far up it was moved from its own coordinates
    (``offset``), which everything of it moves with; its envelope; the frame
    that it is in, "" where one frame is placed; its tap's rail, None where
    it has none; its contacts, left to right; and a passive row's drawing's
    clearance, 0 for other rows."""

    name: str
    offset: int
    envelope: Rect
    frame: str
    rail: Contact | None
    contacts: tuple[Contact, ...]
    clearance: int

    @property
    def obstacle(self) -> str:
        """The name of the row's bound among the rows' objects."""
        return "row." + self.name


@dataclass(frozen=True)
class Frame:
    """A frame of rows as placed beside the others (the placement's
    `NativeFrame`): its name, its rows' names from the top down, how far right
    it was moved from its own coordinates (``offset``), the box of its rows'
    envelopes, the box of every shape that it draws, and those shapes."""

    name: str
    rows: tuple[str, ...]
    offset: int
    envelope: Rect
    extent: Rect
    shapes: tuple[Shape, ...]


@dataclass(frozen=True)
class Rows:
    """The native rows as the lowering reads them (the placement's
    `NativeRows`): the rows, top to bottom, frame by frame; the frames side
    by side, left to right, none where one frame is placed; the routing's
    sources bound to native metal (``pins``) and the objects that orders
    name (``objects``); the row of each pin and object (``anchors``) and of
    each of the rows' shapes (``owners``); the edges of the implants, wells
    and rings' taps that no row owns (``edges``); the latch-up reaches and
    the rows whose limit steps (``reaches``, ``stepped``); each gap's least
    as placement places it with no gap stated (``least``); the gaps between
    the rows and between the frames as the layout stated them (``stated``,
    ``frame_gaps``); where the frames are aligned (``align``); and every
    shape that the rows draw. Its mappings are read-only copies, its
    sequences tuples."""

    rows: tuple[Row, ...]
    frames: tuple[Frame, ...]
    pins: Mapping[str, Shape]
    objects: Mapping[str, Rect]
    anchors: Mapping[str, str]
    owners: Mapping[Shape, str]
    edges: Mapping[Shape, Edges]
    reaches: tuple[Reach, ...]
    stepped: tuple[Stepped, ...]
    least: tuple[int, ...]
    stated: tuple[Gap, ...]
    frame_gaps: tuple[Gap, ...]
    align: Align | None
    shapes: tuple[Shape, ...]

    @property
    def matched(self) -> frozenset[str]:
        """The pins whose metal is a matched device's (`Contact.matched`)."""
        return frozenset(c.name for r in self.rows for c in r.contacts if c.matched)

    @property
    def free(self) -> tuple[bool, ...]:
        """Which gaps between the rows, top to bottom, a lowering may
        widen."""
        return free(self.stated)

    @property
    def frames_free(self) -> tuple[bool, ...]:
        """Which gaps between the frames, left to right, a lowering may
        widen."""
        return free(self.frame_gaps)

    @property
    def any_free(self) -> bool:
        """Whether a lowering may widen any gap, between rows or between
        frames."""
        return any(self.free) or any(self.frames_free)

    @property
    def aligned(self) -> tuple[int, ...]:
        """Each frame's row that the alignment holds where it stands, by its
        index in ``rows``, left to right (`placed.aligned`)."""
        return aligned(
            [f.name for f in self.frames],
            [r.frame for r in self.rows],
            [r.name for r in self.rows],
            self.align,
        )

    @property
    def adjacent(self) -> tuple[tuple[int, int], ...]:
        """The rows of each gap of ``stated``, the one above and the one
        below it, by their index in ``rows`` (`placed.adjacent`)."""
        return adjacent([r.frame for r in self.rows])
