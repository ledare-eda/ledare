"""Which shapes of frames of native rows side by side face each other, and
the space that placement keeps between them across (`facing`): what the
rows' placement reads to place a frame beside the frames before it
(native.py, `place_frames`), and the routing lowering to hold the frames
apart in its solve (decisions/authored_routing.md, "Frames side by side
are placed in the one solve, ..."). It reads of each frame's rows only
what `_Placed` says, which the placement's `NativeRows` is as it stands,
so that the lowering reads it apart from the placement.
"""

from __future__ import annotations

from bisect import bisect_left
from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from typing import Literal, Protocol

from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.spacing import Obstacle, layer_space, obstacles_of
from ic.ledare.layout.tech import Tech

# A shape's bottom and top as frames side by side read them (`_edges`):
# each the row that sets it, by name, and how far above the row's offset it
# stands.
Edges = tuple[tuple[str, int], tuple[str, int]]

# The implants that no rule spaces but that mustn't overlap: frames side by
# side keep them apart, as one frame's rows meet them halfway. Placed from
# envelope to envelope, which leave the rows' implants out, two frames'
# implants of two kinds could overlap where nothing else keeps them apart
# (on gf180mcuD an NMOS row's n+ reaches 0.23 um past its diffusion, a
# p-tap's p+ 0.16 um past its tap, which keep 0.28 um; on sky130A 0.125
# and 0.125 um against 0.27, none). It is defensive: in the frames tried,
# frame_cases' and an NMOS row facing another frame's p-tap, an implant of
# the same kind, or a well, faces within its rule's reach wherever one of
# the other kind does, and keeps them further apart (on gf180mcuD two NMOS
# rows' n+, 0.4 um apart, keep their diffusion 0.86 um apart), so that none
# of their placements is set by it.
_IMPLANTS = ("nplus", "pplus")


class _Named(Protocol):
    """What `facing` reads of a row's declaration: its name."""

    @property
    def name(self) -> str: ...


class _PlacedRow(Protocol):
    """What `facing` reads of a row as placed (the placement's
    `NativeRow`): its declaration's name, by which the shapes that it owns
    name it (`_Placed.owners`), how far up it was moved from its own
    coordinates (``offset``), its envelope, and a passive row's drawing's
    clearance, 0 for other rows."""

    @property
    def declaration(self) -> _Named: ...

    @property
    def offset(self) -> int: ...

    @property
    def envelope(self) -> Rect: ...

    @property
    def clearance(self) -> int: ...


class _Placed(Protocol):
    """What `facing` reads of a frame's rows as placed (the placement's
    `NativeRows`): the rows, every shape that they draw, the row that owns
    each shape that one owns (``owners``), and the edges of the implants,
    wells and guard rings' taps that none owns (``edges``)."""

    @property
    def rows(self) -> Sequence[_PlacedRow]: ...

    @property
    def shapes(self) -> Sequence[Shape]: ...

    @property
    def owners(self) -> Mapping[Shape, str]: ...

    @property
    def edges(self) -> Mapping[Shape, Edges]: ...


@dataclass(frozen=True)
class Facing:
    """Two shapes of frames side by side that placement keeps apart
    (`facing`): ``left``, of an earlier frame, and ``right``, of a later
    one, as they stand, each between its edges, an implant's halfway edge
    at the farther row's reach; the ``space`` that they keep, across y, within
    which they face each other, and across x, the later right of the
    earlier; each one's bottom and top as the frames' rows move apart, by
    the row that each moves with and how far above the row's offset it
    stands (``left_edges``, ``right_edges``, `_edges`); and, for a MIM
    capacitor's top plate's projection against metal of its layer, which
    of the two the projection is (``plate``), which the metal keeps by
    enclosing it whole too."""

    left: Rect
    right: Rect
    space: int
    left_edges: tuple[tuple[str, int], tuple[str, int]]
    right_edges: tuple[tuple[str, int], tuple[str, int]]
    plate: Literal["", "left", "right"] = ""

    @property
    def need(self) -> int:
        """How far right of the left shape the right one's frame stands it
        where they keep apart across: from where they stand, the distance
        that it moves the right one right."""
        return self.left.x1 + self.space - self.right.x0

    def faces(self) -> bool:
        """Whether the two face each other across y where they stand,
        nearer than their space."""
        a, b, space = self.left, self.right, self.space
        return b.y0 < a.y1 + space and a.y0 < b.y1 + space


