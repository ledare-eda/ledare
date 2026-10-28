"""The electromigration check: the current in each of a layout's wires and
cuts, at the DC states that the block's spec declares, against the PDK's
limits at the junction temperature that its use states
(ic/ledare/docs/proposals/electromigration.md).

The currents are each device's at each DC state (`@operating_point`),
simulated with the block's schematic under test at the use's temperature,
at every MOSFET corner (`corners()`), with resistors and capacitors
typical, and each supply that the use states (`conditions_of`), as
`operating_point.device_currents` gives
them: the current into each terminal of a copy of the device held at its
terminals' voltages. A MOSFET's is shared equally by its fingers, which
`fingers.fingers` finds in the drawn cell with their source and drain; a
resistor's by its strips, at their heads (`Inlets`). A capacitor carries
none at DC. The check takes, wire by wire, the worst of every state at
every condition.

Each net's current is split over its drawn metal by a resistor network
built from the cell's shapes (`networks`). The union of the net's shapes on
each layer is meshed into cells on the grid of the lines through every
shape's edge, so that no cell straddles an edge and each piece of metal
counts once however the shapes were drawn, refined within bounds of size
and aspect (`MESH_SIZE`, `MESH_ASPECT`); neighbouring cells are joined by
their layer's resistance per square times the distance between their
centres over the length of their shared edge, a finite-volume network
(`_mesh`). Two shapes that overlap only at a corner, narrowly, are refused
(`_corners`): the metal narrows there along a diagonal, which no
cross-section crosses. A cut or a contact joins the cells that it
overlaps. Each compact array of cuts (no longer than the widest conductor
that it joins is wide) is one resistor, of its cut's resistance over its
cuts, whose current they share, and each other cut, as a finger's row of
contacts, its own. Diffusion, taps and poly (`tech.NODE_LAYERS`) join
nothing, as no DC current flows through a gate: a contact on one is a
node of its own, where its share of the current that enters the shape
enters, by its cuts. A sparse LU factorization of each net's network
gives every face's and cut's current, at the descriptor's typical, high
and low resistances, with the current leaving at each pin alone, at
either end of its shape or its middle, and at every pin joined at its
middle, as a parent may join a strap anywhere, and needn't join every pin
of a net: each a point, the cells that hold it joined, rather than every
cell under the pin, which would short a strap that a pin covers. A net
without a pin draws what it is fed.

What the check holds to a metal's limit, an average current per um of
drawn width, linear in the width, is a cross-section's current over its
length (`Section`): a maximal span of the union along a grid line, from
edge to edge, through which the current across the line flows, which for
a straight wire is its current over its width. A wire's own
cross-sections are the spans across it, on the lines of either axis. The
density at a point isn't checked: at a wire's inside corner it peaks
higher the finer the mesh, which the limits don't mean. Cuts are held to
their limit per cut.

The check reports, for each net that carries current (1 pA or more), the
worst cross-section of each layer of its metal, with the drawn shapes that
it crosses, and the worst cut of each cut layer, against the limit at the
use's temperature, each with the state, the condition, the set of
resistances and the exit at which it is worst, and every wire (a straight
run of cross-sections, `_wires`) and cut over its limit, which fails the
test unless the block's `known_overcurrents` lists its net and layer with
the worst ratio it accepts. The target of a block whose spec declares no
DC state (or which has no spec) lists `no_electromigration_check = "why"`
in its BUILD.bazel, and no other may: the check reports it as unchecked.
So does it a cell that places others (`places_others`). A PDK whose
descriptor gives no limits fails the check, naming the PDK, rather than
leaving its blocks unchecked.

    electromigration check --cells=<rlocation> --circuit=<rlocation>
        --pdk=gf180mcuD --block=<label> --generator=module:function
        [--spec=module:Class --parameters-file=<rlocation>
        --requirements-file=<rlocation>]
        [--no-electromigration-check=<why>]
        [--known=<net>|<layer>|<at_most>|<why> ...]
        [--simulation-manifest=<rlocation> --simulation-results=<rlocation> ...]
    electromigration plan ... --simulation-plan-out=<path> ...

`check` is the test, `:<block>_<pdk>_electromigration`, which reads the
cells and the circuit that the block's layout action drew, and its DC
states' currents from its pool of simulations, which `plan` plans; given no
pool, it simulates them itself. Its report, an ElectromigrationReport
textproto, goes to Bazel's undeclared outputs.
"""

from __future__ import annotations

import argparse
import importlib
import math
import os
import sys
import tempfile
from collections import defaultdict
from collections.abc import Callable, Iterator, Mapping, Sequence
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any, Literal, NamedTuple

import numpy as np
import numpy.typing as npt
from google.protobuf import text_format
from google.protobuf.message import Message
from python.runfiles import runfiles
from scipy import sparse
from scipy.sparse import linalg as sparse_linalg

from ic.ledare import arguments, parameters
from ic.ledare import requirements as requirements_lib
from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import (
    cell_pb2,
    electromigration_pb2,
    fingers,
    operating_point,
    verification_pb2,
)
from ic.ledare.layout.cell import Cell, Pin, Shape, from_library
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.tech import NODE_LAYERS, RESISTANCES, Resistances, Tech
from ic.ledare.parameters_pb2 import Electromigration
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic.schematic import Block, Generator
from ic.ledare.sim.simulator import Op
from ic.ledare.spec import preparation, preparation_pb2
from ic.ledare.spec.bench import (
    Bench,
    Done,
    MeasurementData,
    Simulation,
    Step,
    measurement,
    use,
)
from ic.ledare.spec.conditions import Condition, corners, supplies, temperatures
from ic.ledare.spec.spec import (
    DcState,
    Spec,
    dc_states,
    no_operating_point_reason,
)


class ElectromigrationError(ValueError):
    """A layout, a use or a target that the check can't measure as it is."""


def _full_name(message: type[Message]) -> str:
    descriptor = message.DESCRIPTOR
    assert descriptor is not None
    return descriptor.full_name


# The full name of the message that a use's requirements state its
# lifetime's temperature and supplies in, which the check finds by its type.
REQUIREMENT = _full_name(Electromigration)

# How far the currents into a part of a net's metal that has no pin, or
# into diffusion that no contact joins to metal, may be from adding up to
# nothing, as a fraction of their sizes: a numerical check that the
# simulated currents balance, within the simulator's tolerance on
# Kirchhoff's current law, so that none is left where nothing carries it
# out; not a design limit (decisions/verification.md, "Each net's current
# is split over a mesh of its drawn metal ...").
KCL_TOLERANCE = 1e-3

# A current smaller than this, in amperes, 1 pA, is none: far below any
# that wears a wire, and above the rounding of the simulator's and the
# solutions' arithmetic, so that leakage neither fails the balance nor
# fills the report.
_FLOOR = 1e-12


# The size of the squares that the index sorts shapes into, in nm.
_BUCKET = 2000


