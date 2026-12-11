# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Named straight-segment graph after construction expansion.

Layers, connectivity, local orders and point correspondence are already chosen.
The graph contains no placed coordinates; lower() binds it to native geometry.
"""

from __future__ import annotations

from dataclasses import dataclass, field
from typing import Literal

from ledare.layout.cell import Shape
from ledare.layout.routing import graph_pb2
from ledare.layout.routing.orders import SpatialOrder, without_empty_label

Direction = Literal["right", "left", "up", "down"]
# An edge of the cell, which a Boundary node reaches.
Side = Literal["top", "bottom", "left", "right"]


@dataclass(frozen=True)
class Pin:
    name: str
    source: str
    # True requires qualifying native metal; auto uses it when available,
    # otherwise a selected access sizes its landing (or a plain wire its run).
    native_area: bool | Literal["auto"] = False


@dataclass(frozen=True)
class Junction:
    name: str
    layer: str
    # The end of one segment at nothing, which only its counterparts under
    # the correspondences hold: the lowering doesn't shorten its segment,
    # and draws it as near each counterpart as the other relations allow.
    reaching: bool = False
    # The turn of a joint: one row's join reaching another row's via along
    # the track on its escape's metal, its escape turned here into a piece
    # that runs to the via. It ends two segments: a vertical escape from a
    # native pin, and a horizontal piece to a via from this layer, which a
    # vertical escape from another native pin reaches the other way. The
    # lowering refuses a joint of any other shape, and takes the escapes, the
    # piece and the via's pad on this layer as one conductor with one more
    # shape, a region that the junction owns, between the reaching escape's
    # outer edge and the pad's far edge along the track and between the pad's
    # edge on the escape's side and the escape's end across it.
    joint: bool = False


@dataclass(frozen=True)
class Via:
    name: str
    bottom: str
    top: str
    at: str | None = None
    # A landing on a horizontal track, between two of its nodes, in either
    # order: the via stands on the track's line, at or between their x,
    # and its pad on the track's layer is the track's metal.
    on: tuple[str, str] | None = None
    # The track's layer, ``bottom`` or ``top``; "" for ``bottom``
    # (graph.proto's `Landing.layer`).
    on_layer: str = ""


@dataclass(frozen=True)
class Boundary:
    """The end of one segment at an edge of the cell, on ``side``: the end
    of its metal is where the cell's bounding box ends on that side, beyond
    everything else drawn before lowering, native shapes of every layer
    included, or as far as the segment's minimum area needs."""

    name: str
    layer: str
    side: Side


Node = Pin | Junction | Via | Boundary


@dataclass(frozen=True)
class Segment:
    name: str
    layer: str
    start: str
    end: str
    direction: Direction
    # Across the segment, in nm; 0 for its layer's least width.
    width: int = 0
    # Whether the segment continues the rail of the pin at its start, a tap
    # row's rail or a row of cells' rail pin, along it, beyond the rail's end
    # on its side, left or right, or up or down where a cell's rail pin
    # stands upright after a quarter turn: the pin stands there, in the
    # rail's middle across, and the segment is as wide as the rail is
    # across, so that what else touches the rail joins it through the
    # rail's metal (a rail taken on to the cell's edge); or goes on, the
    # same way, from the end of a segment that does, past a via there.
    continues: bool = False
    # Whether the lowering may draw its metal past its start, or its end,
    # a node of its own construction's, as far as its least area needs
    # (graph.proto's `Segment.start_overhang`, `end_overhang`).
    start_overhang: bool = False
    end_overhang: bool = False


@dataclass(frozen=True)
class Export:
    """A port pin on a selected segment, or on a Pin node's native window.
    With ``run``, the pin is the whole straight run that the segment is in,
    as the lowering draws it: a column through vias, a strap that spans the
    cell or a column from a contact to an edge, is one pin, not one per
    segment. ``parts`` are the pin's other members, which with the segment
    make one pin, the rectangle that their shapes cover: pins of one rail
    and segments that continue it, each from a pin of the rail or from the
    end of another member, or segments of the segment's straight run in
    turn, as the lowering holds them. A tap row's rail exported to both
    edges is so one pin from edge to edge, its pin on the rail and its
    pieces to the edges, and a wire's pin between columns landed among a set
    the run from the set's first via to its last."""

    net: str
    segment: str
    run: bool = False
    parts: tuple[str, ...] = ()


