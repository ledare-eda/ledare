"""The contact coverage's check of a finished cell: how far a source or a
drain, and a conductor that the PDK names, run without a contact, in the
sign-off report's findings (ic/ledare/docs/proposals/done/signoff.md,
"Guidelines with a figure").

SKY130's licon.12 bounds a source or drain's width without a licon, 5.7 um,
and li.2 a stretch of li without a licon or an mcon, 10 times its width,
guidelines that no deck checks (NC). The check reads the cell flat, its
children's shapes with its own, each net's shapes on a layer as runs
(`runs`): a stretch of a shape along its axis that no cut reaches, between
two cuts or from an end to the nearest, goes on into each shape of the net
that touches it where no cut reaches the touch, so that a chain of shapes,
an L of li, say, is measured from its nearest cut, through every shape of
it without one; a run's figure is its longest path:

- a source or drain is a `diff` shape with a net, as a channel is one
  without (cell.proto), its axis along its gate, the axis of its side that
  a channel touches, or its longer side where none does, and its cuts those
  to diffusion (a cut whose `below` names `diff`); its run's length counts;
- a conductor's shape's axis is its longer side, and its cuts those to it
  from below or from above; its run's squares count, each piece's length
  over its shape's shorter side.

So a shape that no cut reaches is wholly a run, with those that it
touches. An item is a net and a
layer, the net as the cell names it, a placed block's port by the net that
its instance joins it to and its other nets by their path (`cell.Nets`),
as the electromigration check names its items ("vdd: diff", "X1/mid: li"),
each the worst of its shapes on the layer. Each item that falls short is a
finding, worst first, or, where none does, the one that comes nearest, of
each of the figures; or, where the figures are Ledare's estimate, every
item, so that a block's own figure in its place holds each. The
descriptor's answer says what it holds them to: its figures (`limits`),
the sources' and drains', and each conductor's that it names, none in
Ledare's estimate for a PDK without local interconnect; a hazard that a
deck answers is DRC's, and one that is unchecked the report lists without
a finding.

GF180MCU's DMF.4, a guideline that no deck checks, ranks a column of
contacts across a source or drain region best and a contact at its corner
worst, and its DFM.10 warns that a corner contact raises a drain's
resistance, without a figure; Ledare estimates one in DMF.4's form, the
sources' and drains' alone (ic/ledare/pdk/gf180mcuD_estimates.txtpb),
which the sign-off checks' action fills the answer from
(ic/ledare/pdk/check_estimates.py)."""

from __future__ import annotations

import heapq
from collections.abc import Callable, Iterable, Sequence
from dataclasses import dataclass

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout.cell import Cell, Nets, Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.signoff import report_pb2
from ic.ledare.pdk import pdk_pb2, signoff_pb2

HAZARD = "contact_coverage"

# The layer of a transistor's diffusion, its source and drain with a net,
# its channel without (cell.proto).
DIFFUSION = "diff"


def _gate_along_y(shape: Rect, channels: Sequence[Rect]) -> bool:
    """Whether the gate of the source or drain `shape` runs along y: a
    channel touches its left or right side; else along x, where one touches
    its bottom or top; else its longer side's axis."""
    for c in channels:
        beside_y = c.y0 < shape.y1 and shape.y0 < c.y1
        beside_x = c.x0 < shape.x1 and shape.x0 < c.x1
        if beside_y and (c.x1 == shape.x0 or c.x0 == shape.x1):
            return True
        if beside_x and (c.y1 == shape.y0 or c.y0 == shape.y1):
            return False
    return shape.height >= shape.width


@dataclass(frozen=True)
class Run:
    """The widest stretch of a run of touching shapes of one net and layer
    that no cut reaches, along their axes, in nm and in squares, each piece
    over its shape's width, and where its middle is."""

    length: float
    squares: float
    x: float
    y: float


