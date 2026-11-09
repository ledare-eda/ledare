"""The mesh of a piece of a net's metal on a layer, its shapes that
overlap or share a stretch of edge (`meshed`, `Mesh`): the union of its
shapes as cells on the grid of the lines through every shape's edge and
every edge of the cuts that join it to another layer, its own and no other
piece's, so that no cell straddles an edge, each piece of metal counts
once, each cut covers whole cells and metal elsewhere adds no line,
refined within bounds of size and aspect (`MESH_SIZE`, `MESH_ASPECT`);
the faces between neighbouring cells; and the cross-sections, the runs of
faces along each grid line from edge to edge of the union. And the two
shapes that overlap only at a corner, narrowly, where the metal narrows
along a diagonal that no cross-section crosses (`narrow_corners`)."""

from __future__ import annotations

import math
from collections import defaultdict
from collections.abc import Iterator, Sequence
from dataclasses import dataclass
from typing import Literal

import numpy as np
import numpy.typing as npt

from ic.ledare.layout.geometry import Rect
from ic.ledare.signoff.electromigration.shapes import Index

# The axis of a grid line of a layer's mesh: "x" for a line x = const,
# which the current along x crosses; "y" for a line y = const.
Axis = Literal["x", "y"]


# The bounds of a mesh's cells: none longer, either way, than its layer's
# least width times MESH_SIZE (or its narrowest shape's, on a layer whose
# descriptor gives none), nor more than MESH_ASPECT times as long as it is
# wide. Halved, they move each of today's blocks' worst figures by at most
# 0.015 of its limit, and those at 0.1 of it or more by up to 2.7 %
# (decisions/verification.md, "Each net's current is split over a mesh of
# its drawn metal ...").
MESH_SIZE = 1.0
MESH_ASPECT = 3.0


@dataclass
class Mesh:
    """A piece of a net's metal on a layer, the union of its shapes, as
    cells: the grid of the lines through every shape's edges and the edges
    of the cuts that join it to another layer, so that no cell straddles an
    edge and a cut covers whole cells, each interval between them split so
    that none is longer than `size`; each grid rectangle inside the union a
    block, split along its longer side into cells no more than `aspect`
    times as long as they are wide. Neighbouring cells share a face, of
    their shared edge's length over the distance between their centres;
    the faces on each grid line, in runs from edge to edge of the union,
    are its cross-sections."""

    xs: npt.NDArray[np.float64]
    ys: npt.NDArray[np.float64]
    # Each block inside the union, (i, j) for the rectangle from xs[i] and
    # ys[j], to its first cell and how many cells along x and along y.
    blocks: dict[tuple[int, int], tuple[int, int, int]]
    cells: list[tuple[float, float, float, float]]
    # Each face: its cells, left or below first, and its factor.
    a: list[int]
    b: list[int]
    factor: list[float]
    # Each cross-section: its line's axis and place, its span, and its
    # faces.
    sections: list[tuple[Axis, float, float, float, list[int]]]

    def _ranges(
        self, low: float, high: float, lines: npt.NDArray[np.float64], closed: bool
    ) -> range:
        if closed:
            first = int(np.searchsorted(lines, low, side="left")) - 1
            last = int(np.searchsorted(lines, high, side="right"))
        else:
            first = int(np.searchsorted(lines, low, side="right")) - 1
            last = int(np.searchsorted(lines, high, side="left"))
        return range(max(first, 0), min(last, len(lines) - 1))

    def _cells_in(
        self, x0: float, y0: float, x1: float, y1: float, closed: bool
    ) -> list[int]:
        found: list[int] = []
        for i in self._ranges(x0, x1, self.xs, closed):
            for j in self._ranges(y0, y1, self.ys, closed):
                block = self.blocks.get((i, j))
                if block is None:
                    continue
                first, p, q = block
                for k in range(first, first + p * q):
                    cx0, cy0, cx1, cy1 = self.cells[k]
                    if closed:
                        inside = cx0 <= x1 and x0 <= cx1 and cy0 <= y1 and y0 <= cy1
                    else:
                        inside = cx0 < x1 and x0 < cx1 and cy0 < y1 and y0 < cy1
                    if inside:
                        found.append(k)
        return found

    def at(self, x: float, y: float) -> list[int]:
        """The cells whose closed rectangles hold (x, y)."""
        return self._cells_in(x, y, x, y, True)

    def over(self, rect: Rect) -> list[int]:
        """The cells that `rect` overlaps."""
        return self._cells_in(rect.x0, rect.y0, rect.x1, rect.y1, False)


