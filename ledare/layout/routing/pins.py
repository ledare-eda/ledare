# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The statements that pin a lowering's open choices at the values that it
reports (`pinning`), by docs/lowering.md's table, "The lowering's
choices and their statements": what a client states to keep what a lowering
took, a block's author or a tool that writes them (proposals/done/lowering.md,
step 6), the lowering reporting each value (`Choices`) and stating none.
Stated back so, a lowering draws the same shapes (draw/lowering_cases'
stated_tests.rs, and routing/lowering's cases_test for the sides; the
derived-gaps tests of the pictures and of the blocks' layouts)."""

from __future__ import annotations

from collections.abc import Iterable, Mapping
from dataclasses import dataclass, field
from types import MappingProxyType

from ledare.layout.choices import Choices
from ledare.layout.routing import graph_pb2
from ledare.layout.statements import side, single_cuts, two_cuts
from ledare.layout.techniques import Ordered, Sided, SingleCuts, Stated, TwoCuts


def _no_gaps() -> Mapping[str, tuple[int, ...]]:
    """No frame's gaps, read-only."""
    return MappingProxyType({})


@dataclass(frozen=True)
class Pins:
    """What pins a lowering's reported choices (`pinning`), each field the
    pins of `Choices`' field of the same name: each room's statement of its
    vias' cuts, `two_cuts` or `single_cuts` (``rooms``); each order's,
    `order` (``orders``); and each side's, `side` (``sides``), which a layout
    states (`Layout.state`) before the routing is lowered; and the gaps, each pinned at a number of nm, which
    the rows' placement takes: each frame's between its rows, top to
    bottom, by the frame's name, "" where `place_rows` places one frame, as
    `place_rows`' ``gaps`` or a frame's (`frame(..., gaps=...)`) take them
    (``gaps``); and the frames', left to right, as `place_frames`' ``gaps``
    takes them (``frame_gaps``). Its sequences are tuples and its mapping
    read-only, whatever it is given."""

    rooms: tuple[TwoCuts | SingleCuts, ...] = ()
    orders: tuple[Ordered, ...] = ()
    sides: tuple[Sided, ...] = ()
    gaps: Mapping[str, tuple[int, ...]] = field(default_factory=_no_gaps)
    frame_gaps: tuple[int, ...] = ()

    def __post_init__(self) -> None:
        object.__setattr__(self, "rooms", tuple(self.rooms))
        object.__setattr__(self, "orders", tuple(self.orders))
        object.__setattr__(self, "sides", tuple(self.sides))
        object.__setattr__(
            self,
            "gaps",
            MappingProxyType({f: tuple(g) for f, g in self.gaps.items()}),
        )
        object.__setattr__(self, "frame_gaps", tuple(self.frame_gaps))

    @property
    def statements(self) -> tuple[Stated, ...]:
        """The statements that it holds, for `Layout.state`: its rooms',
        then its orders', then its sides'."""
        return (*self.rooms, *self.orders, *self.sides)


def private_items(choices: Choices, sites: Iterable[graph_pb2.Site]) -> frozenset[str]:
    """The names of the nodes and segments of each site's alternative that
    ``choices`` says the lowering chose (`Choices.sites`), as ``sites``, the
    sites of the graph that it lowered, declare them: the items of their
    own, which no statement may name (sites.rs's `materialized`), whatever
    their names. Raises ValueError where ``choices`` names a site or an
    alternative that ``sites`` lacks, as the names alone can't tell which
    are an alternative's."""
    offered = {(site.name, a.name): a for site in sites for a in site.alternatives}
    found: set[str] = set()
    for site, alternative in choices.sites:
        chosen = offered.get((site, alternative))
        if chosen is None:
            raise ValueError(
                f"the lowering chose {alternative!r} of the site {site!r}, which "
                "the graph's sites don't offer"
            )
        for node in chosen.nodes:
            kind = node.WhichOneof("kind")
            if kind is not None:
                found.add(getattr(node, kind).name)
        found.update(s.name for s in chosen.segments)
    return frozenset(found)


def pinning(
    choices: Choices, *, why: str, sites: Iterable[graph_pb2.Site] = ()
) -> Pins:
    """The pins of ``choices``, what a lowering reported of the values that
    it took, by lowering.md's table ("The lowering's choices and their
    statements"):

    - each room that no statement gave, in the report's order, a statement
      of its own: two cuts along its way, `two_cuts` at its vias; one cut,
      `single_cuts` on its vias' nets, sorted, at its vias, for ``why``, a
      reason, which the cell records with them. A room that the first
      request's statements give (`RoomTaken.stated`) is the layout's own,
      which it states already; one that has one way left to it without
      one (its mode "stated", as a drawing request's decision may offer
      it) is pinned as any other;
    - each order that the completion left open and that no statement gave,
      as reported, `order`; a forced order is no choice, and a stated one
      the layout's own;
    - each side, `side` of its via's pads on its layer and its item's
      shape: the report gives only the sides that the solve chose, each key
      once, as a stated side leaves its pads no side to choose
      (`SideTaken`);
    - each gap between rows and between frames, pinned at its nm, whatever
      its statement, an open gap's (`at_least`) as a pinned one's.

    Statements of rooms, orders and sides are made here, so that one that can't
    be made refuses as the statement refuses it (a LayoutError: one cut's
    room without a reason, a room with no via). Pinning every room is
    exact, the shapes the same, but at one cut, where the vias' connections
    become the block's, which the cell's records of single cuts and the
    objective's count of connections by one cut change (lowering.md says
    so); a heuristic room pinned alone is exact only with the mode kept.
    A room, an order or a side that names an item of a construction site's
    chosen alternative's own, which ``sites``, the sites of the graph that
    it lowered, declare (`private_items`), is left to the lowering, which
    chooses it with the site's alternative, as no statement may name such
    an item."""
    private = private_items(choices, sites)
    rooms = tuple(
        single_cuts(
            tuple(sorted({v.net for v in r.vias})),
            at=tuple(v.via for v in r.vias),
            why=why,
        )
        if r.way == "one"
        else two_cuts(tuple(v.via for v in r.vias), along=r.way)
        for r in choices.rooms
        if not r.stated and not any(v.via in private for v in r.vias)
    )
    gaps: dict[str, list[int]] = {}
    for g in choices.gaps:
        gaps.setdefault(g.frame, []).append(g.nm)
    return Pins(
        rooms=rooms,
        orders=tuple(
            o.order
            for o in choices.orders
            if o.open
            and not o.stated
            and o.order.first not in private
            and o.order.second not in private
        ),
        sides=tuple(
            side(s.via, s.other, s.relation, layer=s.layer, shape=s.shape)
            for s in choices.sides
            if s.via not in private and s.other not in private
        ),
        gaps={f: tuple(between) for f, between in gaps.items()},
        frame_gaps=tuple(g.nm for g in choices.frame_gaps),
    )
