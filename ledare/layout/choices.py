# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The values that a routing lowering reports of the open choices that a
request drew (the lowering's results.py's `Drawn.choices`; lowering.proto's
`Choices`), as records: each room of the vias' cuts (`RoomTaken`,
`RoomVia`, `RoomMode`), each order (`OrderTaken`), each side that a via's
pads stand on of an item's shapes where the solve chose it (`SideTaken`)
and each gap between the native rows and between frames side by side
(`GapTaken`, `FrameGapTaken`), together `Choices`. They stand apart from the lowering's library, of the
statements and the rows' gaps alone, as layout.py names them (`Routed`),
and a block's programs that draw nothing carry layout.py but none of the
routing or the lowering (decisions/blocks.md, "A block's layout code is
apart from its other code, ..."); the lowering's results.py gives them
too."""

from __future__ import annotations

from dataclasses import dataclass
from typing import Literal

from ledare.layout.rows.placed import Gap
from ledare.layout.statements import Ordered

# How a room's ways were narrowed before the solve, by how many of the three
# its options take (`RoomTaken.mode`): every way, two, or one, as a statement
# gives it and as a drawing request's decision may offer it with no statement
# (`RoomTaken.stated` tells them apart).
RoomMode = Literal["auto", "heuristic", "stated"]


@dataclass(frozen=True)
class RoomVia:
    """A via of a room (`RoomTaken`): its name, its net and the cuts of its
    stack that a connection has alone at it."""

    via: str
    net: str
    cuts: frozenset[str]


@dataclass(frozen=True)
class RoomTaken:
    """The room that a choice of vias' cuts took (results.rs's
    `RoomTaken`): the choice by its name (`CutChoice.name`), the vias that
    it drew, each once, in its order, a via that two of a drawing request's
    choices name in the later's room, as the drawing draws it, and a choice
    that draws none reported nowhere; the way that the solve took, two cuts
    along "x" or "y" or "one", as `two_cuts` and `single_cuts` pin it; what
    narrowed its ways before the solve, by how many of the three its options
    take: none, every way ("auto", `cut_choices`' default), the heuristic
    mode, two ("heuristic"), or one ("stated"), as a statement narrows it
    and as a drawing request's decision may offer it with no statement; the
    group that its vias form without statements (``free``), which differs
    from its name where a statement of single cuts split the group; and
    whether the first request's statements give the room, naming each of
    its vias (`two_cuts`, `single_cuts`' ``at``): a room that they give is
    the layout's own, which `routing.pins.pinning` leaves to them. Its vias
    are a tuple, whatever it is given."""

    choice: str
    vias: tuple[RoomVia, ...]
    way: str
    mode: RoomMode
    free: str
    stated: bool

    def __post_init__(self) -> None:
        object.__setattr__(self, "vias", tuple(self.vias))


@dataclass(frozen=True)
class OrderTaken:
    """An order that a drawing took of those that the graph leaves open, as
    `order` states it, its two items, its relation and its layers the
    completion's own; whether its pair was among the candidates of two or
    more relations of the last pass that completed the orders (``open``,
    `Candidates.pairs`); and whether a statement of an order gives it, its
    pair, its side and its layers alike (``stated``)."""

    order: Ordered
    open: bool
    stated: bool


@dataclass(frozen=True)
class SideTaken:
    """The side of an item's shapes that a via's pads on a layer stand on,
    which the decide pass's solve chose among two sides or more, where the
    via's room brings a pad near a shape of the item (results.rs's
    `SideTaken`), keyed by the via, the pads' layer and the item: a node or
    a segment of the graph's, a straight run of several segments by its
    first, or, for shapes drawn before the routing, the native object that
    holds them, "existing geometry" for those that none holds, and, where
    that holds several shapes there, the shape by its place among them
    (``shape``, row by row and then by their rectangles' left, bottom and
    right edges, as `Sided` names it); and the
    side, the via ``relation`` the item's shape, "left of", "right of",
    "below" or "above", the one that the solve's choice holds, which
    ``side(via, other, relation, layer=layer, shape=shape)`` pins."""

    via: str
    layer: str
    other: str
    relation: str
    shape: int | None = None


@dataclass(frozen=True)
class GapTaken:
    """The gap between two neighbouring native rows as a drawing stands
    them: the upper row and the lower, by name; their frame as the rows
    name it, "" where placement placed one frame, and where a request gives
    no frames any one name, which names no declared frame; the gap between
    their envelopes, in nm; and the gap
    as the first request's rows state it between the same two rows
    (``stated``), open where it is at least a value (`AtLeast`)."""

    upper: str
    lower: str
    frame: str
    nm: int
    stated: Gap


@dataclass(frozen=True)
class FrameGapTaken:
    """The gap between two neighbouring frames side by side as a drawing
    stands them: the left frame and the right, by name; the gap between
    their envelopes, in nm; and the gap as the first request's rows state
    it."""

    left: str
    right: str
    nm: int
    stated: Gap


@dataclass(frozen=True)
class Choices:
    """Each open choice's value as a request drew it, by the graph's and
    the rows' names (results.rs's `Choices`; proposals/done/lowering.md, step 6),
    for a client to pin by the statement that lowering.md gives for its kind
    ("The lowering's choices and their statements"): the rooms of the vias'
    cuts that drew a via, in the order of the single-cut pass's choices; the
    orders that the solve stated or chose of those that the graph leaves
    open, in its order; the sides that the solve chose of the pads that
    their rooms bring near other shapes, each key once, in the graph's order
    of the pads and the shapes; and the gaps between the native rows, each
    frame's in turn, top to bottom, and between frames side by side, left to
    right; and of each construction site of the graph, its name and the
    alternative that the lowering chose (results.rs's `Choices.sites`),
    whose items the names `<site>.<alternative>.` start, which no statement
    may name. Its sequences are tuples, whatever it is given."""

    rooms: tuple[RoomTaken, ...] = ()
    orders: tuple[OrderTaken, ...] = ()
    sides: tuple[SideTaken, ...] = ()
    gaps: tuple[GapTaken, ...] = ()
    frame_gaps: tuple[FrameGapTaken, ...] = ()
    sites: tuple[tuple[str, str], ...] = ()

    def __post_init__(self) -> None:
        for name in ("rooms", "orders", "sides", "gaps", "frame_gaps", "sites"):
            object.__setattr__(self, name, tuple(getattr(self, name)))

    def private(self, name: str) -> bool:
        """Whether ``name`` is an item of a site's chosen alternative's own,
        which a statement can't name (`sites::materialized`)."""
        return any(name.startswith(f"{s}.{a}.") for s, a in self.sites)

    def ways(self) -> dict[str, str]:
        """The way of each via's cuts that the drawing took, "x", "y" or
        "one", by via, sorted: the way of the room that drew it, each via in
        one room as a drawing reports them, the later where a report that a
        message brings names one in two (results.rs's `Choices::ways`)."""
        return dict(sorted({v.via: r.way for r in self.rooms for v in r.vias}.items()))
