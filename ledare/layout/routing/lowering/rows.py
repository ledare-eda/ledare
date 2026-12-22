# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The native rows as the lowering reads them (decisions/routing.md,
"The lowering is a pure function from data to data, ..."): frozen values of
their own (`Rows`, `Row`, `Frame`, `Contact`), which the lowering's caller
builds from the rows' placement's (`lowered.rows_of`), holding nothing that
the caller holds, the placement's plans and declarations among it; and the
objects that the routing keeps its shapes from, as records (`Object`), the
rows' among them with their row, role and net, which the graph's order reads
in place of their names. What the rows say of their gaps and their frames,
the placement says from the same values (rows/placed.py: `free`,
`adjacent`, `aligned`)."""

from __future__ import annotations

from collections.abc import Mapping
from dataclasses import dataclass, field
from types import MappingProxyType
from typing import Literal

from ledare.layout.cell import DeviceRectRecord, Shape
from ledare.layout.errors import LayoutError
from ledare.layout.geometry import Rect
from ledare.layout.rows.facing import Edges
from ledare.layout.rows.placed import (
    Align,
    AlignLink,
    Apart,
    Gap,
    MatchedGroup,
    PlacedChannels,
    Reach,
    Stepped,
    adjacent,
    aligned,
    free,
)

# What a native row's object is of its row (`Object.role`): its bound, its
# tap's rail, a box of one net's metal, or a contact's support.
Role = Literal["bound", "rail", "metal", "support"]


@dataclass(frozen=True)
class Object:
    """An object that a lowering keeps the routing's shapes from and that
    the graph's orders name, by the name that keys it among a request's
    objects: its rectangle; the layers that it stands for, every layer
    where it gives none (decisions/routing.md, "A native row's
    bound stands for the row's own layers"); its space of its own from other
    metal, by layer ("A row of a capacitor's bound keeps other metal of its
    bottom plate's layer the plate's space, ..."); and, of a native row's,
    the row that holds it, what it is of that row (``role``) and its net, ""
    for a bound, which the graph's order reads (graph_order.rs's `places`) in
    place of the object's name. One that no row holds has no row, role or
    net. ``no_layers`` says that it stands for no layer at all, which empty
    ``layers`` can't say: a row of cells' bound on a descriptor with no
    conductor or cut below the routing's metals, from which an order keeps
    nothing. ``crosses``, of a
    row of cells' bound, are the seam's spaces between a layer that its cells
    draw and a layer of the routing, (layer, other, nm), where they are more
    than the rules' between the two, by which the separation proof measures
    the routing against the cells' shapes inside the bound; and
    ``net_spaces``, of a cell's shape on a routing metal, its
    space from the routing's shapes of its own net, by layer, where less
    than its own, without Ledare's relaxed space (placed.proto's
    `Object.net_spaces`). Its layers and crosses are tuples and its spaces
    read-only copies, whatever it is given."""

    rect: Rect
    layers: tuple[str, ...] = ()
    spaces: Mapping[str, int] = field(default_factory=lambda: MappingProxyType({}))
    row: str = ""
    role: Role | None = None
    net: str = ""
    no_layers: bool = False
    crosses: tuple[tuple[str, str, int], ...] = ()
    net_spaces: Mapping[str, int] = field(default_factory=lambda: MappingProxyType({}))

    def __post_init__(self) -> None:
        object.__setattr__(self, "layers", tuple(self.layers))
        object.__setattr__(self, "spaces", MappingProxyType(dict(self.spaces)))
        object.__setattr__(
            self, "crosses", tuple((a, b, nm) for a, b, nm in self.crosses)
        )
        object.__setattr__(self, "net_spaces", MappingProxyType(dict(self.net_spaces)))


@dataclass(frozen=True)
class Contact:
    """A row's named landing on its metal (the placement's `NativeContact`):
    its name; its metal's shape, a transistor contact's fixed-x window, a
    tap's whole rail or a passive device's terminal's metal; its region; its
    kind; its native escape's direction, None for a tap's rail and a
    terminal; whether its metal is a matched device's, whose first via
    the lowering encloses by the PDK's figure; whether it is a rail that
    runs bottom to top, a cell's rail pin after a quarter turn; and the cuts
    that no via of the routing may draw on its metal or on metal of its
    layer joined to it, each with why, a cell's pin's (placed.proto's
    `Contact.no_cuts`); its scope (placed.proto's `Contact.scope`); and,
    for a passive device's terminal or a placed cell's pin, its `device`
    and base `terminal` (placed.proto's `Contact.device`, `Contact.terminal`)."""

    name: str
    shape: Shape
    region: Rect
    kind: Literal["gate", "sd", "rail", "terminal"]
    up: bool | None
    matched: bool = False
    upright: bool = False
    no_cuts: tuple[tuple[str, str], ...] = ()
    scope: str = ""
    device: str = ""
    terminal: str = ""

    def __post_init__(self) -> None:
        object.__setattr__(
            self, "no_cuts", tuple((cut, why) for cut, why in self.no_cuts)
        )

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
    that it is in, by name, "" where placement placed one frame, and where
    a request gives no frames any one name, which names no frame of its;
    its tap's rail, None where
    it has none; its contacts, left to right; and a passive row's drawing's
    clearance, 0 for other rows."""

    name: str
    offset: int
    envelope: Rect
    frame: str
    rail: Contact | None
    contacts: tuple[Contact, ...]
    clearance: int
    # The MOSFET markers over the row, in a frame whose rows stand under two
    # sets of markers or more (placed.proto's `Row.markers`), carried for the
    # messages' round trip alone.
    markers: tuple[str, ...] = ()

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
    device_class: str = ""


@dataclass(frozen=True)
class Rows:
    """The native rows as the lowering reads them (the placement's
    `NativeRows`): the rows, top to bottom, frame by frame; the frames side
    by side, left to right, none where one frame is placed; the routing's
    sources bound to native metal (``pins``) and the objects that orders
    name, each with its row, role and net (``objects``); the row of each pin
    and object (``anchors``) and of
    each of the rows' shapes (``owners``); the edges of the implants, wells
    and rings' taps that no row owns (``edges``); the latch-up reaches and
    the rows whose limit steps (``reaches``, ``stepped``); each gap's least
    as placement places it with no gap stated (``least``), and the bounds
    that passive rows keep beyond their neighbours, which those leasts
    don't hold, each between two rows' offsets (``beyond``); the gaps between
    the rows and between the frames as the layout stated them (``stated``,
    ``frame_gaps``); where the frames are aligned (``align``); every
    shape that the rows draw; and the records of the blocks that the rows
    of cells place, their matched groups, with their members' gates, and
    their channels by provenance (``matched_groups``, ``placed_channels``);
    and the fingers of the layout's own rows and subcells, each its device
    and its channel (``fingers``). Its mappings are read-only copies, its
    sequences tuples."""

    rows: tuple[Row, ...]
    frames: tuple[Frame, ...]
    pins: Mapping[str, Shape]
    objects: Mapping[str, Object]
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
    matched_groups: tuple[MatchedGroup, ...] = ()
    placed_channels: tuple[PlacedChannels, ...] = ()
    fingers: tuple[DeviceRectRecord, ...] = ()
    beyond: tuple[Apart, ...] = ()
    marker_bounds: tuple[Apart, ...] = ()
    # Of a mixed frame's shapes that no row owns, the rows whose views each
    # is read by (placed.proto's `Rows.viewed`), carried for the messages'
    # round trip alone.
    viewed: Mapping[Shape, tuple[str, ...]] = MappingProxyType({})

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
        index in ``rows``, left to right (`placed.aligned`). Refused, frame
        by frame as `placed.aligned` reads them, where it can't be read: a
        frame that holds no row, an invalid `AlignLink` spanning tree, or,
        but for frames aligned at their tops or bottoms, a frame of which
        the alignment names no row, or names one that isn't of it; a
        request's rows that the decoding takes, which `placed.aligned` would
        fail on (decisions/routing.md, "The lowering's requests and its
        results ... are messages ...")."""
        frames = [f.name for f in self.frames]
        if (
            isinstance(self.align, tuple)
            and self.align
            and isinstance(self.align[0], AlignLink)
        ):
            try:
                return aligned(
                    frames,
                    [r.frame for r in self.rows],
                    [r.name for r in self.rows],
                    self.align,
                )
            except (ValueError, TypeError) as error:
                raise LayoutError(str(error)) from None
        own: dict[str, list[str]] = {}
        for r in self.rows:
            own.setdefault(r.frame, []).append(r.name)
        named = self.align if isinstance(self.align, tuple) else ()
        why = "where each frame's rows are aligned with the first frame's"
        for k, frame in enumerate(frames):
            if frame not in own:
                raise LayoutError(f"frame {frame} holds no row, {why}")
            if self.align in ("top", "bottom"):
                continue
            if k >= len(named):
                raise LayoutError(
                    f"frame {frame}: the frames' alignment names no row of it, {why}"
                )
            if named[k] not in own[frame]:
                raise LayoutError(
                    f"frame {frame}: the frames' alignment names {named[k]}, which is "
                    f"no row of it, {why}"
                )
        return aligned(
            frames,
            [r.frame for r in self.rows],
            [r.name for r in self.rows],
            self.align,
        )

    @property
    def adjacent(self) -> tuple[tuple[int, int], ...]:
        """The rows of each gap of ``stated``, the one above and the one
        below it, by their index in ``rows`` (`placed.adjacent`)."""
        return adjacent([r.frame for r in self.rows])