class _Index:
    """Shapes by the squares of a grid that they overlap."""

    def __init__(self) -> None:
        self._buckets: dict[tuple[int, int], list[int]] = defaultdict(list)

    @staticmethod
    def _squares(rect: Rect) -> Iterator[tuple[int, int]]:
        for i in range(rect.x0 // _BUCKET, rect.x1 // _BUCKET + 1):
            for j in range(rect.y0 // _BUCKET, rect.y1 // _BUCKET + 1):
                yield i, j

    def add(self, index: int, rect: Rect) -> None:
        for square in self._squares(rect):
            self._buckets[square].append(index)

    def near(self, rect: Rect) -> list[int]:
        found: set[int] = set()
        for square in self._squares(rect):
            found.update(self._buckets.get(square, ()))
        return sorted(found)


class _Sets:
    """Disjoint sets of integers, which grow as they are asked of."""

    def __init__(self) -> None:
        self._parent: list[int] = []

    def new(self) -> int:
        self._parent.append(len(self._parent))
        return len(self._parent) - 1

    def find(self, i: int) -> int:
        root = i
        while self._parent[root] != root:
            root = self._parent[root]
        while self._parent[i] != root:
            self._parent[i], i = root, self._parent[i]
        return root

    def union(self, a: int, b: int) -> None:
        a, b = self.find(a), self.find(b)
        if a != b:
            self._parent[max(a, b)] = min(a, b)


@dataclass(frozen=True)
class Cut:
    """A cut of a net's network, or a compact array of cuts that share its
    current: the cut layer, how many cuts, the conductor below them and,
    on diffusion or a tap, its implant, and where its middle is in the
    cell, in nm."""

    layer: str
    cuts: int
    below: str
    implant: str
    x_nm: float
    y_nm: float

    def ohms(self, tech: Tech, corner: Resistances) -> float:
        return tech.resistance(self.layer, corner, self.below, self.implant) / self.cuts

    def per(self, amperes: float) -> float:
        """`amperes` through it, in mA per cut."""
        return abs(amperes) * 1e3 / self.cuts


# The axis of a grid line of a layer's mesh: "x" for a line x = const,
# which the current along x crosses; "y" for a line y = const.
Axis = Literal["x", "y"]


@dataclass(frozen=True)
class Section:
    """A cross-section of a net's metal on a layer: a maximal span of the
    union of its shapes there along a grid line of its mesh, from edge to
    edge, through which the current across the line flows. Its figure, the
    current through it over its length, is a wire's current per um of its
    drawn width where it crosses a wire."""

    layer: str
    axis: Axis
    # The line's place, and the span along it, in nm.
    at: float
    low: float
    high: float

    @property
    def length_nm(self) -> float:
        return self.high - self.low

    @property
    def middle(self) -> tuple[float, float]:
        """Where the span's middle is in the cell, (x, y) in nm."""
        along = (self.low + self.high) / 2
        return (self.at, along) if self.axis == "x" else (along, self.at)

    def crosses(self, rect: Rect) -> bool:
        """Whether the span crosses `rect`: runs over it for a stretch."""
        if self.axis == "x":
            return (
                rect.x0 <= self.at <= rect.x1
                and rect.y0 < self.high
                and self.low < rect.y1
            )
        return (
            rect.y0 <= self.at <= rect.y1 and rect.x0 < self.high and self.low < rect.x1
        )


@dataclass(frozen=True)
class Exit:
    """Where current leaves a net: the nodes held at 0 V, and the words
    that say where."""

    nodes: tuple[int, ...]
    name: str


@dataclass
class Network:
    """A net's resistor network, built from its drawn shapes: its cuts and
    the faces between the cells of its metal's meshes (`_Mesh`), each an
    edge between two nodes, the cuts first."""

    net: str
    nodes: int
    a: npt.NDArray[np.int64]
    b: npt.NDArray[np.int64]
    cuts: list[Cut]
    # Each face's layer, by its index in `layers`, and its geometry: the
    # length of the cells' shared edge over the distance between their
    # centres, which a layer's resistance per square divides.
    layers: list[str]
    face_layer: npt.NDArray[np.int64]
    face_factor: npt.NDArray[np.float64]
    # The cross-sections of the metal, and, for each, the faces of its span
    # (columns) with the sign by which their current (from a to b) crosses
    # it along its axis.
    sections: list[Section]
    crossing: sparse.csr_matrix
    # The net's drawn shapes on each layer, which a cross-section names.
    shapes: dict[str, list[Rect]]
    # Each pin's exits: alone at its middle, then alone at either end.
    pins: list[tuple[Exit, Exit, Exit]]
    # The contacts on each of the net's diffusion, tap and poly shapes, by
    # the region of touching shapes that they are on (its first shape's
    # index among the cell's), each a node and its cuts, which share the
    # current that enters the region by their cuts.
    contacts: dict[int, list[tuple[int, int]]] = field(default_factory=dict)

    def conductances(self, tech: Tech, corner: Resistances) -> npt.NDArray[np.float64]:
        """Each edge's conductance at `corner`'s resistances, in siemens."""
        cuts = [1 / cut.ohms(tech, corner) for cut in self.cuts]
        sheets = np.array([tech.resistance(layer, corner) for layer in self.layers])
        faces = (
            self.face_factor / sheets[self.face_layer]
            if len(self.layers)
            else np.zeros(0)
        )
        return np.concatenate([np.array(cuts, dtype=float), faces])

    def crossed(self, section: Section) -> list[Rect]:
        """The drawn shapes of the net that `section` crosses."""
        return [r for r in self.shapes.get(section.layer, []) if section.crosses(r)]


# The bounds of a mesh's cells: none longer, either way, than its layer's
# least width times MESH_SIZE (or its narrowest shape's, on a layer whose
# descriptor gives none), nor more than MESH_ASPECT times as long as it is
# wide. Halved, they change today's blocks' worst figures by less than
# 1 % (decisions/verification.md, "Each net's current is split over a mesh
# of its drawn metal ...").
MESH_SIZE = 1.0
MESH_ASPECT = 3.0


@dataclass
class _Mesh:
    """The union of a net's shapes on a layer as cells: the grid of the
    lines through every shape's edges, so that no cell straddles an edge,
    each interval between them split so that none is longer than `size`;
    each grid rectangle inside the union a block, split along its longer
    side into cells no more than `aspect` times as long as they are wide.
    Neighbouring cells share a face, of their shared edge's length over
    the distance between their centres; the faces on each grid line, in
    runs from edge to edge of the union, are its cross-sections."""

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


def _lines(edges: Sequence[int], size: float) -> npt.NDArray[np.float64]:
    """`edges`, sorted, with each interval between them split evenly so
    that none is longer than `size`."""
    found: list[float] = []
    for e0, e1 in zip(edges, edges[1:]):
        n = max(1, math.ceil((e1 - e0) / size))
        found += [e0 + (e1 - e0) * k / n for k in range(n)]
    return np.array(found + [float(edges[-1])])


def _mesh(rects: Sequence[Rect], size: float, aspect: float) -> _Mesh:
    """The mesh of the union of `rects` (`_Mesh`)."""
    xs = _lines(sorted({x for r in rects for x in (r.x0, r.x1)}), size)
    ys = _lines(sorted({y for r in rects for y in (r.y0, r.y1)}), size)
    inside = np.zeros((len(xs) - 1, len(ys) - 1), dtype=bool)
    for r in rects:
        i0, i1 = np.searchsorted(xs, [r.x0, r.x1])
        j0, j1 = np.searchsorted(ys, [r.y0, r.y1])
        inside[i0:i1, j0:j1] = True
    mesh = _Mesh(xs, ys, {}, [], [], [], [], [])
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


def _corners(rects: Sequence[Rect]) -> Iterator[tuple[Rect, Rect, Rect]]:
    """Each two of `rects` that overlap only at a corner, narrowly, with
    their overlap: staggered along both axes, so that neither reaches
    across the other either way, their union has two concave corners
    facing each other across the overlap, and the metal narrows to the
    overlap's diagonal, between them, which no cross-section on the grid's
    lines crosses; where that diagonal is narrower than either rectangle's
    least side, so that their own cross-sections don't bound it. Another
    shape that fills a corner doesn't change it."""
    index = _Index()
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


def _face(mesh: _Mesh, a: int, b: int, factor: float) -> int:
    mesh.a.append(a)
    mesh.b.append(b)
    mesh.factor.append(factor)
    return len(mesh.a) - 1


def _overlaps(
    mesh: _Mesh,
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


def places_others(cell: Cell) -> str:
    """Why the check doesn't measure `cell`, which places other cells, for
    a sentence that names it: its wires carry its children's currents, and
    their wires its own (step 6 of proposals/electromigration.md)."""
    return (
        f"places other cells ({', '.join(i.name for i in cell.instances)}): "
        "blocks of blocks are step 6 of proposals/electromigration.md"
    )


def regions(shapes: Sequence[Shape]) -> dict[int, int]:
    """Each diffusion, tap and poly shape with a net, by its index in
    `shapes`, to its region: the first index of the touching shapes of its
    net, diffusion and taps together, poly apart, which carry current
    between the devices on them and the contacts that join them to
    metal."""
    sets = _Sets()
    for _ in shapes:
        sets.new()
    index: dict[str, _Index] = defaultdict(_Index)
    kinds = {"diff": "active", "tap": "active", "poly": "poly"}
    found = [k for k, s in enumerate(shapes) if s.layer in kinds and s.net]
    for k in found:
        index[kinds[shapes[k].layer]].add(k, shapes[k].rect)
    for k in found:
        shape = shapes[k]
        for other in index[kinds[shape.layer]].near(shape.rect):
            if other > k and shapes[other].net == shape.net:
                if shape.rect.touches(shapes[other].rect):
                    sets.union(k, other)
    return {k: sets.find(k) for k in found}


def networks(
    cell: Cell, tech: Tech, size: float = MESH_SIZE, aspect: float = MESH_ASPECT
) -> dict[str, Network]:
    """Each net's resistor network, by net, built from `cell`'s own shapes
    and pins, its metal on each layer meshed within the bounds `size` and
    `aspect` (`MESH_SIZE`, `MESH_ASPECT`). Raises ElectromigrationError for
    a cell that places others (`places_others`), for two shapes of a net's
    metal that overlap only at a corner, narrowly (`_corners`), and for a
    pin whose middle or ends, where the current leaves it, aren't over
    metal of its net."""
    if cell.instances:
        raise ElectromigrationError(f"{cell.name} {places_others(cell)}")
    shapes = list(cell.shapes)
    region_of = regions(shapes)
    by_net: dict[str, list[int]] = defaultdict(list)
    for k, shape in enumerate(shapes):
        if shape.net:
            by_net[shape.net].append(k)
    implants = _Index()
    implant_shapes = [
        k for k, s in enumerate(shapes) if s.layer in ("nplus", "pplus") and not s.net
    ]
    for k in implant_shapes:
        implants.add(k, shapes[k].rect)
    pins: dict[str, list[Pin]] = defaultdict(list)
    for pin in cell.pins:
        pins[pin.net].append(pin)
    return {
        net: _Builder(
            net,
            shapes,
            members,
            region_of,
            pins.get(net, []),
            tech,
            implants,
            size,
            aspect,
        ).build()
        for net, members in sorted(by_net.items())
    }


class _Builder:
    """Builds one net's network."""

    def __init__(
        self,
        net: str,
        shapes: Sequence[Shape],
        members: Sequence[int],
        region_of: Mapping[int, int],
        pins: Sequence[Pin],
        tech: Tech,
        implants: _Index,
        size: float,
        aspect: float,
    ) -> None:
        self.net = net
        self.shapes = shapes
        self.members = members
        self.region_of = region_of
        self.pins = pins
        self.tech = tech
        self.implants = implants
        self.index: dict[str, _Index] = defaultdict(_Index)
        for k in members:
            self.index[shapes[k].layer].add(k, shapes[k].rect)
        wires = set(tech.wires)
        self.rects: dict[str, list[Rect]] = defaultdict(list)
        for k in members:
            if shapes[k].layer in wires:
                self.rects[shapes[k].layer].append(shapes[k].rect)
        self.nodes = _Sets()
        # Each layer's mesh, and the node of its first cell: a cell's node
        # is the first's plus its index.
        self.meshes: dict[str, tuple[_Mesh, int]] = {}
        for layer, rects in sorted(self.rects.items()):
            for a, b, overlap in _corners(rects):
                raise ElectromigrationError(
                    f"{net}'s {layer} shapes {a} and {b} overlap only at a "
                    f"corner, over {overlap}, where the metal narrows to "
                    f"{math.hypot(overlap.width, overlap.height) / 1000:.3g} um "
                    "across the overlap's diagonal, narrower than either, "
                    "which the check's cross-sections don't measure: draw "
                    "them to overlap across one's whole width"
                )
            least = tech.layer(layer).min_width_nm or min(
                min(r.width, r.height) for r in rects
            )
            mesh = _mesh(rects, least * size, aspect)
            first = [self.nodes.new() for _ in mesh.cells][0]
            self.meshes[layer] = (mesh, first)
        self.cuts: list[Cut] = []
        self.ends: list[tuple[int, int]] = []
        self.contacts: dict[int, list[tuple[int, int]]] = defaultdict(list)

    def _joined(self, layer: str, cells: Sequence[int]) -> int | None:
        """One node for `cells` of `layer`'s mesh, joined; None for none."""
        if not cells:
            return None
        first = self.meshes[layer][1]
        for k in cells[1:]:
            self.nodes.union(first + cells[0], first + k)
        return first + cells[0]

    def point(self, layer: str, x: float, y: float) -> int | None:
        """A node joining the cells of wire layer `layer`'s mesh that hold
        (x, y); None if none does."""
        if layer not in self.meshes:
            return None
        return self._joined(layer, self.meshes[layer][0].at(x, y))

    def build(self) -> Network:
        self._cuts()
        exits = [self._pin(pin) for pin in self.pins]
        numbers: dict[int, int] = {}

        def number(node: int) -> int:
            return numbers.setdefault(self.nodes.find(node), len(numbers))

        a = [number(below) for below, _ in self.ends]
        b = [number(above) for _, above in self.ends]
        layers: list[str] = []
        face_layer: list[int] = []
        factors: list[float] = []
        sections: list[Section] = []
        rows: list[int] = []
        columns: list[int] = []
        signs: list[float] = []
        for layer, (mesh, first) in self.meshes.items():
            offset = len(face_layer)
            layers.append(layer)
            face_layer += [len(layers) - 1] * len(mesh.a)
            factors += mesh.factor
            a += [number(first + k) for k in mesh.a]
            b += [number(first + k) for k in mesh.b]
            for axis, at, low, high, faces in mesh.sections:
                rows += [len(sections)] * len(faces)
                columns += [offset + face for face in faces]
                signs += [1.0] * len(faces)
                sections.append(Section(layer, axis, at, low, high))
        crossing = sparse.csr_matrix(
            (signs, (rows, columns)), shape=(len(sections), len(face_layer))
        )

        def renumbered(e: Exit) -> Exit:
            return Exit(tuple(number(n) for n in e.nodes), e.name)

        pins = [(renumbered(m), renumbered(a), renumbered(b)) for m, a, b in exits]
        contacts = {
            region: [(number(node), cuts) for node, cuts in found]
            for region, found in self.contacts.items()
        }
        return Network(
            self.net,
            len(numbers),
            np.array(a, dtype=np.int64),
            np.array(b, dtype=np.int64),
            self.cuts,
            layers,
            np.array(face_layer, dtype=np.int64),
            np.array(factors, dtype=float),
            sections,
            crossing,
            dict(self.rects),
            pins,
            contacts,
        )

    def _over(self, k: int, layers: Sequence[str]) -> list[int]:
        """The net's shapes on `layers` that cut `k` overlaps."""
        rect = self.shapes[k].rect
        return [
            j
            for layer in layers
            for j in self.index[layer].near(rect)
            if self.shapes[j].rect.overlaps(rect)
        ]

    def _implant(self, k: int) -> str:
        """The implant of the diffusion or tap under contact `k`."""
        rect = self.shapes[k].rect
        found = {
            self.shapes[j].layer
            for j in self.implants.near(rect)
            if self.shapes[j].rect.overlaps(rect)
        }
        if len(found) != 1:
            raise ElectromigrationError(
                f"the contact of {self.net} at {rect} is on diffusion with "
                f"{' and '.join(sorted(found)) or 'no implant'}, not one"
            )
        return found.pop()

    def _cuts(self) -> None:
        """A resistor for each cut, or each compact array of cuts."""
        by_layer: dict[tuple[str, str], list[int]] = defaultdict(list)
        lows: dict[int, int] = {}
        for k in self.members:
            layer = self.shapes[k].layer
            if not self.tech.is_cut(layer):
                continue
            cut = self.tech.cut(layer)
            below = self._over(k, cut.below)
            above = self._over(k, [cut.above])
            if not below or not above:
                continue
            low = [j for j in below if self.shapes[j].layer in NODE_LAYERS]
            if low:
                lows[k] = self.region_of[low[0]]
                key = f"region {lows[k]}"
            else:
                key = self.shapes[below[0]].layer
            by_layer[(layer, key)].append(k)
        for (layer, _), ks in sorted(by_layer.items()):
            cut = self.tech.cut(layer)
            gap = max(cut.space_nm, cut.array_space_nm)
            arrays = _Sets()
            for _ in ks:
                arrays.new()
            position = {k: i for i, k in enumerate(ks)}
            index = _Index()
            for k in ks:
                index.add(k, self.shapes[k].rect)
            for k in ks:
                for other in index.near(self.shapes[k].rect.grown(gap)):
                    if (
                        other > k
                        and self.shapes[k].rect.distance(self.shapes[other].rect) <= gap
                    ):
                        arrays.union(position[k], position[other])
            clusters: dict[int, list[int]] = defaultdict(list)
            for k in ks:
                clusters[arrays.find(position[k])].append(k)
            for cluster in clusters.values():
                for array in self._compact(cluster, cut.below, cut.above):
                    self._array(layer, array, lows)

    def _compact(
        self, cluster: list[int], below: Sequence[str], above: str
    ) -> list[list[int]]:
        """`cluster` as one array, if it is no longer than the widest
        conductor that it joins is wide; else each cut alone."""
        box = Rect.bounding(self.shapes[k].rect for k in cluster)
        widest = max(
            min(self.shapes[j].rect.width, self.shapes[j].rect.height)
            for k in cluster
            for j in self._over(k, [*below, above])
        )
        if max(box.width, box.height) <= widest:
            return [cluster]
        return [[k] for k in cluster]

    def _side(self, layer: str, array: list[int]) -> int:
        """One node on wire layer `layer` for `array`: the cells of its mesh
        that its cuts overlap, joined."""
        mesh = self.meshes[layer][0]
        cells = sorted({c for k in array for c in mesh.over(self.shapes[k].rect)})
        node = self._joined(layer, cells)
        assert node is not None, (
            f"{self.net}'s cuts at {self.shapes[array[0]].rect} are on no {layer}"
        )
        return node

    def _array(self, layer: str, array: list[int], lows: Mapping[int, int]) -> None:
        cut = self.tech.cut(layer)
        first = array[0]
        below_layer = self.shapes[self._over(first, cut.below)[0]].layer
        implant = ""
        if first in lows:
            low = [
                j
                for j in self._over(first, cut.below)
                if self.shapes[j].layer in NODE_LAYERS
            ]
            below_layer = self.shapes[low[0]].layer
            below = self.nodes.new()
            self.contacts[lows[first]].append((below, len(array)))
            if below_layer != "poly":
                implant = self._implant(first)
        else:
            below = self._side(below_layer, array)
        above = self._side(cut.above, array)
        box = Rect.bounding(self.shapes[k].rect for k in array)
        self.ends.append((below, above))
        self.cuts.append(
            Cut(
                layer,
                len(array),
                below_layer,
                implant,
                (box.x0 + box.x1) / 2,
                (box.y0 + box.y1) / 2,
            )
        )

    def _pin(self, pin: Pin) -> tuple[Exit, Exit, Exit]:
        """A pin's exits: its middle, and either end of its shape, as far in
        as half its width, each the cells of its metal that hold the point,
        joined, rather than every cell under the pin, which would short a
        strap that a pin covers."""
        r = pin.rect
        x, y = (r.x0 + r.x1) / 2, (r.y0 + r.y1) / 2
        half = min(r.width, r.height) / 2
        if r.width >= r.height:
            ends = [((r.x0 + half, y), "left end"), ((r.x1 - half, y), "right end")]
        else:
            ends = [((x, r.y0 + half), "lower end"), ((x, r.y1 - half), "upper end")]
        where = f"pin {pin.layer} {r}"
        mesh = self.meshes.get(pin.layer)
        if mesh is None or not mesh[0].over(r):
            raise ElectromigrationError(
                f"the {where} of {self.net} has no {pin.layer} of its net under it"
            )
        found: list[Exit] = []
        for (px, py), name in [((x, y), "middle"), *ends]:
            node = self.point(pin.layer, px, py)
            if node is None:
                raise ElectromigrationError(
                    f"the {where} of {self.net}: its {name}, at "
                    f"({px / 1000:.4g}, {py / 1000:.4g}) um, where the check has "
                    f"the current leave it, is over none of its net's {pin.layer}"
                )
            found.append(Exit((node,), f"{where} alone, at its {name}"))
        return found[0], found[1], found[2]


# A DC state's currents: into each terminal of each device of the block, by
# the device's name in its flat netlist and the terminal, in amperes.
Currents = Mapping[str, Mapping[str, float]]


class At(NamedTuple):
    """A DC state, by the name of the spec's method that builds it, at a
    condition, as `Condition.describe` says it: where the check takes a
    block's currents."""

    state: str
    condition: str

    def describe(self) -> str:
        return f"{self.state} at {self.condition}" if self.condition else self.state


_OPPOSITE: dict[fingers.Side, fingers.Side] = {
    "left": "right",
    "right": "left",
    "bottom": "top",
    "top": "bottom",
}
_ENDS: dict[fingers.Direction, tuple[fingers.Side, fingers.Side]] = {
    "y": ("left", "right"),
    "x": ("bottom", "top"),
}


def _beside(channel: Rect, side: fingers.Side, shapes: Sequence[Shape]) -> list[int]:
    """The diffusion shapes with a net that touch `channel` on `side`, as
    fingers.py finds a finger's source and drain."""
    c = channel
    found = []
    for k, shape in enumerate(shapes):
        if shape.layer != "diff" or not shape.net:
            continue
        r = shape.rect
        if side in ("left", "right"):
            along = min(r.y1, c.y1) - max(r.y0, c.y0) > 0
            touches = r.x0 < c.x0 <= r.x1 if side == "left" else r.x0 <= c.x1 < r.x1
        else:
            along = min(r.x1, c.x1) - max(r.x0, c.x0) > 0
            touches = r.y0 < c.y0 <= r.y1 if side == "bottom" else r.y0 <= c.y1 < r.y1
        if along and touches:
            found.append(k)
    return found


@dataclass(frozen=True)
class Entering:
    """The current that enters each diffusion, tap and poly region of a
    cell's nets (`regions`) at a DC state, in amperes, by the region; and
    the sum of the sizes of the devices' currents that make it up, which
    the balance of what nothing leads out of is held to (KCL_TOLERANCE)."""

    amperes: Mapping[int, float]
    gross: Mapping[int, float]


@dataclass(frozen=True)
class Inlets:
    """Where each device of a cell's circuit lets its current into the
    cell's nets, found once from its shapes, for its currents at every
    state and condition: each `(device, terminal, region, parts)`, a
    region (`regions`) that a part of the terminal's current enters, one
    of `parts` equal ones, as a MOSFET's is shared equally by its fingers,
    at their sources and drains, and a resistor's by its strips, at their
    heads."""

    inlets: list[tuple[str, str, int, int]]
    # Each device's kind, by its name in the circuit's top module, and the
    # resistors that draw current only where the cell has their strips.
    kinds: Mapping[str, str | None]
    resistors: Mapping[str, circuit_pb2.PdkResistor]
    drawn: frozenset[str]

    def entering(self, currents: Currents) -> Entering:
        """The current that enters each region at a DC state whose devices
        draw `currents`. Raises ElectromigrationError for a device of
        another kind than a MOSFET, a resistor or a capacitor that draws
        current, and for a resistor that draws current where the cell has
        none of its strips."""
        for name, device in currents.items():
            kind = self.kinds.get(name)
            if kind in (None, "mosfet", "pdk_resistor", "pdk_capacitor"):
                continue
            if any(abs(amperes) > _FLOOR for amperes in device.values()):
                raise ElectromigrationError(
                    f"{name}, a {kind}, draws current, and the check knows only how "
                    "MOSFETs' and resistors' enters their nets"
                )
        # Each strip is a resistor's, and each resistor that draws current
        # has strips, or its current would enter nothing.
        for name, device in sorted(self.resistors.items()):
            if name not in self.drawn and any(
                abs(amperes) > _FLOOR for amperes in currents.get(name, {}).values()
            ):
                raise ElectromigrationError(
                    f"{name}, a resistor between {device.a} and {device.b}, draws "
                    "current, and the cell has none of its strips, the bodies of "
                    "the PDK's resistor cells between heads of its nets"
                )
        found: dict[int, float] = defaultdict(float)
        gross: dict[int, float] = defaultdict(float)
        for device, terminal, region, parts in self.inlets:
            amperes = currents.get(device, {}).get(terminal, 0.0) / parts
            # Into the net, out of the device.
            found[region] -= amperes
            gross[region] += abs(amperes)
        return Entering(dict(found), dict(gross))


def inlets(cell: Cell, package: circuit_pb2.Package, tech: Tech) -> Inlets:
    """Where each device of `package`'s top module, which `cell` draws,
    lets its current into `cell`'s nets (`Inlets`). Raises
    ElectromigrationError for a finger without diffusion beside its
    channel, a resistor body without two heads, and resistor strips
    between two nets that the module's resistors on them don't have as
    many of."""
    shapes = list(cell.shapes)
    region_of = regions(shapes)
    module = next(m for m in package.modules if m.name == cell.name)
    found: list[tuple[str, str, int, int]] = []
    counted: dict[str, int] = defaultdict(int)
    every = fingers.fingers(cell, package)
    for finger in every:
        if not finger.dummy:
            counted[finger.name] += 1
    for finger in every:
        if finger.dummy:
            continue
        source = finger.source or _ENDS[finger.direction][0]
        for terminal, side in (("s", source), ("d", _OPPOSITE[source])):
            beside = _beside(finger.channel, side, shapes)
            if not beside:
                raise ElectromigrationError(
                    f"{finger.name}'s finger at {finger.channel} has no diffusion "
                    f"on its {side}"
                )
            found.append(
                (finger.name, terminal, region_of[beside[0]], counted[finger.name])
            )
    resistors = {
        d.name: d.pdk_resistor
        for d in module.netlist.devices
        if d.WhichOneof("kind") == "pdk_resistor"
    }
    strips = _strips(shapes, tech)
    by_nets: dict[frozenset[str], list[tuple[int, int]]] = defaultdict(list)
    for heads in strips:
        by_nets[frozenset(shapes[h].net for h in heads)].append(heads)
    drawn: set[str] = set()
    for nets, found_strips in sorted(by_nets.items(), key=lambda item: sorted(item[0])):
        names = sorted(n for n, r in resistors.items() if {r.a, r.b} == set(nets))
        drawn.update(names)
        expected = sum(resistors[n].multiplier for n in names)
        if len(found_strips) != expected:
            raise ElectromigrationError(
                f"the cell has {len(found_strips)} resistor strips between "
                f"{' and '.join(sorted(nets))}, where the module's resistors on "
                f"them ({', '.join(names) or 'none'}) have {expected}"
            )
        for heads in found_strips:
            for name in names:
                device = resistors[name]
                for terminal in ("a", "b"):
                    net = getattr(device, terminal)
                    head = next(h for h in heads if shapes[h].net == net)
                    if device.a == device.b and terminal == "b":
                        head = heads[1]
                    found.append((name, terminal, region_of[head], len(found_strips)))
    return Inlets(
        found,
        {d.name: d.WhichOneof("kind") for d in module.netlist.devices},
        resistors,
        frozenset(drawn),
    )


def entering(
    cell: Cell, package: circuit_pb2.Package, tech: Tech, currents: Currents
) -> Entering:
    """The current that enters each diffusion, tap and poly region of
    `cell`'s nets (`regions`), at a DC state whose devices draw `currents`
    (`inlets`, `Inlets.entering`)."""
    return inlets(cell, package, tech).entering(currents)


def _strips(shapes: Sequence[Shape], tech: Tech) -> list[tuple[int, int]]:
    """Each resistor strip of `shapes`, the PDK's resistor cells' bodies:
    the indices of its two heads, the shapes with a net that its body
    touches at its ends."""
    layouts = tech.rules.resistors
    bodies = {layout.body for layout in layouts}
    heads = {layout.head for layout in layouts}
    found = []
    for shape in shapes:
        if shape.layer not in bodies or shape.net:
            continue
        ends = [
            j
            for j, other in enumerate(shapes)
            if other.layer in heads
            and other.net
            and shape.rect.touches(other.rect)
            and not shape.rect.overlaps(other.rect)
        ]
        if len(ends) != 2:
            raise ElectromigrationError(
                f"the resistor body at {shape.rect} has {len(ends)} heads, not two"
            )
        found.append((ends[0], ends[1]))
    return found


def _injected(
    network: Network, entering: Mapping[int, float]
) -> npt.NDArray[np.float64]:
    """The current into each node of `network`, shared by the contacts of
    each region from what enters it."""
    vector = np.zeros(network.nodes)
    for region, amperes in entering.items():
        contacts = network.contacts.get(region)
        if not contacts:
            continue
        cuts = sum(c for _, c in contacts)
        for node, c in contacts:
            vector[node] += amperes * c / cuts
    return vector


def _contactless(
    cell: Cell, at: At, found: Entering, built: Mapping[str, Network]
) -> list[str]:
    """What enters diffusion, a tap or poly that no contact joins to metal,
    at a state and condition, `at`, and doesn't leave through it to other
    devices: the currents into such a region, as series devices share one,
    add up to nothing, within KCL_TOLERANCE of their sizes' sum."""
    contacted = {region for n in built.values() for region in n.contacts}
    problems = []
    shapes = list(cell.shapes)
    for region, amperes in found.amperes.items():
        if region in contacted:
            continue
        if abs(amperes) > _FLOOR and abs(amperes) > KCL_TOLERANCE * found.gross[region]:
            shape = shapes[region]
            problems.append(
                f"{at.describe()}: {amperes * 1e6:.4g} uA enters {shape.net}'s "
                f"{shape.layer} at {shape.rect}, which no contact joins to metal"
            )
    return problems


def components(network: Network) -> list[set[int]]:
    sets = _Sets()
    for _ in range(network.nodes):
        sets.new()
    for a, b in zip(network.a.tolist(), network.b.tolist()):
        sets.union(a, b)
    found: dict[int, set[int]] = defaultdict(set)
    for node in range(network.nodes):
        found[sets.find(node)].add(node)
    return list(found.values())


def exits(network: Network, component: set[int]) -> list[Exit]:
    """Where the current leaves `component`: each pin on it alone, at its
    middle and at either end, and every pin on it joined at its middle."""
    pins = [p for p in network.pins if p[0].nodes[0] in component]
    found: list[Exit] = []
    if len(pins) > 1:
        found.append(
            Exit(
                tuple(sorted({p[0].nodes[0] for p in pins})),
                "every pin joined, at its middle",
            )
        )
    for pin in pins:
        for exit in pin:
            if exit.nodes[0] not in component:
                raise ElectromigrationError(
                    f"{network.net}: its {exit.name} isn't on the piece of its "
                    "metal that the pin's middle is on"
                )
            found.append(exit)
    return found


def _currents(
    network: Network,
    component: set[int],
    grounded: Sequence[int],
    conductances: npt.NDArray[np.float64],
    injected: Sequence[npt.NDArray[np.float64]],
) -> npt.NDArray[np.float64]:
    """Each edge's current, from a to b, in amperes, a row, for each vector
    of `injected`, a column, with the nodes of `grounded` at 0 V: of the
    edges of `component`; 0 for the others. One factorization solves them
    all."""
    within = np.zeros(network.nodes, dtype=bool)
    within[list(component)] = True
    unknown = within.copy()
    unknown[list(grounded)] = False
    index = np.full(network.nodes, -1, dtype=np.int64)
    index[unknown] = np.arange(int(unknown.sum()))
    inside = within[network.a]
    potentials = np.zeros((network.nodes, len(injected)))
    size = int(unknown.sum())
    if size:
        i, j, g = (
            index[network.a][inside],
            index[network.b][inside],
            conductances[inside],
        )
        both = (i >= 0) & (j >= 0)
        rows = np.concatenate([i[i >= 0], j[j >= 0], i[both], j[both]])
        columns = np.concatenate([i[i >= 0], j[j >= 0], j[both], i[both]])
        values = np.concatenate([g[i >= 0], g[j >= 0], -g[both], -g[both]])
        laplacian = sparse.csc_matrix((values, (rows, columns)), shape=(size, size))
        solver = sparse_linalg.splu(laplacian)
        right = np.stack([vector[unknown] for vector in injected], axis=1)
        potentials[unknown] = solver.solve(right).reshape(size, len(injected))
    return np.where(
        inside[:, None],
        conductances[:, None] * (potentials[network.a] - potentials[network.b]),
        0.0,
    )


def flows(
    network: Network,
    tech: Tech,
    corner: Resistances,
    into: Mapping[int, float],
    exit: Exit,
) -> npt.NDArray[np.float64]:
    """Each edge's current, from a to b, in amperes, the cuts first, with
    `into` entering the net's diffusion, tap and poly regions (`entering`)
    and leaving at `exit`, at `corner`'s resistances."""
    component = next(c for c in components(network) if exit.nodes[0] in c)
    return _currents(
        network,
        component,
        exit.nodes,
        network.conductances(tech, corner),
        [_injected(network, into)],
    )[:, 0]


def through(network: Network, flow: npt.NDArray[np.float64]) -> npt.NDArray[np.float64]:
    """The current through each cross-section of `network` (`sections`),
    in amperes, across its line, of the edges' currents `flow`, a vector,
    or a matrix of them, a column each."""
    result: npt.NDArray[np.float64] = network.crossing @ flow[len(network.cuts) :]
    return result


@dataclass
class _Worst:
    """For each cross-section and cut of a net, the most of its limit (or
    of its value, without one) that a state at a condition, a set of
    resistances and an exit put through it, and which put it there."""

    section_key: npt.NDArray[np.float64]
    section_value: npt.NDArray[np.float64]
    section_by: npt.NDArray[np.int64]
    cut_key: npt.NDArray[np.float64]
    cut_value: npt.NDArray[np.float64]
    cut_by: npt.NDArray[np.int64]
    # Each (state at a condition, set of resistances, exit) that `*_by`
    # names.
    by: list[tuple[At, str, str]] = field(default_factory=list)


# How much larger a current must be than another to be another's worst, as
# a fraction: more than the rounding of the solutions' arithmetic, so that
# in a tree, where every set of resistances gives the same, the typical
# one is named, and where every corner gives the same, as through a
# resistor, which the MOSFET corners don't vary, the typical corner.
_ROUNDING = 1e-9


def measure(
    cell: Cell,
    package: circuit_pb2.Package,
    tech: Tech,
    temperature_c: float,
    states: Mapping[At, Currents],
    size: float = MESH_SIZE,
    aspect: float = MESH_ASPECT,
) -> tuple[verification_pb2.ElectromigrationReport, list[str]]:
    """The current in each wire and cut of `cell`, the layout of `package`'s
    top module, at each of `states`, a DC state at a condition, whose
    devices draw the currents given (`inlets`, `measure_entering`)."""
    found = inlets(cell, package, tech)
    return measure_entering(
        cell,
        tech,
        temperature_c,
        {at: found.entering(currents) for at, currents in states.items()},
        size,
        aspect,
    )


def measure_entering(
    cell: Cell,
    tech: Tech,
    temperature_c: float,
    states: Mapping[At, Entering],
    size: float = MESH_SIZE,
    aspect: float = MESH_ASPECT,
) -> tuple[verification_pb2.ElectromigrationReport, list[str]]:
    """The current in each wire and cut of `cell` at each of `states`, a DC
    state at a condition, what enters its regions, against `tech`'s limits
    at a junction of `temperature_c`, its metal meshed within `size` and
    `aspect` (`networks`), the worst of them taken wire by wire; and what
    the network can't carry as drawn: current into metal that no pin leads
    out of, or into diffusion that no contact joins to metal. A net that
    carries less than 1 pA isn't reported."""
    column = tech.limit_column(temperature_c)
    report = verification_pb2.ElectromigrationReport(
        cell=cell.name,
        pdk=tech.name,
        temperature_c=temperature_c,
        limits_c=column.temperature.celsius,
        states=list(dict.fromkeys(at.state for at in states)),
    )
    built = networks(cell, tech, size, aspect)
    problems: list[str] = []
    for at, found in states.items():
        problems += _contactless(cell, at, found, built)
    limits: dict[tuple[str, str], float] = {}

    def limit(layer: str, below: str = "") -> float:
        if layer in tech.unlimited:
            return 0.0
        key = (layer, below if tech.is_cut(layer) else "")
        if key not in limits:
            limits[key] = tech.current_limit(
                layer, temperature_c, key[1]
            ).unidirectional_ma
        return limits[key]

    order = {
        layer: i
        for i, layer in enumerate((*tech.wires, *(c.name for c in tech.rules.cuts)))
    }
    for net, network in built.items():
        injected = {
            at: _injected(network, found.amperes) for at, found in states.items()
        }
        sizes = {at: _injected(network, found.gross) for at, found in states.items()}
        carried = max(
            (
                max(float(v[v > 0].sum()), float(-v[v < 0].sum()))
                for v in injected.values()
            ),
            default=0.0,
        )
        if not len(network.a) or carried < _FLOOR:
            continue
        section_limits = np.array([limit(s.layer) for s in network.sections])
        cut_limits = np.array([limit(c.layer, c.below) for c in network.cuts])
        worst = _Worst(
            np.full(len(network.sections), -1.0),
            np.zeros(len(network.sections)),
            np.zeros(len(network.sections), dtype=np.int64),
            np.full(len(network.cuts), -1.0),
            np.zeros(len(network.cuts)),
            np.zeros(len(network.cuts), dtype=np.int64),
        )
        for component in components(network):
            nodes = sorted(component)
            vectors = {at: v for at, v in injected.items() if np.any(v[nodes])}
            if not vectors:
                continue
            leaving = exits(network, component)
            if not leaving:
                for at, v in vectors.items():
                    left = float(v[nodes].sum())
                    scale = float(sizes[at][nodes].sum())
                    if abs(left) > _FLOOR and abs(left) > KCL_TOLERANCE * scale:
                        problems.append(
                            f"{at.describe()}: {left * 1e6:.4g} uA enters a piece of "
                            f"{net}'s metal that no pin leads out of"
                        )
                first = next(
                    node for node in nodes if any(v[node] for v in vectors.values())
                )
                leaving = [
                    Exit(
                        (first,),
                        "no pin, so what enters it leaves through its other terminals",
                    )
                ]
            ats = list(vectors)
            for resistances in RESISTANCES:
                conductances = network.conductances(tech, resistances)
                for exit in leaving:
                    _record(
                        network,
                        _currents(
                            network,
                            component,
                            exit.nodes,
                            conductances,
                            [vectors[at] for at in ats],
                        ),
                        worst,
                        section_limits,
                        cut_limits,
                        [(at, resistances, exit.name) for at in ats],
                    )
        entry = report.nets.add(net=net, amperes=carried)
        for layer, measured in sorted(
            _layers(network, worst, section_limits, cut_limits).items(),
            key=lambda item: order.get(item[0], len(order)),
        ):
            entry.layers.append(measured)
    return report, problems


def _record(
    network: Network,
    flows: npt.NDArray[np.float64],
    worst: _Worst,
    section_limits: npt.NDArray[np.float64],
    cut_limits: npt.NDArray[np.float64],
    by: Sequence[tuple[At, str, str]],
) -> None:
    """Each cross-section's and cut's current against its limit, of the
    edges' currents `flows`, a column for each of `by`, kept where it is
    the most yet: of the columns, the first within rounding of the most
    (`_ROUNDING`), and only where it is more than what was kept beyond
    rounding, so that an earlier state, condition, set of resistances and
    exit is named where a later one puts as much through it."""
    first = len(worst.by)
    worst.by.extend(by)
    cuts = np.array([cut.cuts for cut in network.cuts], dtype=float)
    cut_value = np.abs(flows[: len(network.cuts)]) * 1e3 / np.maximum(cuts, 1)[:, None]
    section_value = (
        np.abs(through(network, flows))
        * 1e6
        / np.array([s.length_nm for s in network.sections])[:, None]
    )
    for value, limits, key, kept, kept_by in (
        (
            section_value,
            section_limits,
            worst.section_key,
            worst.section_value,
            worst.section_by,
        ),
        (cut_value, cut_limits, worst.cut_key, worst.cut_value, worst.cut_by),
    ):
        if not len(value):
            continue
        current = np.where(
            limits[:, None] > 0,
            value / np.where(limits > 0, limits, 1)[:, None],
            value,
        )
        most = current.max(axis=1)
        column = np.argmax(current * (1 + _ROUNDING) >= most[:, None], axis=1)
        rows = np.arange(len(value))
        chosen, measured = current[rows, column], value[rows, column]
        better = (chosen > key * (1 + _ROUNDING)) & (measured > 0)
        key[better] = chosen[better]
        kept[better] = measured[better]
        kept_by[better] = first + column[better]


def _layers(
    network: Network,
    worst: _Worst,
    section_limits: npt.NDArray[np.float64],
    cut_limits: npt.NDArray[np.float64],
) -> dict[str, verification_pb2.LayerCurrent]:
    """Each layer's worst cross-section or cut, and every wire or cut over
    its limit, a wire at its worst cross-section (`_wires`)."""
    found: dict[str, verification_pb2.LayerCurrent] = {}
    by_layer: dict[str, list[int]] = defaultdict(list)
    for k, section in enumerate(network.sections):
        if worst.section_key[k] >= 0:
            by_layer[section.layer].append(k)
    for layer, ks in by_layer.items():
        k = max(ks, key=lambda k: (worst.section_key[k], -k))
        measured = verification_pb2.LayerCurrent(layer=layer)
        measured.worst.CopyFrom(_section(network, worst, section_limits, k))
        over = [k for k in ks if section_limits[k] and worst.section_key[k] > 1]
        wires = [
            max(wire, key=lambda k: (worst.section_key[k], -k))
            for wire in _wires(network, over)
        ]
        measured.over.extend(
            _section(network, worst, section_limits, k)
            for k in sorted(wires, key=lambda k: (-worst.section_key[k], k))
        )
        found[layer] = measured
    cuts_by_layer: dict[str, list[int]] = defaultdict(list)
    for k, cut in enumerate(network.cuts):
        if worst.cut_key[k] >= 0:
            cuts_by_layer[cut.layer].append(k)
    for layer, ks in cuts_by_layer.items():
        k = max(ks, key=lambda k: (worst.cut_key[k], -k))
        measured = verification_pb2.LayerCurrent(layer=layer)
        measured.worst.CopyFrom(_cut(network, worst, cut_limits, k))
        measured.over.extend(
            _cut(network, worst, cut_limits, k)
            for k in sorted(
                (k for k in ks if cut_limits[k] and worst.cut_key[k] > 1),
                key=lambda k: -worst.cut_key[k],
            )
        )
        found[layer] = measured
    return found


def _wires(network: Network, ks: Sequence[int]) -> list[list[int]]:
    """The cross-sections `ks` of a layer of `network` by wire: a straight
    run of metal, the cross-sections on one axis whose spans overlap with
    unbroken metal between them over their overlap, so that a rail is one
    wire however its shapes were drawn and wherever stubs join it, and an
    L's arms are two."""
    sets = _Sets()
    for _ in ks:
        sets.new()
    sections = [network.sections[k] for k in ks]
    if sections:
        rects = network.shapes.get(sections[0].layer, [])
        index = _Index()
        for k, rect in enumerate(rects):
            index.add(k, rect)
        for axis in ("x", "y"):
            # The last cross-section of each run yet, by its place in `ks`.
            runs: list[int] = []
            for i in sorted(
                (i for i, s in enumerate(sections) if s.axis == axis),
                key=lambda i: (sections[i].at, sections[i].low),
            ):
                s = sections[i]
                joined = []
                for j in runs:
                    last = sections[j]
                    low, high = max(s.low, last.low), min(s.high, last.high)
                    if high > low and _covered(
                        rects, index, axis, last.at, s.at, low, high
                    ):
                        sets.union(i, j)
                        joined.append(j)
                runs = [j for j in runs if j not in joined] + [i]
    found: dict[int, list[int]] = defaultdict(list)
    for i, k in enumerate(ks):
        found[sets.find(i)].append(k)
    return list(found.values())


def _covered(
    rects: Sequence[Rect],
    index: _Index,
    axis: Axis,
    first: float,
    last: float,
    low: float,
    high: float,
) -> bool:
    """Whether `rects` cover the rectangle from line `first` to line `last`
    of `axis`, from `low` to `high` along them."""
    x0, x1, y0, y1 = (
        (first, last, low, high) if axis == "x" else (low, high, first, last)
    )
    near = index.near(
        Rect(math.floor(x0), math.floor(y0), math.ceil(x1) + 1, math.ceil(y1) + 1)
    )
    clipped = [
        (max(r.x0, x0), max(r.y0, y0), min(r.x1, x1), min(r.y1, y1))
        for r in (rects[k] for k in near)
        if r.x0 < x1 and x0 < r.x1 and r.y0 < y1 and y0 < r.y1
    ]
    xs = sorted({x0, x1, *(c[0] for c in clipped), *(c[2] for c in clipped)})
    ys = sorted({y0, y1, *(c[1] for c in clipped), *(c[3] for c in clipped)})
    for xa, xb in zip(xs, xs[1:]):
        for ya, yb in zip(ys, ys[1:]):
            x, y = (xa + xb) / 2, (ya + yb) / 2
            if not any(c[0] <= x <= c[2] and c[1] <= y <= c[3] for c in clipped):
                return False
    return True


def _section(
    network: Network,
    worst: _Worst,
    limits: npt.NDArray[np.float64],
    k: int,
) -> verification_pb2.WireCurrent:
    section = network.sections[k]
    at, resistances, exit = worst.by[worst.section_by[k]]
    x, y = section.middle
    return verification_pb2.WireCurrent(
        value_ma=worst.section_value[k],
        limit_ma=limits[k],
        ratio=worst.section_value[k] / limits[k] if limits[k] else 0.0,
        width_um=section.length_nm / 1000,
        x_um=x / 1000,
        y_um=y / 1000,
        state=at.state,
        condition=at.condition,
        resistances=resistances,
        exit=exit,
        shapes=[str(r) for r in network.crossed(section)],
    )


def _cut(
    network: Network,
    worst: _Worst,
    limits: npt.NDArray[np.float64],
    k: int,
) -> verification_pb2.WireCurrent:
    cut = network.cuts[k]
    at, resistances, exit = worst.by[worst.cut_by[k]]
    return verification_pb2.WireCurrent(
        value_ma=worst.cut_value[k],
        limit_ma=limits[k],
        ratio=worst.cut_value[k] / limits[k] if limits[k] else 0.0,
        cuts=cut.cuts,
        below=cut.below,
        x_um=cut.x_nm / 1000,
        y_um=cut.y_nm / 1000,
        state=at.state,
        condition=at.condition,
        resistances=resistances,
        exit=exit,
    )


@dataclass(frozen=True)
class Known:
    """A net's layer whose wires the block knows to fall short, from
    `known_overcurrents` in its BUILD.bazel: the worst of its limit that it
    accepts, and why."""

    at_most: float
    why: str


def known_overcurrents(entries: Sequence[str]) -> dict[tuple[str, str], Known]:
    """`--known` arguments, "<net>|<layer>|<at_most>|<why>", by net and
    layer."""
    found: dict[tuple[str, str], Known] = {}
    for entry in entries:
        net, layer, at_most, why = entry.split("|", 3)
        found[(net, layer)] = Known(float(at_most), why)
    return found


def known_problems(
    report: verification_pb2.ElectromigrationReport,
    known: Mapping[tuple[str, str], Known],
) -> list[str]:
    """What fails `report` by what `known` lists: a wire over its limit on
    a net and layer that it doesn't list, or more over it than the entry
    accepts; and an entry of a net and layer that no longer falls short, or
    that the report doesn't have, or that no source limits. Marks each
    listed layer in `report` with its entry."""
    problems: list[str] = []
    nets = {net.net: net for net in report.nets}
    for (net, layer), entry in sorted(known.items()):
        found = nets.get(net)
        measured = (
            next((m for m in found.layers if m.layer == layer), None)
            if found is not None
            else None
        )
        if found is None:
            problems.append(
                f"known_overcurrents lists {net}, which carries no current in "
                f"{report.cell}'s wires"
            )
            continue
        if measured is None:
            problems.append(
                f"known_overcurrents lists {layer} of {net}, which has no current "
                f"on {layer}"
            )
            continue
        measured.known = entry.why
        measured.at_most = entry.at_most
        if not measured.worst.limit_ma:
            problems.append(
                f"known_overcurrents lists {layer} of {net}, which no source limits"
            )
        elif not measured.over:
            problems.append(
                f"known_overcurrents lists {layer} of {net}, whose worst wire is "
                f"{measured.worst.ratio:.3g} of its limit: remove it from the list"
            )
        elif measured.worst.ratio > entry.at_most:
            problems.append(
                f"{net}'s {layer} is {measured.worst.ratio:.3g} of its limit, more "
                f"than the {entry.at_most:g} that known_overcurrents accepts: "
                f"{_describe(measured.worst, layer)}"
            )
    for net in report.nets:
        for measured in net.layers:
            if measured.over and (net.net, measured.layer) not in known:
                problems.append(
                    f"{net.net}'s {measured.layer} is over its limit, which "
                    f"known_overcurrents doesn't list: {_describe(measured.worst, measured.layer)}"
                )
    return problems


def _describe(wire: verification_pb2.WireCurrent, layer: str) -> str:
    """A wire's current, for people."""
    if wire.cuts:
        on = f" on {wire.below}" if wire.below in NODE_LAYERS else ""
        size = f"{wire.cuts} cut{'s' if wire.cuts > 1 else ''} of {layer}{on}"
        unit = "mA a cut"
    else:
        shapes = ", ".join(wire.shapes[:2]) + (
            f" and {len(wire.shapes) - 2} more" if len(wire.shapes) > 2 else ""
        )
        size = f"{layer} {wire.width_um:.3g} um wide across {shapes}"
        unit = "mA per um"
    text = (
        f"{wire.value_ma:.3g} {unit}, {size}, at ({wire.x_um:.2f}, {wire.y_um:.2f}) um"
    )
    if wire.limit_ma:
        text += f", {wire.ratio:.2f} of its limit, {wire.limit_ma:g}"
    else:
        text += ", which no source limits"
    at = At(wire.state, wire.condition).describe()
    return text + f"; {at}, {wire.resistances} resistances, {wire.exit}"


def summary(report: verification_pb2.ElectromigrationReport) -> str:
    """What `report` says, for people."""
    if report.unchecked:
        return f"Electromigration of {report.cell} on {report.pdk}: unchecked: {report.unchecked}"
    if not report.states:
        # Nothing simulated or measured: the use, the layout or the circuit
        # that the check couldn't take as they are.
        return f"Electromigration of {report.cell} on {report.pdk}: not measured: {report.error}"
    at = f" at {report.conditions}" if report.conditions else ""
    lines = [
        f"Electromigration of {report.cell} on {report.pdk}, at a junction of "
        f"{report.temperature_c:g} °C, held to the limits of {report.limits_c:g} °C; "
        f"{', '.join(report.states)}{at}"
    ]
    wires = cuts = 0
    for net in report.nets:
        lines.append(f"  {net.net}: {net.amperes * 1e3:.3g} mA at most")
        for measured in net.layers:
            known = (
                f"; known, at most {measured.at_most:g}: {measured.known}"
                if measured.known
                else ""
            )
            # A cut layer's entries are compact arrays or cuts alone.
            many = sum(wire.cuts for wire in measured.over)
            what = "cut" if many else "wire"
            many = many or len(measured.over)
            count = (
                f"; {many} {what}{'s' if many > 1 else ''} over the limit"
                if measured.over
                else ""
            )
            lines.append(
                f"    {measured.layer}: {_describe(measured.worst, measured.layer)}{count}{known}"
            )
            if what == "cut":
                cuts += many
            else:
                wires += many
    lines.append(
        f"  {wires} wire{'' if wires == 1 else 's'} and {cuts} "
        f"cut{'' if cuts == 1 else 's'} over their limits"
    )
    if report.error:
        lines.append("  Current with no way out as drawn:")
        lines += [f"    {line}" for line in report.error.splitlines()]
    return "\n".join(lines)


def find_use(requirements: Message, target: str, pdk: str) -> Electromigration:
    """The use's `ledare.Electromigration`, found by its type among the
    top-level fields of its requirements message, never by a field's
    name. Raises ElectromigrationError, naming the target, the PDK and the
    field, for none, two, one that the use's file doesn't set, or one that
    leaves out the temperature or the supplies."""
    descriptor = requirements.DESCRIPTOR
    assert descriptor is not None
    found = [
        f
        for f in descriptor.fields
        if f.message_type is not None and f.message_type.full_name == REQUIREMENT
    ]
    where = f"{target} on {pdk}"
    if not found:
        raise ElectromigrationError(
            f"{where}: its requirements, {descriptor.full_name}, have no field of "
            f"type {REQUIREMENT}, which states the junction temperature at which "
            "its use's chip runs for its lifetime and the supplies that it runs "
            "at, which the electromigration check holds its wires to: add one to "
            "the message and state it in the requirements, or, if the block has "
            "no DC state, list no_electromigration_check in its target"
        )
    if len(found) > 1:
        raise ElectromigrationError(
            f"{where}: its requirements, {descriptor.full_name}, have "
            f"{len(found)} fields of type {REQUIREMENT}, "
            f"{', '.join(f.name for f in found)}: a use states its lifetime once"
        )
    (only,) = found
    if not requirements.HasField(only.name):
        raise ElectromigrationError(
            f"{where}: its requirements don't set {only.name}, the junction "
            "temperature at which its use's chip runs for its lifetime and the "
            "supplies that it runs at, which the electromigration check needs"
        )
    use = getattr(requirements, only.name)
    assert isinstance(use, Electromigration)
    if not use.HasField("temperature") or not use.temperature.HasField("celsius"):
        raise ElectromigrationError(
            f"{where}: its requirements' {only.name} states no temperature"
        )
    if not use.supply_scales:
        raise ElectromigrationError(
            f"{where}: its requirements' {only.name} states no supply_scales"
        )
    for k, scale in enumerate(use.supply_scales):
        if not scale > 0:
            raise ElectromigrationError(
                f"{where}: its requirements' {only.name}.supply_scales states "
                f"{scale:g}, which is no supply: each is a fraction of the "
                "nominal supply, above 0"
            )
        if scale in use.supply_scales[:k]:
            raise ElectromigrationError(
                f"{where}: its requirements' {only.name}.supply_scales states "
                f"{scale:g} twice: each supply once"
            )
    return use


def opt_out_problem(
    spec_class: type[Spec[Any, Any]] | None, no_check: str, target: str
) -> str | None:
    """What is wrong with a target's `no_electromigration_check`, `no_check`
    ("" for none), given its block's spec class (None for a block without a
    spec): the check needs it where nothing declares a DC state, and
    refuses it where the spec declares one, so that it can't go stale."""
    states = dc_states(spec_class) if spec_class is not None else ()
    if states and no_check:
        return (
            f"{target} lists no_electromigration_check ({no_check!r}), but its "
            f"spec declares DC states ({', '.join(s.name for s in states)}), "
            "which the check reads: remove it from its BUILD.bazel"
        )
    if not states and not no_check:
        why = (
            "has no spec"
            if spec_class is None
            else "has a spec that declares no DC state "
            f"(no_operating_point={no_operating_point_reason(spec_class)!r})"
        )
        return (
            f"{target} {why}, so the electromigration check has nothing to read: "
            'its target says so, with why, in its BUILD.bazel: no_electromigration_check = "why"'
        )
    return None


def conditions_of(spec: Spec[Any, Any], tech: Tech, target: str) -> list[Condition]:
    """The conditions at which the check simulates the DC states that
    `spec` declares: every MOSFET corner (`corners()`, the typical first),
    with resistors and capacitors typical, at each supply that the use
    states, at the junction temperature that it states. None (`[]`) where
    the spec declares no DC state. Raises ElectromigrationError for a PDK
    whose descriptor gives no limits and a use that states no lifetime,
    and TechError for one that no limits cover."""
    if not dc_states(type(spec)):
        return []
    if not tech.current_limits:
        raise ElectromigrationError(
            f"{target} on {tech.name}: {tech.name}'s descriptor gives no "
            "electromigration limits, which the check holds the layout's wires "
            "and cuts to: give it its sources' limits (`electromigration` in "
            "the descriptor, ElectromigrationRules in ic/ledare/pdk/pdk.proto)"
        )
    use = find_use(spec.requirements, target, tech.name)
    tech.limit_column(use.temperature.celsius)
    stated = (
        corners() * temperatures(use.temperature.celsius) * supplies(*use.supply_scales)
    )
    return list(stated.resolve(spec.pdk))


def described(conditions: Sequence[Condition]) -> str:
    """`conditions`, every combination of their corners, temperatures and
    supplies, for people: "tt, ff, ss, fs and sf, 125 °C, vdd 2.97, 3.3 and
    3.63 V"."""

    def listed(items: Sequence[str]) -> str:
        unique = list(dict.fromkeys(items))
        return (
            f"{', '.join(unique[:-1])} and {unique[-1]}"
            if len(unique) > 1
            else "".join(unique)
        )

    return (
        f"{listed([c.corner for c in conditions])}, "
        f"{listed([f'{c.temperature_c:g} °C' for c in conditions])}, "
        f"vdd {listed([f'{c.vdd:.4g}' for c in conditions])} V"
    )


def _state(spec: Spec[Any, Any], name: str) -> DcState:
    return next(s for s in dc_states(type(spec)) if s.name == name)


class _DcCurrents(Bench):
    """The devices' currents at a block's DC states, at one condition: the
    operating point, then a copy of each device held at its terminals'
    voltages (operating_point.py). The check declares one for each of its
    conditions (`catalog`)."""

    def __init__(self, spec: Spec[Any, Any], condition: Condition) -> None:
        self.spec = spec
        self.condition = condition

    def _bench(self, state: str) -> Block:
        return _state(self.spec, state).testbench(self.spec, self.condition)

    def _start(self, state: str) -> Step:
        bench = self._bench(state)
        return Step(
            simulations=(
                Simulation(
                    bench,
                    self.condition,
                    (Op(),),
                    operating_point.current_probes(bench, self.spec.dut),
                ),
            ),
            state=electromigration_pb2.DcCurrentsState(phase=0),
        )

    def _advance(self, data: MeasurementData, state: str) -> Step | Done:
        phase = data.state_as(electromigration_pb2.DcCurrentsState).phase
        bench = self._bench(state)
        if phase == 0:
            held = operating_point.held_devices(
                bench, self.spec.dut, data.sessions[0][0]
            )
            return Step(
                simulations=(Simulation(held, self.condition, (Op(),)),),
                state=electromigration_pb2.DcCurrentsState(phase=1),
            )
        if phase != 1:
            raise ValueError("unknown phase of the DC currents' measurement")
        done = electromigration_pb2.DcCurrentsState(phase=2)
        for device, terminals in operating_point.read_currents(
            bench, self.spec.dut, data.sessions[0][0]
        ).items():
            done.currents[device].amperes.update(terminals)
        return Done(state=done)

    @measurement(prepare=_start, advance=_advance, max_stages=2)
    def currents(
        self, data: MeasurementData, state: str
    ) -> dict[str, dict[str, float]]:
        done = data.state_as(electromigration_pb2.DcCurrentsState)
        return {
            device: dict(terminals.amperes)
            for device, terminals in done.currents.items()
        }


def catalog(
    spec: Spec[Any, Any] | None, conditions: Sequence[Condition]
) -> preparation.Catalog:
    """The simulations of the DC states that `spec` declares, at each of
    `conditions` (`conditions_of`), a bench each; none without either."""
    if spec is None or not conditions:
        return preparation.Catalog.empty()
    calls = [_DcCurrents.currents.call(state.name) for state in dc_states(type(spec))]
    return preparation.Catalog.for_bench(
        *(use(_DcCurrents(spec, condition), *calls) for condition in conditions)
    )


def _read(spec: Spec[Any, Any], benches: Sequence[object]) -> dict[At, Currents]:
    """Each DC state's currents at each condition, from `catalog`'s benches,
    prepared. Raises ElectromigrationError where two benches are at one
    condition, as `Condition.describe` says it, whose currents one entry
    would keep."""
    states = [state.name for state in dc_states(type(spec))]
    ats: list[tuple[At, _DcCurrents]] = []
    for bench in benches:
        assert isinstance(bench, _DcCurrents)
        ats += [(At(state, bench.condition.describe()), bench) for state in states]
    found = {at: bench for at, bench in ats}
    if len(found) != len(ats):
        twice = sorted(
            {at.describe() for at, _ in ats if sum(a == at for a, _ in ats) > 1}
        )
        raise ElectromigrationError(
            f"the DC states are simulated twice at one condition: {', '.join(twice)}"
        )
    return {at: bench.currents(at.state) for at, bench in found.items()}


def simulated(
    spec: Spec[Any, Any], conditions: Sequence[Condition]
) -> dict[At, Currents]:
    """Each DC state's currents at each of `conditions`, simulated in
    process, as many at once as LEDARE_WORKERS allows (`preparation.local`),
    as a sweep simulates them, and the test without its pool."""
    found = catalog(spec, conditions)
    if not found.entries:
        return {}
    with tempfile.TemporaryDirectory(prefix="ledare-electromigration-") as directory:
        planned, results = preparation.local(found, Path(directory))
        return _read(spec, found.bind(("bench", 0), planned, results))


def measure_layout(
    cell: Cell,
    package: circuit_pb2.Package,
    tech: Tech,
    spec: Spec[Any, Any] | None,
    target: str,
    simulate: Callable[[Spec[Any, Any], Sequence[Condition]], Mapping[At, Currents]],
    no_check: str = "",
) -> tuple[verification_pb2.ElectromigrationReport, list[str]]:
    """The current in the wires and cuts of `cell`, the layout of `package`,
    by `target`, whose block's spec is `spec` (None for a block without
    one), on `tech`'s PDK, at every state at every condition
    (`conditions_of`), whose currents `simulate` gives; and what the
    network can't carry as drawn (`measure_entering`), which the report's
    `error` says too. Reported as unchecked: a target that opts out
    (`no_check`), a block without a DC state and a cell that places others
    (`places_others`). Raises ValueError (ElectromigrationError, or
    TechError) for a PDK without limits, a use that states no lifetime, or
    that no limits cover, and for a layout or a circuit that the check
    can't measure."""
    report = verification_pb2.ElectromigrationReport(cell=cell.name, pdk=tech.name)
    if no_check:
        report.unchecked = no_check
    elif spec is None:
        report.unchecked = f"{target} has no spec"
    elif not dc_states(type(spec)):
        report.unchecked = (
            f"its spec declares no DC state: {no_operating_point_reason(type(spec))}"
        )
    elif cell.instances:
        report.unchecked = f"{cell.name} {places_others(cell)}"
    if report.unchecked:
        return report, []
    assert spec is not None
    conditions = conditions_of(spec, tech, target)
    measured, problems = measure(
        cell,
        package,
        tech,
        conditions[0].temperature_c,
        simulate(spec, conditions),
    )
    measured.conditions = described(conditions)
    measured.error = "\n".join(problems)
    return measured, problems


def check(
    cell: Cell,
    package: circuit_pb2.Package,
    tech: Tech,
    spec: Spec[Any, Any] | None,
    spec_class: type[Spec[Any, Any]] | None,
    target: str,
    no_check: str,
    known: Mapping[tuple[str, str], Known],
    simulate: Callable[[Spec[Any, Any], Sequence[Condition]], Mapping[At, Currents]],
) -> tuple[verification_pb2.ElectromigrationReport, list[str]]:
    """The electromigration check of `cell`, the layout of `package`, by
    `target`, whose block's spec is `spec` (of `spec_class`, both None for a
    block without one), on `tech`'s PDK; its report and what fails it.
    `simulate` gives each DC state's currents at each condition. Its
    target's opt-out (`no_check`) must say what the spec does
    (`opt_out_problem`); a shortfall must be what `known` lists, and a
    listed one is stale where the check measures nothing
    (`measure_layout`)."""
    report = verification_pb2.ElectromigrationReport(cell=cell.name, pdk=tech.name)
    problem = opt_out_problem(spec_class, no_check, target)
    if problem is not None:
        return report, [problem]
    try:
        measured, problems = measure_layout(
            cell, package, tech, spec, target, simulate, no_check
        )
    except ValueError as error:
        # ElectromigrationError (a PDK without limits, a use without a
        # lifetime), or TechError for a use that no limits cover.
        report.error = str(error)
        return report, [str(error)]
    if measured.unchecked:
        stale = [
            f"known_overcurrents lists {layer} of {net}, which the check doesn't "
            f"measure on {tech.name}: {measured.unchecked}"
            for net, layer in sorted(known)
        ]
        return measured, stale
    return measured, problems + known_problems(measured, known)


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def _outputs() -> Path:
    directory = os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR")
    return Path(directory) if directory else Path(tempfile.mkdtemp())


def _import(reference: str) -> object:
    module_name, _, attribute = reference.partition(":")
    return getattr(importlib.import_module(module_name), attribute)


def _spec_class(reference: str) -> type[Spec[Any, Any]]:
    spec_class = _import(reference)
    if not (isinstance(spec_class, type) and issubclass(spec_class, Spec)):
        raise TypeError(f"{reference} is not a Spec")
    return spec_class


def _spec(
    args: argparse.Namespace,
    pdk: pdk_lib.Pdk,
    package: circuit_pb2.Package,
    resolve: Callable[[str], Path],
) -> Spec[Any, Any]:
    """The block's spec, with its schematic under test, built from its
    generator and parameters, which must give the circuit `package`, and
    with its use's requirements."""
    generator = _import(args.generator)
    if not isinstance(generator, Generator):
        raise TypeError(f"{args.generator} is not a schematic generator")
    spec_class = _spec_class(args.spec)
    params = parameters.parse(
        resolve(args.parameters_file).read_text(),
        generator.parameters_type,
        args.parameters_file,
    )
    schematic = generator(params, pdk)
    if schematic.package != package:
        raise ValueError(
            f"{args.generator} doesn't build the circuit that was laid out, "
            f"{package.top}, from {args.parameters_file}"
        )
    requirements = requirements_lib.read(
        spec_class,
        resolve(args.requirements_file) if args.requirements_file else None,
        f"{args.spec} on {pdk.name}",
    )
    return spec_class(schematic, pdk, params, requirements=requirements)


def run_check(args: argparse.Namespace) -> bool:
    pdk = pdk_lib.load(args.pdk)
    tech = Tech(pdk)
    package = circuit_pb2.Package.FromString(_runfile(args.circuit).read_bytes())
    library = cell_pb2.Library.FromString(_runfile(args.cells).read_bytes())
    if library.top != package.top:
        raise ValueError(
            f"{args.cells} has the cells of {library.top}, not of {package.top}"
        )
    cell = from_library(library)
    spec_class = _spec_class(args.spec) if args.spec else None
    spec = _spec(args, pdk, package, _runfile) if args.spec else None

    def simulate(
        spec: Spec[Any, Any], conditions: Sequence[Condition]
    ) -> Mapping[At, Currents]:
        if not args.simulation_manifest:
            return simulated(spec, conditions)
        found = catalog(spec, conditions)
        planned = preparation_pb2.Preparation.FromString(
            _runfile(args.simulation_manifest).read_bytes()
        )
        results = preparation.Results.from_runfiles(
            args.simulation_results, args.simulation_mismatch_results
        )
        found.validate(planned, complete=True)
        return _read(spec, found.bind(("bench", 0), planned, results))

    report, problems = check(
        cell,
        package,
        tech,
        spec,
        spec_class,
        args.block,
        args.no_electromigration_check,
        known_overcurrents(args.known),
        simulate,
    )
    path = _outputs() / "electromigration_report.textproto"
    path.write_text(text_format.MessageToString(report))
    print(summary(report))
    print(f"Report: {path}")
    if problems:
        print("\nThe electromigration check fails:")
        for problem in problems:
            print(f"  {problem}")
    return not problems


def run_plan(args: argparse.Namespace) -> bool:
    """Plans the pool's simulations of the DC states, or none where the
    check simulates nothing (a block without a DC state, a cell that
    places others) or fails before simulating (a PDK without limits, a use
    without a lifetime), which the test reports."""
    if os.environ.get("LEDARE_WORKERS", "1") != "1":
        raise ValueError("electromigration planning must use one CPU")
    pdk = pdk_lib.load(args.pdk)
    tech = Tech(pdk)
    package = circuit_pb2.Package.FromString(Path(args.circuit).read_bytes())
    library = cell_pb2.Library.FromString(Path(args.cells).read_bytes())
    spec = _spec(args, pdk, package, Path) if args.spec else None
    conditions: list[Condition] = []
    if spec is not None and not from_library(library).instances:
        try:
            conditions = conditions_of(spec, tech, args.block)
        except ValueError:
            # The test reports it: ElectromigrationError, or TechError.
            conditions = []
    found = catalog(spec, conditions)
    previous = (
        preparation_pb2.Preparation.FromString(
            Path(args.simulation_previous).read_bytes()
        )
        if args.simulation_previous
        else None
    )
    planned = preparation.plan_batch(
        found,
        previous,
        preparation.Results(
            [Path(path) for path in args.simulation_results],
            [Path(path) for path in args.simulation_mismatch_results],
        ),
        Path(args.simulation_requests_out),
        args.simulation_batch_index,
        args.simulation_batch_count,
        args.simulation_stages,
    )
    if args.simulation_final and (
        any(not item.complete for item in planned.invocations)
        or any(Path(args.simulation_requests_out).iterdir())
    ):
        raise ValueError("the DC states' currents exceeded their allocated stages")
    Path(args.simulation_plan_out).write_bytes(
        planned.SerializeToString(deterministic=True)
    )
    return True


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(
        description="Checks the current in a block's wires and cuts."
    )
    commands = parser.add_subparsers(dest="command", required=True)
    checking = commands.add_parser("check")
    planning = commands.add_parser("plan")
    for command in (checking, planning):
        command.add_argument("--pdk", required=True)
        command.add_argument("--circuit", required=True)
        command.add_argument("--cells", required=True)
        # The target, as errors name it.
        command.add_argument("--block", required=True)
        command.add_argument("--generator", required=True)
        command.add_argument("--spec")
        command.add_argument("--parameters-file")
        command.add_argument("--requirements-file")
        command.add_argument("--simulation-results", action="append", default=[])
        command.add_argument(
            "--simulation-mismatch-results", action="append", default=[]
        )
    checking.add_argument("--no-electromigration-check", default="")
    checking.add_argument(
        "--known", action="append", default=[], help="<net>|<layer>|<at_most>|<why>"
    )
    checking.add_argument("--simulation-manifest")
    planning.add_argument("--input-paths", action="store_true")
    planning.add_argument("--simulation-plan-out", required=True)
    planning.add_argument("--simulation-requests-out", required=True)
    planning.add_argument("--simulation-previous")
    planning.add_argument("--simulation-batch-index", type=int, default=0)
    planning.add_argument("--simulation-batch-count", type=int, default=1)
    planning.add_argument("--simulation-stages", type=int, default=2)
    planning.add_argument("--simulation-final", action="store_true")
    # A file of arguments, one a line, is named by its path in the runfiles.
    args = arguments.parse(parser, argv)
    run = run_check if args.command == "check" else run_plan
    return 0 if run(args) else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