def _edges(
    spans: Sequence[tuple[int, int]], cuts: Sequence[tuple[int, int]]
) -> list[int]:
    """The ends of `spans`, and those of `cuts` between them, sorted."""
    ends = {e for span in spans for e in span}
    low, high = min(ends), max(ends)
    return sorted(ends | {e for cut in cuts for e in cut if low < e < high})


def _lines(edges: Sequence[int], size: float) -> npt.NDArray[np.float64]:
    """`edges`, sorted, with each interval between them split evenly so
    that none is longer than `size`."""
    found: list[float] = []
    for e0, e1 in zip(edges, edges[1:]):
        n = max(1, math.ceil((e1 - e0) / size))
        found += [e0 + (e1 - e0) * k / n for k in range(n)]
    return np.array(found + [float(edges[-1])])


def meshed(
    rects: Sequence[Rect], size: float, aspect: float, cuts: Sequence[Rect] = ()
) -> Mesh:
    """The mesh of the union of `rects` (`Mesh`), the edges of `cuts`, the
    cuts that join it to another layer, among its grid lines."""
    xs = _lines(
        _edges([(r.x0, r.x1) for r in rects], [(c.x0, c.x1) for c in cuts]), size
    )
    ys = _lines(
        _edges([(r.y0, r.y1) for r in rects], [(c.y0, c.y1) for c in cuts]), size
    )
    inside = np.zeros((len(xs) - 1, len(ys) - 1), dtype=bool)
    for r in rects:
        i0, i1 = np.searchsorted(xs, [r.x0, r.x1])
        j0, j1 = np.searchsorted(ys, [r.y0, r.y1])
        inside[i0:i1, j0:j1] = True
    mesh = Mesh(xs, ys, {}, [], [], [], [], [])
    for i, j in zip(*np.nonzero(inside)):
        i, j = int(i), int(j)
        w, h = xs[i + 1] - xs[i], ys[j + 1] - ys[j]
        p = math.ceil(w / (aspect * h)) if w > aspect * h else 1
        q = math.ceil(h / (aspect * w)) if h > aspect * w else 1
        mesh.blocks[(i, j)] = (len(mesh.cells), p, q)
        for s in range(p):
            for t in range(q):
                mesh.cells.append(
                    (
                        xs[i] + w * s / p,
                        ys[j] + h * t / q,
                        xs[i] + w * (s + 1) / p,
                        ys[j] + h * (t + 1) / q,
                    )
                )
        first = len(mesh.cells) - p * q
        for s in range(p):
            for t in range(q):
                k = first + s * q + t
                if s + 1 < p:
                    _face(mesh, k, k + q, (h / q) / (w / p))
                if t + 1 < q:
                    _face(mesh, k, k + 1, (w / p) / (h / q))
    runs: dict[tuple[Axis, int], list[tuple[float, float, int]]] = defaultdict(list)
    for (i, j), (first, p, q) in mesh.blocks.items():
        right = mesh.blocks.get((i + 1, j))
        if right is not None:
            # Across the line x = xs[i + 1]: this block's last column of
            # cells, and the right block's first.
            w0, w1 = xs[i + 1] - xs[i], xs[i + 2] - xs[i + 1]
            gap = (w0 / p + w1 / right[1]) / 2
            left_cells = [
                (first + (p - 1) * q + t, ys[j], ys[j + 1], q, t) for t in range(q)
            ]
            right_cells = [
                (right[0] + t, ys[j], ys[j + 1], right[2], t) for t in range(right[2])
            ]
            for face, low, high in _overlaps(mesh, left_cells, right_cells, gap):
                runs[("x", i + 1)].append((low, high, face))
        above = mesh.blocks.get((i, j + 1))
        if above is not None:
            h0, h1 = ys[j + 1] - ys[j], ys[j + 2] - ys[j + 1]
            gap = (h0 / q + h1 / above[2]) / 2
            lower = [(first + s * q + q - 1, xs[i], xs[i + 1], p, s) for s in range(p)]
            upper = [
                (above[0] + s * above[2], xs[i], xs[i + 1], above[1], s)
                for s in range(above[1])
            ]
            for face, low, high in _overlaps(mesh, lower, upper, gap):
                runs[("y", j + 1)].append((low, high, face))
    for (axis, line), faces in sorted(runs.items()):
        place = float(xs[line] if axis == "x" else ys[line])
        faces.sort()
        span: list[tuple[float, float, int]] = []
        for face in faces:
            if span and face[0] > span[-1][1] + 1e-6:
                mesh.sections.append(
                    (axis, place, span[0][0], span[-1][1], [f[2] for f in span])
                )
                span = []
            span.append(face)
        mesh.sections.append(
            (axis, place, span[0][0], span[-1][1], [f[2] for f in span])
        )
    return mesh