@dataclass(frozen=True)
class Correspondence:
    """Node counterparts about the midpoint of two native pin-window centres.

    mirror_x reflects x and preserves y; mirror_y does the converse. half_turn
    reflects both. This constrains point geometry, not electrical matching.
    A node paired with itself is its own image, which it holds on the
    centre, as a picture's point on its axis. On an axis in ``free``, the
    centre isn't the pins' midpoint but wherever the pairs put it, the same
    for all of them: a half turn of a crossing between rows, whose middle no
    pair of contacts gives.
    """

    name: str
    pairs: tuple[tuple[str, str], ...]
    about: tuple[str, str]
    transform: Literal["mirror_x", "mirror_y", "half_turn"] = "half_turn"
    free: tuple[Literal["x", "y"], ...] = ()


@dataclass(frozen=True)
class HeadPairs:
    """The rows' gate heads that a pairing pairs as mirror images, which
    the drawing holds to one cut choice (graph.proto, `HeadPairs`): the
    pairing's name, its correspondence's or its diagram statement's, and
    each pair of heads by their pins. The lowering reads none of it."""

    name: str
    heads: tuple[tuple[str, str], ...]


@dataclass(frozen=True)
class NativeAccess:
    """A straight escape whose landing stays in the native contact's clear lane."""

    name: str
    pin: str
    landing: str
    side: Literal["up", "down"]
    envelope: tuple[str, ...] = ()


@dataclass(frozen=True)
class AccessBound:
    access: str
    obstacle: Shape
    side: Literal["above", "below"]
    limit: int


@dataclass(frozen=True)
class Spacing:
    """The shapes of nets ``a`` kept from those of nets ``b``, on each metal
    from m2 up, at least ``times`` that layer's least spacing apart, edge to
    edge: every order between an item of one and an item of the other keeps
    it where their shapes face on one layer, and the separation proof asks
    it of every pair of their shapes on one layer."""

    name: str
    a: tuple[str, ...]
    b: tuple[str, ...]
    times: int
    # How the lowering names the spacing in its reasons, as its client gives
    # it, a picture's statement as written; empty, ``spacing <name>``. No
    # part of its equality, as an order's label (SpatialOrder.label).
    label: str = field(default="", compare=False)

    def __repr__(self) -> str:
        return without_empty_label(self)


@dataclass(frozen=True)
class Width:
    """The segments of nets ``nets`` on each metal from m2 up, or on the
    metals ``layers`` names, drawn ``nm`` wide, rather than at their
    layers' least width: a stated choice, which the lowering draws, never
    one that it makes; their segments on other metals keep their least.
    Where such segments meet at a via, the via's cuts between their layers
    are arrays that fill them."""

    name: str
    nets: tuple[str, ...]
    nm: int
    layers: tuple[str, ...] = ()
    # How the lowering names the width in its reasons, as its client gives
    # it, a picture's statement as written; empty, ``width <name>``. No
    # part of its equality, as an order's label (SpatialOrder.label).
    label: str = field(default="", compare=False)

    def __repr__(self) -> str:
        return without_empty_label(self)


@dataclass(frozen=True)
class SameMetal:
    """The same metal over the gates of matched devices ``members``, the
    module's, held by ``coverage``: "none", no metal of any net over any
    member's gate, on any conductor that the matching test reads, which
    the lowering keeps every shape that it draws off, as constraints of its
    solve: a shape that the other constraints don't keep off a member's
    gate stands in one of the places beside it, or between two gates where
    it fits, which the solve chooses, as it chooses coordinates; where no
    place can hold, the constraints contradict. "equal", the members'
    shares of their gate area under each of those conductors within the
    matching test's tolerance of each other: the solve places each shape
    of a fixed extent that crosses a row of their gates, a column along x
    or a track along y, so that they are, and keeps any other shape off
    them, as for "none"."""

    name: str
    members: tuple[str, ...]
    coverage: str


