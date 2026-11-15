"""What the solve places: a shape as edges that are variables of the solve
plus offsets (`Expr`, `Footprint`), a wire's width, and the extent of a
lowering's solve; and a distance in whole nm from its square
(`rounded_root`)."""

from __future__ import annotations

import math
from collections.abc import Mapping, Sequence
from dataclasses import dataclass

from ic.ledare.layout.cell import Shape
from ic.ledare.layout.errors import LayoutError
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.routing.graph import Segment
from ic.ledare.layout.routing.lowering.constraints import Constraints, in_64_bits
from ic.ledare.layout.routing.lowering.failures import um as um
from ic.ledare.layout.tech import Tech


def rounded_root(square: int) -> int:
    """The root of ``square``, a distance's square in nm², to the nearest
    whole nm, by integers, exactly, as no root of a whole square is a half.
    For every root below 2^25 nm it is Python's `round` of the float root,
    which it replaces, as the float's error there is less than the root's
    distance from a half; past it, where no layout reaches, the float's can
    differ, and this is the exact one (proposals/lowering_in_rust.md,
    "Exactness"). The crate `placing` has its copy."""
    root = math.isqrt(square)
    return root + (square - root * root > root)


@dataclass(frozen=True)
class Expr:
    variable: str
    offset: int = 0

    def value(self, coordinates: Mapping[str, int]) -> int:
        return coordinates[self.variable] + self.offset


@dataclass(frozen=True)
class Footprint:
    owner: str
    layer: str
    net: str
    x0: Expr
    y0: Expr
    x1: Expr
    y1: Expr
    joins: frozenset[str] = frozenset()
    # For a fill, the routing objects whose shapes it joins, which a lack
    # of its proof names, so that an order between them and what it lacks
    # apart from can give the fill room (`_check_separation`).
    of: tuple[str, ...] = ()

    def shape(self, coordinates: Mapping[str, int]) -> Shape:
        """The shape that it is at ``coordinates``: refused at its first
        edge, of its left, bottom, right and top, past the 64 bits in which
        a shape holds its rectangle, as no message holds it and neither
        GDSII nor the decks take it (decisions/authored_routing.md, "The
        lowering's requests and its results ... are messages ...")."""
        edges = (
            self.x0.value(coordinates),
            self.y0.value(coordinates),
            self.x1.value(coordinates),
            self.y1.value(coordinates),
        )
        for side, edge in zip(("left", "bottom", "right", "top"), edges, strict=True):
            if not in_64_bits(edge):
                raise LayoutError(
                    f"{self.layer} ({self.net}) of {self.owner}: its {side} edge at "
                    f"{edge} nm, past the 64 bits in which a shape holds its rectangle"
                )
        return Shape(self.layer, Rect(*edges), self.net)


def at(owner: str, point: str, shape: Shape, joins: frozenset[str]) -> Footprint:
    r = shape.rect
    return Footprint(
        owner,
        shape.layer,
        shape.net,
        Expr(point + ".x", r.x0),
        Expr(point + ".y", r.y0),
        Expr(point + ".x", r.x1),
        Expr(point + ".y", r.y1),
        joins,
    )


def fixed(owner: str, shape: Shape) -> Footprint:
    r = shape.rect
    return Footprint(
        owner,
        shape.layer,
        shape.net,
        Expr("$zero", r.x0),
        Expr("$zero", r.y0),
        Expr("$zero", r.x1),
        Expr("$zero", r.y1),
    )


def moving(
    proofs: Constraints,
    owner: str,
    shape: Shape,
    shape_rows: Mapping[Shape, str],
    rows_at: Mapping[str, int],
    shape_frames: Mapping[Shape, str],
) -> Footprint:
    """``shape`` where it is, but moving with its native row across the rows
    where ``proofs`` don't pin the row, and with its frame across the frames
    where they don't pin the frame."""
    row = shape_rows.get(shape)
    frame = shape_frames.get(shape)
    if row is not None and row in proofs.pinned:
        row = None
    if frame is not None and frame in proofs.pinned:
        frame = None
    if row is None and frame is None:
        return fixed(owner, shape)
    r = shape.rect
    up = rows_at[row] if row is not None else 0
    across = rows_at[frame] if frame is not None else 0
    return Footprint(
        owner,
        shape.layer,
        shape.net,
        Expr(frame or "$zero", r.x0 - across),
        Expr(row or "$zero", r.y0 - up),
        Expr(frame or "$zero", r.x1 - across),
        Expr(row or "$zero", r.y1 - up),
    )


def wide(tech: Tech, segment: Segment) -> int:
    """A segment's width: its own, or its layer's least, rounded up to an
    even number of grid steps, so that it is centred on its points."""
    wide = segment.width or tech.width(segment.layer)
    return -(-wide // (2 * tech.grid)) * 2 * tech.grid


def wide_space(tech: Tech, layer: str, width: int, what: str) -> int:
    """The space that ``layer``'s metal ``width`` wide keeps
    (`Tech.wide_space`), ``what`` that metal: refused where the width passes
    the 64 bits in which the rules take it, before they take it, a value
    derived from the request that the lowering doesn't take
    (decisions/authored_routing.md, "The lowering's requests and its results
    ... are messages ...")."""
    if not in_64_bits(width):
        raise LayoutError(
            f"{what}: {width} nm wide, past the 64 bits in which the rules take a width"
        )
    return tech.wide_space(layer, width)


def big(shapes: Sequence[Shape]) -> int:
    """More than any distance between two coordinates of a lowering's solve:
    the extent of what it draws on (``shapes``, what was drawn before it and
    the pins), twice round, and 0.1 mm."""
    if not shapes:
        return 100_000
    box = Rect.bounding(s.rect for s in shapes)
    return 2 * (box.width + box.height) + 100_000


def static_width(f: Footprint) -> int:
    """A footprint's narrowest extent that the solve doesn't move: a wire's
    width (its length is free), a pad's size. 0 if it has none."""
    sizes = [
        high.offset - low.offset
        for low, high in ((f.x0, f.x1), (f.y0, f.y1))
        if low.variable == high.variable
    ]
    return min(sizes, default=0)