def runs(
    shapes: Sequence[Rect],
    cuts: Sequence[Rect],
    along_y: Sequence[bool],
    by_squares: bool,
) -> list[Run]:
    """Each run of `shapes`, one net's on one layer, that no cut reaches:
    a stretch of a shape between `cuts`, or from an end to the nearest,
    along its axis (`along_y`, a shape's), on into each shape that it
    touches where no cut reaches the touch, so that a chain of shapes is
    measured from its nearest cut, through the shapes without one; each
    run by its widest stretch, the longest of its shortest paths, in squares
    where `by_squares`, else in length, which is the whole shape for one
    that no cut reaches. A piece's squares are its length over its shape's
    width across its axis."""
    spans: list[list[tuple[float, float]]] = []
    for r, y in zip(shapes, along_y, strict=True):
        low, high = (r.y0, r.y1) if y else (r.x0, r.x1)
        reached: list[tuple[float, float]] = []
        for c in sorted(
            ((c.y0, c.y1) if y else (c.x0, c.x1)) for c in cuts if c.overlaps(r)
        ):
            a, b = max(c[0], low), min(c[1], high)
            if reached and a <= reached[-1][1]:
                reached[-1] = (reached[-1][0], max(reached[-1][1], b))
            else:
                reached.append((a, b))
        spans.append(reached)

    def position(i: int, x: float, y: float) -> float:
        r = shapes[i]
        return min(max(y, r.y0), r.y1) if along_y[i] else min(max(x, r.x0), r.x1)

    def reached(i: int, p: float) -> bool:
        return any(a < p < b for a, b in spans[i])

    points: list[set[float]] = [set() for _ in shapes]
    joins: list[tuple[tuple[int, float], tuple[int, float]]] = []
    for i, a in enumerate(shapes):
        for j in range(i):
            b = shapes[j]
            if not a.touches(b):
                continue
            x = (max(a.x0, b.x0) + min(a.x1, b.x1)) / 2
            y = (max(a.y0, b.y0) + min(a.y1, b.y1)) / 2
            pi, pj = position(i, x, y), position(j, x, y)
            if reached(i, pi) or reached(j, pj):
                continue
            points[i].add(pi)
            points[j].add(pj)
            joins.append(((i, pi), (j, pj)))
    ids: dict[tuple[int, float], int] = {}
    where: list[tuple[float, float]] = []
    edges: list[list[tuple[int, float, float]]] = []

    def node(i: int, p: float) -> int:
        if (i, p) not in ids:
            r = shapes[i]
            ids[i, p] = len(where)
            middle = (r.x0 + r.x1) / 2 if along_y[i] else (r.y0 + r.y1) / 2
            where.append((middle, p) if along_y[i] else (p, middle))
            edges.append([])
        return ids[i, p]

    def link(u: int, v: int, length: float, squares: float) -> None:
        edges[u].append((v, length, squares))
        edges[v].append((u, length, squares))

    for i, r in enumerate(shapes):
        low, high = (r.y0, r.y1) if along_y[i] else (r.x0, r.x1)
        width = r.width if along_y[i] else r.height
        start = low
        for a, b in [*spans[i], (high, high)]:
            if a > start:
                stops = sorted({start, a} | {p for p in points[i] if start < p < a})
                for p, q in zip(stops, stops[1:], strict=False):
                    link(node(i, p), node(i, q), q - p, (q - p) / width)
            start = max(start, b)
    for (i, pi), (j, pj) in joins:
        link(node(i, pi), node(j, pj), 0.0, 0.0)
    found: list[Run] = []
    seen: set[int] = set()
    for first in range(len(where)):
        if first in seen:
            continue
        part = {first}
        queue = [first]
        while queue:
            for v, _, _ in edges[queue.pop()]:
                if v not in part:
                    part.add(v)
                    queue.append(v)
        seen |= part
        best = (-1.0, 0.0, 0.0, first, first)
        for u in sorted(part):
            for v, (length, squares) in _farthest(u, edges, by_squares).items():
                key = squares if by_squares else length
                if key > best[0]:
                    best = (key, length, squares, u, v)
        _, length, squares, u, v = best
        (xu, yu), (xv, yv) = where[u], where[v]
        found.append(Run(length, squares, (xu + xv) / 2, (yu + yv) / 2))
    return found


def _farthest(
    start: int,
    edges: Sequence[Sequence[tuple[int, float, float]]],
    by_squares: bool,
) -> dict[int, tuple[float, float]]:
    """Each node's length and squares from `start` along its shortest path,
    in squares where `by_squares`, else in length, in its run of `edges`."""
    done: dict[int, tuple[float, float]] = {}
    queue = [(0.0, 0.0, 0.0, start)]
    while queue:
        _, length, squares, u = heapq.heappop(queue)
        if u in done:
            continue
        done[u] = (length, squares)
        for v, dl, ds in edges[u]:
            if v not in done:
                key = squares + ds if by_squares else length + dl
                heapq.heappush(queue, (key, length + dl, squares + ds, v))
    return done