@dataclass(frozen=True)
class Within:
    """The via or segment ``item`` held within the placement's object
    ``object`` across x: the item's own shapes, a via's own pads and cuts
    about its point, not the squares of the wires' ends that meet it, a
    segment's wire without its ends' pads, on ``layers`` where it names
    them, stand between the object's left and right edges. At an ``end``,
    "left" or "right", their outer edge on that side is flush with the
    object's, or less than a grid step inside it, where the grid doesn't
    reach the edge exactly. A via's pads are those of the room for its cuts
    that the lowering takes. With ``points``, it holds the item's points
    instead, a via's point and a segment's two ends' points, its axis,
    each between the edges, so that its wire and its pads may stand past
    them by up to half their width, whatever the widths; it then takes no
    ``end`` but "neither" and no ``layers``, as a point flush with an edge
    would put half the item past it and a point has no layer. With
    ``points``, the item may be a junction too, whose point it holds; a
    junction has no shapes of its own to hold, as those that stand at it
    are its vias' and its wires' ends'. The edges
    are the object's as the rows place it, which moves with its row and
    frame, never the metal drawn there. It keeps nothing apart, so it is
    no order (decisions/routing.md, "A column written within a
    band's ends is held there by the IR's own relation, ...")."""

    name: str
    item: str
    object: str
    end: Literal["neither", "left", "right"] = "neither"
    layers: tuple[str, ...] = ()
    # How the lowering names it in its reasons, as its client gives it;
    # empty, ``within <name>``. No part of its equality, as an order's
    # label (SpatialOrder.label).
    label: str = field(default="", compare=False)
    points: bool = False

    def __repr__(self) -> str:
        return without_empty_label(self)


@dataclass(frozen=True)
class Distance:
    """The items ``first`` and ``second`` held at most ``most`` nm apart
    across x, or across y where ``across_y``, by their points: each point's
    x, or y, at most ``most`` past the other's, ``most`` rounded down to the
    grid, on which the points stand. An item is a via, a junction or a pin,
    whose point it holds, a pin's where the graph's segments meet it, within
    its terminal, or a segment whose two ends' points share the coordinate
    that it holds, a vertical one across x and a horizontal one across y; a
    segment the other way spans it, and a boundary's point stands at the
    cell's edge. It holds points, not shapes, so it depends on no width and
    no room for a via's cuts, and it keeps nothing apart, so it is no order
    (decisions/routing.md, "Two items of the graph are held at most a
    distance apart, across x or across y, by the IR's own relation, ...")."""

    name: str
    first: str
    second: str
    most: int
    # How the lowering names it in its reasons, as its client gives it;
    # empty, ``distance <name>``. No part of its equality, as an order's
    # label (SpatialOrder.label).
    label: str = field(default="", compare=False)
    # Whether it holds the points' y rather than their x.
    across_y: bool = False

    def __repr__(self) -> str:
        return without_empty_label(self)


@dataclass(frozen=True)
class Graph:
    nodes: tuple[Node, ...]
    segments: tuple[Segment, ...]
    orders: tuple[SpatialOrder, ...] = ()
    exports: tuple[Export, ...] = ()
    correspondences: tuple[Correspondence, ...] = ()
    accesses: tuple[NativeAccess, ...] = ()
    spacings: tuple[Spacing, ...] = ()
    widths: tuple[Width, ...] = ()
    same_metals: tuple[SameMetal, ...] = ()
    withins: tuple[Within, ...] = ()
    distances: tuple[Distance, ...] = ()
    head_pairs: tuple[HeadPairs, ...] = ()
    # The same-layer copper groups and the construction sites, each as its
    # message, which Python reads none of but carries whole, so that a
    # graph read from a message writes the same message again
    # (graph.proto's `CopperGroup`, `Site`).
    copper_groups: tuple[graph_pb2.CopperGroup, ...] = field(default=(), hash=False)
    sites: tuple[graph_pb2.Site, ...] = field(default=(), hash=False)