def facing(
    tech: Tech, left: Sequence[_Placed], right: _Placed, nearer: int = 0
) -> list[Facing]:
    """Every two shapes, one of a frame of ``left`` and one of ``right``,
    which stands right of them, that placement keeps apart, whose need
    across (`Facing.need`) exceeds ``nearer``: by the rules' space between
    their layers (`spacing.obstacles_of`), implants and wells among them,
    and a MIM capacitor's top plate's projection kept from metal of its
    layer; by a passive row's drawing's clearance, which the other frames'
    shapes keep from its envelope, as rows above and below it keep it
    (`stacking`), the descriptors giving no rules between its markers and
    other layers; and by n+ and p+ implants not overlapping, which no rule
    spaces. Only shapes within reach of each other across are paired: a
    shape left of the other by more than the largest space between their
    layers, less ``nearer``, can't face it across."""
    found: list[Facing] = []
    right_sides = _sides(tech, right)
    for frame in left:
        found += _facing_sides(tech, _sides(tech, frame), right_sides, nearer)
        found += _facing_passives(frame, right, nearer)
    return found


@dataclass(frozen=True)
class _Side:
    """A frame's shapes as `facing` reads them: each obstacle, and each of
    its implants, with its edges (`_edges`) and its rectangle between them
    where the rows stand (`_read`)."""

    obstacles: tuple[tuple[Obstacle, Edges, Rect], ...]
    implants: tuple[tuple[Shape, Edges, Rect], ...]


def _sides(tech: Tech, native: _Placed) -> _Side:
    """``native``'s shapes, a frame's, as `facing` reads them, a top
    plate's projection between the plate's edges."""
    offsets = {r.declaration.name: r.offset for r in native.rows}

    def read(o: Obstacle) -> tuple[Edges, Rect]:
        shape = _projected(tech, native, o) if o.plate else o.shape
        return _read(native, offsets, shape)

    return _Side(
        tuple((o, *read(o)) for o in obstacles_of(tech, list(native.shapes))),
        tuple(
            (s, *_read(native, offsets, s))
            for s in native.shapes
            if s.layer in _IMPLANTS
        ),
    )


def _projected(tech: Tech, native: _Placed, plate: Obstacle) -> Shape:
    """The top plate of ``native``'s whose projection onto a no-straddle
    layer ``plate`` is (`plate_obstacles`)."""
    return next(
        s
        for s in native.shapes
        if s.rect == plate.shape.rect
        and s.net == plate.shape.net
        and any(
            s.layer == rules.plate and plate.shape.layer in rules.no_straddle
            for rules in tech.rules.capacitors
        )
    )


def _read(
    native: _Placed, offsets: Mapping[str, int], shape: Shape
) -> tuple[Edges, Rect]:
    """``shape``'s edges (`_edges`), and its rectangle between them where
    the rows stand at their ``offsets``, by name: the one that the rules
    between frames read, an implant's halfway edge at the farther row's
    reach."""
    edges = _edges(native, shape)
    (low, bottom), (high, top) = edges
    r = shape.rect
    return edges, Rect(
        r.x0, offsets.get(low, 0) + bottom, r.x1, offsets.get(high, 0) + top
    )