def narrow_corners(rects: Sequence[Rect]) -> Iterator[tuple[Rect, Rect, Rect]]:
    """Each two of `rects` that overlap only at a corner, narrowly, with
    their overlap: staggered along both axes, so that neither reaches
    across the other either way, their union has two concave corners
    facing each other across the overlap, and the metal narrows to the
    overlap's diagonal, between them, which no cross-section on the grid's
    lines crosses; where that diagonal is narrower than either rectangle's
    least side, so that their own cross-sections don't bound it. Another
    shape that fills a corner doesn't change it."""
    index = Index()
    for k, rect in enumerate(rects):
        index.add(k, rect)
    for k, a in enumerate(rects):
        for j in index.near(a):
            if j <= k:
                continue
            b = rects[j]
            x0, x1 = max(a.x0, b.x0), min(a.x1, b.x1)
            y0, y1 = max(a.y0, b.y0), min(a.y1, b.y1)
            if x1 <= x0 or y1 <= y0:
                continue
            w, h = x1 - x0, y1 - y0
            if w >= min(a.width, b.width) or h >= min(a.height, b.height):
                continue
            if math.hypot(w, h) < min(a.width, a.height, b.width, b.height):
                yield a, b, Rect(x0, y0, x1, y1)


def _face(mesh: Mesh, a: int, b: int, factor: float) -> int:
    mesh.a.append(a)
    mesh.b.append(b)
    mesh.factor.append(factor)
    return len(mesh.a) - 1


def _overlaps(
    mesh: Mesh,
    first: Sequence[tuple[int, float, float, int, int]],
    second: Sequence[tuple[int, float, float, int, int]],
    gap: float,
) -> list[tuple[int, float, float]]:
    """The faces between two blocks' cells along their shared edge, each
    cell given as (its index, the edge's ends, how many cells divide the
    edge, which one it is): a face for each pair whose stretches of the
    edge overlap, of their overlap over `gap`, the distance between their
    centres across the edge; with the stretch of each."""
    found: list[tuple[int, float, float]] = []
    for k, low, high, n, t in first:
        a0 = low + (high - low) * t / n
        a1 = low + (high - low) * (t + 1) / n
        for m, low2, high2, n2, t2 in second:
            b0 = low2 + (high2 - low2) * t2 / n2
            b1 = low2 + (high2 - low2) * (t2 + 1) / n2
            shared = min(a1, b1) - max(a0, b0)
            if shared > 0:
                face = _face(mesh, k, m, shared / gap)
                found.append((face, max(a0, b0), min(a1, b1)))
    return found