def findings(
    cell: Cell,
    package: circuit_pb2.Package,
    descriptor: pdk_pb2.Pdk,
    hazard: signoff_pb2.ContactCoverage,
    *,
    every: bool = False,
) -> list[report_pb2.SignoffFinding]:
    """The contact coverage's findings of finished `cell`, whose modules
    `package` has, on the PDK of `descriptor`, by its cuts: of the sources and
    drains, and of each conductor that the figures name, each item that falls
    short, worst first, or, where none does, the one that comes nearest, or,
    with `every`, as where the figures are Ledare's estimate, every item;
    none where the PDK doesn't answer the hazard by its figures."""
    if hazard.WhichOneof("answer") != "limits":
        return []
    rules = hazard.limits
    nets = Nets(cell, package)
    by_layer: dict[str, list[tuple[str, Shape]]] = {}
    for path, shape in cell.flat():
        by_layer.setdefault(shape.layer, []).append((path, shape))

    def rects(layers: Iterable[str]) -> list[Rect]:
        return [s.rect for layer in layers for _, s in by_layer.get(layer, [])]

    found: list[report_pb2.SignoffFinding] = []
    diffusion = [(p, s) for p, s in by_layer.get(DIFFUSION, []) if s.net]
    if diffusion:
        channels = [s.rect for _, s in by_layer.get(DIFFUSION, []) if not s.net]
        cuts = rects(c.name for c in descriptor.layout.cuts if DIFFUSION in c.below)
        measured = _measure(
            nets,
            DIFFUSION,
            diffusion,
            cuts,
            lambda r: _gate_along_y(r, channels),
            by_squares=False,
        )
        found += _ranked(
            {item: (run, run.length / 1000) for item, run in measured.items()},
            rules.diffusion_without_contact_nm / 1000,
            "um",
            "",
            hazard,
            every,
        )
    for conductor in rules.conductors:
        cuts = rects(
            c.name
            for c in descriptor.layout.cuts
            if conductor.layer in c.below or c.above == conductor.layer
        )
        measured = _measure(
            nets,
            conductor.layer,
            by_layer.get(conductor.layer, []),
            cuts,
            lambda r: r.height >= r.width,
            by_squares=True,
        )
        found += _ranked(
            {item: (run, run.squares) for item, run in measured.items()},
            conductor.at_most_squares,
            "squares",
            f"over the {conductor.layer}'s width",
            hazard,
            every,
        )
    return found


def _measure(
    nets: Nets,
    layer: str,
    shapes: Sequence[tuple[str, Shape]],
    cuts: Sequence[Rect],
    along_y: Callable[[Rect], bool],
    by_squares: bool,
) -> dict[str, Run]:
    """The widest run without a cut (`runs`) of each net's `shapes` on
    `layer`, flat, each with the path of the cell that holds it, by the net
    and the layer as an item names them."""
    by_item: dict[str, list[Rect]] = {}
    for path, shape in shapes:
        item = f"{nets.net(path, shape.net)}: {layer}"
        by_item.setdefault(item, []).append(shape.rect)
    measured: dict[str, Run] = {}
    for item, rects in by_item.items():
        found = runs(rects, cuts, [along_y(r) for r in rects], by_squares)
        if found:
            measured[item] = max(
                found, key=lambda run: run.squares if by_squares else run.length
            )
    return measured


def _ranked(
    measured: dict[str, tuple[Run, float]],
    limit: float,
    unit: str,
    context: str,
    hazard: signoff_pb2.ContactCoverage,
    every: bool,
) -> list[report_pb2.SignoffFinding]:
    """The findings of `measured`, each item's widest stretch and its value
    in `unit`, against `limit`: those that fall short, worst first, or the
    one that comes nearest, or, with `every`, each, worst first."""
    ranked = sorted(
        (
            report_pb2.SignoffFinding(
                hazard=HAZARD,
                item=item,
                x_um=reach.x / 1000,
                y_um=reach.y / 1000,
                value=value,
                limit=limit,
                ratio=value / limit,
                unit=unit,
                source=hazard.source,
                guideline=hazard.guideline,
                context=context,
            )
            for item, (reach, value) in measured.items()
        ),
        key=lambda f: (-f.ratio, f.item),
    )
    if every:
        return ranked
    falling = [f for f in ranked if f.ratio > 1]
    return falling or ranked[:1]