def _edges(native: _Placed, shape: Shape) -> Edges:
    """``shape``'s bottom and top, of a frame's (``native``), as the frame's
    rows move apart: each the row that sets it and how far above the row's
    offset it stands (decisions/authored_routing.md, "Frames side by side
    are placed in the one solve, ..."). A shape that a row owns moves with
    it; an implant, a well or a guard ring's tap has the edges that
    stacking and the rings give it (``NativeRows.edges``): the rows that
    its run ends at, the farther row's reach where it meets the other
    implant halfway, the row whose gate contacts cut it, and a ring's tap
    rows where its columns cut it or it is the ring's. A shape with
    neither is refused rather than read from where it stands."""
    r = shape.rect
    owner = native.owners.get(shape)
    if owner is not None:
        offset = next(
            row.offset for row in native.rows if row.declaration.name == owner
        )
        return (owner, r.y0 - offset), (owner, r.y1 - offset)
    known = native.edges.get(shape)
    if known is None:
        raise AssertionError(f"no row owns {shape} or sets its edges")
    return known


def _facing_sides(tech: Tech, left: _Side, right: _Side, nearer: int) -> list[Facing]:
    """The pairs of `facing` that the rules between their layers keep
    apart, and the implants'."""
    found: list[Facing] = []
    by_layer: dict[str, list[tuple[Obstacle, Edges, Rect]]] = {}
    plates: list[tuple[Obstacle, Edges, Rect]] = []
    for item in right.obstacles:
        o = item[0]
        (plates if o.plate else by_layer.setdefault(o.shape.layer, [])).append(item)
    for items in by_layer.values():
        items.sort(key=lambda item: item[2].x0)
    starts = {layer: [r.x0 for _, _, r in items] for layer, items in by_layer.items()}
    widest = {
        layer: max(o.space for o, _, _ in items) for layer, items in by_layer.items()
    }
    for o, rows, a in left.obstacles:
        if o.plate:
            for other, other_rows, b in right.obstacles:
                if (
                    not other.plate
                    and other.shape.layer == o.shape.layer
                    and a.x1 - b.x0 > nearer
                ):
                    found.append(Facing(a, b, 0, rows, other_rows, "left"))
            continue
        for layer, items in by_layer.items():
            between = layer_space(tech, o.shape.layer, layer)
            same = layer == o.shape.layer
            if not between and not same:
                continue
            most = max(between, o.space, widest[layer]) if same else between
            if not most:
                continue
            # Only those that start left of where the largest space reaches.
            for other, other_rows, b in items[
                : bisect_left(starts[layer], a.x1 + most - nearer)
            ]:
                space = max(between, o.space, other.space) if same else between
                if space and a.x1 + space - b.x0 > nearer:
                    found.append(Facing(a, b, space, rows, other_rows))
        for other, other_rows, b in plates:
            if other.shape.layer == o.shape.layer and a.x1 - b.x0 > nearer:
                found.append(Facing(a, b, 0, rows, other_rows, "right"))
    for s, rows, a in left.implants:
        for t, other_rows, b in right.implants:
            if t.layer != s.layer and a.x1 - b.x0 > nearer:
                found.append(Facing(a, b, 0, rows, other_rows))
    return found


def _envelope_edges(row: _PlacedRow) -> Edges:
    """A row's envelope's bottom and top, which move with it."""
    name = row.declaration.name
    return (name, row.envelope.y0 - row.offset), (name, row.envelope.y1 - row.offset)


def _facing_passives(left: _Placed, right: _Placed, nearer: int) -> list[Facing]:
    """The pairs of `facing` that a passive row's drawing's clearance keeps
    apart, its envelope from the other frame's shapes, each where its edges
    put it (`_read`)."""
    found: list[Facing] = []
    ats = [{r.declaration.name: r.offset for r in n.rows} for n in (left, right)]
    for row in left.rows:
        for s in right.shapes if row.clearance else ():
            edges, b = _read(right, ats[1], s)
            if row.envelope.x1 + row.clearance - b.x0 > nearer:
                found.append(
                    Facing(row.envelope, b, row.clearance, _envelope_edges(row), edges)
                )
    for row in right.rows:
        for s in left.shapes if row.clearance else ():
            edges, a = _read(left, ats[0], s)
            if a.x1 + row.clearance - row.envelope.x0 > nearer:
                found.append(
                    Facing(a, row.envelope, row.clearance, edges, _envelope_edges(row))
                )
    return found
