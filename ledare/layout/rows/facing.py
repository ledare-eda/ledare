"""Which shapes of frames of native rows side by side face each other, and
the space that placement keeps between them across (`facing`): what the
rows' placement reads to place a frame beside the frames before it
(native.py, `place_frames`), and the routing lowering to hold the frames
apart in its solve (decisions/routing.md, "Frames side by side
are placed in the one solve, ..."). It reads of each frame's rows only
what `_Placed` says, which the placement's `NativeRows` and the lowering's
own rows both are, so that the lowering reads it apart from the placement.

The facing is the crate `placed`'s (rows/facing.rs), which this calls
through ledare.layout._core with each frame's rows, shapes, and each
shape's owner and edges as the frame's mappings give them; `Facing` is
Python's value, whose `need` and `faces` the Rust copies, as mirrored_test
holds them.
"""

from __future__ import annotations

from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from typing import Literal, Protocol

from ledare.layout import _core
from ledare.layout.cell import Shape
from ledare.layout.geometry import Rect
from ledare.layout.tech import Tech

# A shape's bottom and top as frames side by side read them (`_edges`):
# each the row that sets it, by name, and how far above the row's offset it
# stands.
Edges = tuple[tuple[str, int], tuple[str, int]]


class _PlacedRow(Protocol):
    """What `facing` reads of a row as placed (the placement's
    `NativeRow`, or the lowering's own `Row`): its name, by which the shapes
    that it owns name it (`_Placed.owners`), how far up it was moved from
    its own coordinates (``offset``), its envelope, and a passive row's
    drawing's clearance, 0 for other rows."""

    @property
    def name(self) -> str: ...

    @property
    def offset(self) -> int: ...

    @property
    def envelope(self) -> Rect: ...

    @property
    def clearance(self) -> int: ...


class _Placed(Protocol):
    """What `facing` reads of a frame's rows as placed (the placement's
    `NativeRows`, or the lowering's own `Rows`): the rows, every shape that they draw, the row that owns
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
    (`stacking`): a resistor's every shape, the descriptors giving no rules
    between its markers and other layers, a capacitor's their shapes on its
    bottom plate's layer alone, whose space from other metal of its layer
    the clearance is, its top plates kept from the layers that they mustn't
    straddle by their projections; and by n+ and p+ implants not
    overlapping, which no rule spaces. Only shapes within reach of each
    other across are paired: a
    shape left of the other by more than the largest space between their
    layers, less ``nearer``, can't face it across. A shape is read where
    its edges put it: a shape that a row owns moves with the row; an
    implant, a well or a guard ring's tap has the edges that stacking and
    the rings give it (``edges``); a shape with neither is an
    AssertionError."""
    found = _core.facing(
        tech._core,
        tech.least_rows,
        [_frame(f) for f in left],
        _frame(right),
        nearer,
    )
    return [
        Facing(Rect(*a), Rect(*b), space, low, high, _PLATES[plate])
        for a, b, space, low, high, plate in found
    ]


# Which of two facing shapes is a top plate's projection, as the Rust names
# it (`Facing.plate`).
_PLATES: dict[str, Literal["", "left", "right"]] = {
    "": "",
    "left": "left",
    "right": "right",
}


def clearance(tech: Tech, left: Sequence[_Placed], right: _Placed) -> int:
    """How far the frame ``right`` must move right to keep the rules from
    the frames ``left`` of it, as placement places it (`facing`): shapes
    nearer each other across y than their space keep it across x; a MIM
    capacitor's top plate's projection is kept from metal of its layer that
    overlaps it, but where the metal encloses it whole."""
    return _core.frames_clearance(
        tech._core, tech.least_rows, [_frame(f) for f in left], _frame(right)
    )


def _frame(
    native: _Placed,
) -> tuple[
    list[tuple[str, int, Rect, int]],
    Sequence[Shape],
    list[str | None],
    list[Edges | None],
]:
    """A frame as the Rust reads it: its rows' names, offsets, envelopes
    and clearances, its shapes, and of each shape its owner and its edges
    as the frame's mappings give them, None where they give none."""
    shapes = native.shapes
    owners, edges = native.owners, native.edges
    return (
        [(r.name, r.offset, r.envelope, r.clearance) for r in native.rows],
        shapes,
        [owners.get(s) for s in shapes],
        [edges.get(s) for s in shapes],
    )
