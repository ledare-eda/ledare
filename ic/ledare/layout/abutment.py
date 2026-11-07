"""The boundary rule of a cell drawn to abut its neighbours.

A parent may place two cells edge to edge, with nothing between them, so
that their rails continue from one into the other and their pins meet,
without routing between them. That is only clean if every shape that is
not meant to meet the neighbour keeps a margin from the shared edge (half
its layer's spacing, or more for a shape that needs more space than that
around it): two such shapes, one in each cell, are then at least the
spacing apart. The shapes that are meant to meet a neighbour's may
reach the edge: a wire that the routing ends there and exports (a
picture's arrow to a port, a strap from edge to edge) or that takes a rail
on to it, and a pin of a port that the schematic joins at that edge.

A cell states on which sides it abuts its neighbours (`Layout.abut`); the
rule holds there only. The lowering of authored routing keeps the margin
when it places the edges that its wires reach (`margins`), and
`Layout.finish` checks the drawn cell (`crowded`). Rules between two
layers (an n-well and diffusion of the other type) are left to DRC: half
of each layer's own spacing covers them on both PDKs.
"""

from __future__ import annotations

from collections.abc import Collection, Iterable, Mapping, Sequence

from ic.ledare.layout.cell import Pin, Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.rows.declarations import Edge
from ic.ledare.layout.spacing import layer_space, obstacles_of
from ic.ledare.layout.tech import Tech

SIDES: tuple[Edge, ...] = ("top", "bottom", "left", "right")


def margins(tech: Tech, shapes: Sequence[Shape]) -> list[int]:
    """How far each of `shapes` keeps from an edge where the cell abuts a
    neighbour, in order, on the grid: far enough that a neighbour's shape
    across the edge, keeping its own margin, is as far from it as the
    rules want (`spacing.obstacles_of`). A shape that needs no more than
    its layer's spacing keeps half of it; one that needs more (wide metal;
    a MIM capacitor's bottom plate, which `shapes` shows under its top
    plate) keeps what it needs less the half that a neighbour's narrow
    shape keeps. 0 on a layer that has no spacing (markers)."""
    halves = [_half(tech, shape.layer) for shape in shapes]
    spaced = [shape for shape, half in zip(shapes, halves) if half]
    needs = iter(o.space for o in obstacles_of(tech, spaced))
    return [
        tech.snap_up(max(half, next(needs) - half)) if half else 0 for half in halves
    ]


def _half(tech: Tech, layer: str) -> int:
    """Half `layer`'s spacing, on the grid, its drawn space on a metal
    (`Tech.drawn_space`), as two cells' shapes across the edge are two
    nets' that the layout places; 0 if it has none."""
    try:
        space = layer_space(tech, layer, layer)
    except ValueError:
        return 0
    if layer in tech.metals:
        space = tech.drawn_space(layer)
    return tech.snap_up(-(-space // 2))


def reach(rect: Rect, side: Edge) -> int:
    """How far `rect` reaches toward `side`: its y1 for the top, its x0 for
    the left, and so on."""
    return {"top": rect.y1, "bottom": rect.y0, "left": rect.x0, "right": rect.x1}[side]


def edge_shapes(
    meeting: Iterable[tuple[Edge, Shape]],
    pins: Sequence[Pin],
    edges: Mapping[str, Edge],
) -> dict[Edge, list[Shape]]:
    """The shapes that may reach each edge: the wires that the routing
    ended there to meet a neighbour's (`meeting`, by side: exported, or a
    rail taken on to the edge), and the pins of the ports that the
    schematic joins at an edge."""
    found: dict[Edge, list[Shape]] = {side: [] for side in SIDES}
    for side, shape in meeting:
        found[side].append(shape)
    for pin in pins:
        edge = edges.get(pin.net)
        if edge is not None:
            found[edge].append(Shape(pin.layer, pin.rect, pin.net))
    return found


def _along(rect: Rect, side: Edge) -> tuple[int, int]:
    """`rect`'s extent along an edge on `side`."""
    if side in ("top", "bottom"):
        return rect.x0, rect.x1
    return rect.y0, rect.y1


def crowded(
    tech: Tech,
    shapes: Sequence[Shape],
    box: Rect,
    sides: Collection[Edge],
    allowed: Mapping[Edge, Sequence[Shape]],
) -> list[str]:
    """The shapes of a cell that spans `box` that come closer to one of
    `sides` than their `margin`, but for those that `allowed` lets reach
    that side: a shape that lies along an allowed shape of its layer and
    net that reaches the edge, within its extent along the edge."""
    problems: list[str] = []
    kept = margins(tech, shapes)
    for side in SIDES:
        if side not in sides:
            continue
        edge = reach(box, side)
        meeting = [s for s in allowed.get(side, ()) if reach(s.rect, side) == edge]
        for shape, keep in zip(shapes, kept):
            if not keep:
                continue
            distance = abs(edge - reach(shape.rect, side))
            if distance >= keep:
                continue
            lo, hi = _along(shape.rect, side)
            if any(
                s.layer == shape.layer
                and s.net == shape.net
                and _along(s.rect, side)[0] <= lo
                and hi <= _along(s.rect, side)[1]
                for s in meeting
            ):
                continue
            net = f", {shape.net}" if shape.net else ""
            problems.append(
                f"{shape.layer} ({shape.rect.x0 / 1000:g}, {shape.rect.y0 / 1000:g})-"
                f"({shape.rect.x1 / 1000:g}, {shape.rect.y1 / 1000:g}) um{net} is "
                f"{distance / 1000:g} um from the cell's {side} edge, where the cell "
                f"abuts its neighbours (Layout.abut): it keeps {keep / 1000:g} um, "
                "half its layer's spacing or what it needs beyond the half that a "
                "neighbour's shape keeps, unless the routing ends it at that edge "
                "as a pin or a rail, or it is the pin of a port that the schematic "
                "joins there"
            )
    return problems
