"""The electromigration check: the current in each of a layout's wires and
cuts, at the DC states and over the periods of the activities that the
block's spec declares, against the PDK's limits at the junction
temperature that its use states
(ic/ledare/docs/proposals/electromigration.md).

The currents are each device's at each DC state (`@operating_point`) and
over each activity's period (`@activity`), simulated with the block's
schematic under test at the use's temperature, at every combination of a
MOSFET corner (`corners()`) and a corner of the resistors and capacitors
(`passive_corners()`), and each supply that the use states
(`conditions_of`): at a DC state, as
`operating_point.device_currents` gives them, the current into each
terminal of a copy of the device held at its terminals' voltages; over an
activity, the period that its transient ends with, through a 0 V source
at each terminal of the device placed in a copy of the activity's
testbench (`operating_point.metered`), as ngspice reports currents only
of sources. A MOSFET's is shared equally by its fingers, which
`fingers.fingers` finds in the drawn cell with their source and drain, at
those, at the poly over their channels, their gates, and at the tap of
its bulk's net nearest each; a resistor's by its strips, at their heads,
and its body's at the tap nearest each; a MIM capacitor's by its plates,
by their areas, where they face each other, over that area of each
(`plates`, `Inlets`); a resistor or a capacitor that draws less than
1 pA at every time, as a capacitor at a DC state, draws none. The
check takes, wire by wire, the worst of every state and activity at every
condition: of a DC state's current, its size, held to
the PDK's unidirectional limit, of a steady current; of an activity's, as
the network is linear, from one solution per region where current
enters, each of the `FIGURES` over the period, exactly for currents
linear between the transient's times (`_over_period`): its time average
to the unidirectional limit, and, where the PDK gives a bidirectional
limit (GF180MCU), its average over the direction with the higher peak to
it, else each direction's average to the unidirectional limit (SKY130),
and its RMS to the RMS limit where the PDK gives one (SKY130's metals).

A cell that places others, a block of blocks, is measured flat (`Flat`):
every shape of the cells placed in it, at every level, where it is in the
cell, on its net as the cell names it, its own pins where a parent joins
it, and its devices at every level, named as its flat netlist names them,
"XX1.M1", whose currents the cell's own states and activities give, so
that its wires carry its children's currents, and theirs its. A wire or
cut over its limit counts against the cell wherever it lies, in a
child's cell too, as the check has no figure of the child's own to
compare it with; the report names the instance one level down that
holds it whole, and the child whose own target lists it too
(`mark_inner`).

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
use's temperature, each with the state or activity, the condition, the set
of resistances, the exit and the figure at which it is worst, and every
wire (a straight
run of cross-sections, `_wires`) and cut over its limit, which fails the
test unless the block's `known_overcurrents` lists its net and layer with
the worst ratio it accepts. The target
of a block whose spec declares no DC state and no activity (or which has
no spec) lists `no_electromigration_check = "why"` in its BUILD.bazel,
and no other may: the check reports it as unchecked. A PDK whose
descriptor gives no limits fails the check, naming the PDK, rather than
leaving its blocks unchecked.

    electromigration check --cells=<rlocation> --circuit=<rlocation>
        --pdk=gf180mcuD --block=<label> --generator=module:function
        [--spec=module:Class --parameters-file=<rlocation>
        --requirements-file=<rlocation>]
        [--no-electromigration-check=<why>]
        [--known=<net>|<layer>|<at_most>|<why> ...]
        [--child=<field>|<target>|<module:function>|<rlocation> ...]
        [--known-child=<field>|<net>|<layer>|<at_most>|<why> ...]
        [--simulation-manifest=<rlocation> --simulation-results=<rlocation> ...]
    electromigration plan --circuit=<path> ... --simulation-plan-out=<path> ...

`check` is the test, `:<block>_<pdk>_electromigration`, which reads the
cells and the circuit that the block's layout action drew, and its DC
states' and activities' currents from its pool of simulations, which
`plan` plans from the circuit alone; given no pool, it simulates them
itself. Its report, an ElectromigrationReport textproto, goes to Bazel's
undeclared outputs.
"""

from __future__ import annotations

import argparse
import importlib
import math
import os
import sys
import tempfile
from collections import defaultdict
from collections.abc import Callable, Iterable, Iterator, Mapping, Sequence
from dataclasses import dataclass, field
from functools import partial
from pathlib import Path
from typing import Any, Literal, NamedTuple

import numpy as np
import numpy.typing as npt
from google.protobuf import text_format
from python.runfiles import runfiles
from scipy import sparse
from scipy.sparse import linalg as sparse_linalg

from ic.ledare import arguments, parameters
from ic.ledare import child as child_lib
from ic.ledare import requirements as requirements_lib
from ic.ledare.child import Child
from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import (
    cell_pb2,
    electromigration_pb2,
    fingers,
    names,
    operating_point,
    verification_pb2,
)
from ic.ledare.layout.cell import Cell, Nets, Pin, Shape, from_library
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.tech import NODE_LAYERS, RESISTANCES, Resistances, Tech
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic.schematic import Block, Generator
from ic.ledare.sim.simulator import Op
from ic.ledare.spec import preparation, preparation_pb2
from ic.ledare.spec.bench import (
    Bench,
    BenchUse,
    Done,
    MeasurementData,
    Simulation,
    Step,
    measurement,
    use,
)
from ic.ledare.spec.conditions import (
    Condition,
    corners,
    passive_corners,
    supplies,
    temperatures,
)
from ic.ledare.spec.spec import (
    DcState,
    DeclaredActivity,
    Spec,
    activities,
    dc_states,
    no_activity_reason,
    no_operating_point_reason,
)


class ElectromigrationError(ValueError):
    """A layout, a use or a target that the check can't measure as it is."""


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
    on diffusion or a tap, its implant, where its middle is in the cell, in
    nm, and which placed cell draws it."""

    layer: str
    cuts: int
    below: str
    implant: str
    x_nm: float
    y_nm: float
    # The instance one level down whose cell draws every cut of it, with its
    # net as that cell names it, as `Flat.held`; "" and "" for the cell's own.
    held: tuple[str, str] = ("", "")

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
    # current that enters the region by their cuts; and the cells of a
    # capacitor's plate where its current enters (`Face`), by the plate's
    # shape's index, each a node and its area, which share it by their
    # areas.
    contacts: dict[int, list[tuple[int, float]]] = field(default_factory=dict)
    # Which instance one level down holds each of `shapes`, with its net as
    # that instance's cell names it, as `Flat.held`.
    held: dict[str, list[tuple[str, str]]] = field(default_factory=dict)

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

    def holder(self, section: Section) -> tuple[str, str]:
        """The instance one level down whose cell holds every shape that
        `section` crosses, with the net as that cell names them, as
        `Flat.held`; "" and "" where the cell's own shapes are among them,
        or another instance's, or the cell names them as two nets."""
        rects = self.shapes.get(section.layer, [])
        held = self.held.get(section.layer, [("", "")] * len(rects))
        found = {h for r, h in zip(rects, held) if section.crosses(r)}
        return found.pop() if len(found) == 1 else ("", "")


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


@dataclass(frozen=True)
class Flat:
    """A cell and the cells placed in it, at every level, as one, which the
    check measures: `cell`, every shape where it is in the cell
    (`Cell.flat`), on its net as the cell names it (`Nets`), and the cell's
    own pins, where a parent joins it; for each shape, the path of the
    instances that it is in ("" for the cell's own, "X1/X3" two levels
    down), and `held`, the instance one level down whose cell holds it,
    with its net as that cell names it ("" and "" for the cell's own), whose
    own test checks that cell (decisions/verification.md, "A placed
    block's shortfall in a parent's wires is the block's only where its
    own test lists it, ..."); and `hierarchy`, the cell as drawn, in which
    fingers.py finds its devices' fingers."""

    cell: Cell
    paths: tuple[str, ...]
    held: tuple[tuple[str, str], ...]
    hierarchy: Cell
    nets: Nets

    @staticmethod
    def of(cell: Cell, package: circuit_pb2.Package) -> Flat:
        """`cell`, the layout of `package`'s top module, flat. Raises
        ElectromigrationError for a cell drawn elsewhere (`Cell.external`),
        in it or placed in it, whose shapes, and so whose devices' currents,
        the check doesn't know."""
        external = [
            f"{path} ({placed.name})" if path else placed.name
            for path, placed in _cells(cell)
            if placed.external is not None
        ]
        if external:
            raise ElectromigrationError(
                f"{cell.name} has cells drawn elsewhere, whose shapes the check "
                f"doesn't know: {', '.join(external)}"
            )
        nets = Nets(cell, package)
        inner = {i.name: Nets(i.cell, package) for i in cell.instances}
        flat = Cell(cell.name)
        paths: list[str] = []
        held: list[tuple[str, str]] = []
        for path, shape in cell.flat():
            flat.add(shape.layer, shape.rect, nets.net(path, shape.net))
            paths.append(path)
            instance, _, below = path.partition("/")
            held.append(
                (instance, inner[instance].net(below, shape.net)) if path else ("", "")
            )
        flat.pins = list(cell.pins)
        flat.freeze()
        return Flat(flat, tuple(paths), tuple(held), cell, nets)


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


@dataclass(frozen=True)
class Face:
    """Where a capacitor's current enters one of its plates: its region's
    key (`Inlets`), the plate's shape, by its index among the cell's, its
    layer, and where it faces the other plate, through which the current
    enters it, spread evenly (decisions/verification.md, "A capacitor's
    current enters its plates where they face each other")."""

    key: int
    plate: int
    layer: str
    rect: Rect


def plates(shapes: Sequence[Shape], tech: Tech) -> list[tuple[Face, Face]]:
    """Where the current of each MIM capacitor of `shapes` enters its
    plates (`Face`), a top plate's and its bottom plate's: each top plate,
    a shape with a net on the layer of a capacitor's top plate in the PDK's
    layout rules, over its own area, its key its shape's index; and its
    bottom plate, the shapes of a net on the bottom plate's layer that the
    top plate overlaps, by the first of them, over the same area, as the
    bottom plate encloses the top, its key the number of shapes past the
    top plate's, so that each top plate's face of a bottom plate that
    several share is its own, and two capacitors on one bottom plate let
    each its current in under its own top plates. Raises
    ElectromigrationError for a top plate over no bottom plate, or over
    bottom plates of two nets."""
    found: list[tuple[Face, Face]] = []
    kinds = {(c.plate, c.bottom) for c in tech.rules.capacitors}
    for plate_layer, bottom_layer in sorted(kinds):
        bottoms = _Index()
        for k, shape in enumerate(shapes):
            if shape.layer == bottom_layer and shape.net:
                bottoms.add(k, shape.rect)
        for k, shape in enumerate(shapes):
            if shape.layer != plate_layer or not shape.net:
                continue
            under = [
                j
                for j in bottoms.near(shape.rect)
                if shapes[j].rect.overlaps(shape.rect)
            ]
            nets = {shapes[j].net for j in under}
            if len(nets) != 1:
                raise ElectromigrationError(
                    f"the capacitor's top plate of {shape.net} at {shape.rect} is "
                    f"over {' and '.join(sorted(nets)) or 'no'} {bottom_layer} of "
                    "a net, its bottom plate, not one"
                )
            found.append(
                (
                    Face(k, k, plate_layer, shape.rect),
                    Face(len(shapes) + k, under[0], bottom_layer, shape.rect),
                )
            )
    return found


def networks(
    cell: Cell,
    tech: Tech,
    size: float = MESH_SIZE,
    aspect: float = MESH_ASPECT,
    held: Sequence[tuple[str, str]] = (),
) -> dict[str, Network]:
    """Each net's resistor network, by net, built from `cell`'s shapes and
    pins, a cell that places none (a placed cell's are measured in it flat:
    `Flat`), its metal on each layer meshed within the bounds `size` and
    `aspect` (`MESH_SIZE`, `MESH_ASPECT`), and where a capacitor's current
    enters each of its plates (`plates`); `held` says which instance one
    level down holds each shape, as `Flat.held`, none if empty. Raises
    ElectromigrationError for a cell that places others, for two shapes of
    a net's metal that overlap only at a corner, narrowly (`_corners`), and
    for a pin whose middle or ends, where the current leaves it, aren't
    over metal of its net."""
    if cell.instances:
        raise ElectromigrationError(
            f"{cell.name} places other cells "
            f"({', '.join(i.name for i in cell.instances)}): measure it flat (Flat)"
        )
    shapes = list(cell.shapes)
    region_of = regions(shapes)
    faces = [face for pair in plates(shapes, tech) for face in pair]
    owners = list(held) or [("", "")] * len(shapes)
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
            [face for face in faces if shapes[face.plate].net == net],
            owners,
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
        faces: Sequence[Face],
        owners: Sequence[tuple[str, str]],
    ) -> None:
        self.net = net
        self.shapes = shapes
        self.members = members
        self.region_of = region_of
        self.pins = pins
        self.tech = tech
        self.implants = implants
        self.faces = faces
        self.owners = owners
        self.index: dict[str, _Index] = defaultdict(_Index)
        for k in members:
            self.index[shapes[k].layer].add(k, shapes[k].rect)
        wires = set(tech.wires)
        self.rects: dict[str, list[Rect]] = defaultdict(list)
        self.held: dict[str, list[tuple[str, str]]] = defaultdict(list)
        for k in members:
            if shapes[k].layer in wires:
                self.rects[shapes[k].layer].append(shapes[k].rect)
                self.held[shapes[k].layer].append(owners[k])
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
        self.contacts: dict[int, list[tuple[int, float]]] = defaultdict(list)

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
        self._faces()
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
            dict(self.held),
        )

    def _faces(self) -> None:
        """Where a capacitor's current enters each of its plates of the net:
        the cells of the plate's mesh over the area where it faces the other
        plate, each a share of it by its area there."""
        for face in self.faces:
            mesh, first = self.meshes[face.layer]
            r = face.rect
            for k in mesh.over(r):
                x0, y0, x1, y1 = mesh.cells[k]
                area = (min(x1, r.x1) - max(x0, r.x0)) * (min(y1, r.y1) - max(y0, r.y0))
                self.contacts[face.key].append((first + k, area))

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
        holders = {self.owners[k] for k in array}
        self.cuts.append(
            Cut(
                layer,
                len(array),
                below_layer,
                implant,
                (box.x0 + box.x1) / 2,
                (box.y0 + box.y1) / 2,
                holders.pop() if len(holders) == 1 else ("", ""),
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


@dataclass(frozen=True)
class Waveforms:
    """The currents of a period of an activity: into each terminal of each
    device of the block, by the device's name in its flat netlist and the
    terminal, in amperes, at each of `times`, in seconds, which run from
    the period's start to its end, between which a current is linear."""

    times: npt.NDArray[np.float64]
    currents: Mapping[str, Mapping[str, npt.NDArray[np.float64]]]

    @staticmethod
    def over(
        times: npt.NDArray[np.float64],
        currents: Mapping[str, Mapping[str, npt.NDArray[np.float64]]],
        start: float,
        stop: float,
    ) -> Waveforms:
        """`currents` at `times`, a transient's, from `start`, where each is
        interpolated, to `stop`, the transient's last time."""
        if not times[0] <= start < stop <= times[-1] * (1 + 1e-9):
            raise ElectromigrationError(
                f"the period from {start:g} s to {stop:g} s isn't within the "
                f"transient's {times[0]:g} s to {times[-1]:g} s"
            )
        keep = times > start
        kept = np.concatenate([[start], times[keep]])
        return Waveforms(
            kept,
            {
                device: {
                    terminal: np.concatenate(
                        [[float(np.interp(start, times, values))], values[keep]]
                    )
                    for terminal, values in terminals.items()
                }
                for device, terminals in currents.items()
            },
        )


# What the check reads of a DC state, or of a period of an activity.
Measured = Currents | Waveforms


class At(NamedTuple):
    """A DC state or an activity, by the name of the spec's method that
    builds it, at a condition, as `Condition.describe` says it: where the
    check takes a block's currents."""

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


# A current, in amperes: a DC state's, or an activity's at each time of its
# period.
Amperes = float | npt.NDArray[np.float64]


@dataclass(frozen=True)
class Entering:
    """The current that enters each diffusion, tap and poly region of a
    cell's nets (`regions`) at a DC state, in amperes, by the region; and
    the sum of the sizes of the devices' currents that make it up, which
    the balance of what nothing leads out of is held to (KCL_TOLERANCE).
    Over a period of an activity, each at each of `times`, its
    `Waveforms.times`; None at a DC state."""

    amperes: Mapping[int, Amperes]
    gross: Mapping[int, Amperes]
    times: npt.NDArray[np.float64] | None = None


@dataclass(frozen=True)
class Inlets:
    """Where each device of a cell's circuit, at every level of its
    hierarchy, lets its current into the cell's nets, found once from its
    shapes, for its currents at every state and condition: each `(device,
    terminal, region, part, parts)`, a region (`regions`, or a capacitor's
    plate, `plates`) that `part` of `parts` of the terminal's current
    enters: a MOSFET's is shared equally by its fingers, at their sources
    and drains, at the poly over their channels, their gates, and at the
    tap of its bulk's net nearest each (`_nearest_tap`); a resistor's by
    its strips, at their heads, and its body's at the tap nearest each
    strip; and a capacitor's by its plates, by their areas, where they face
    each other. A device is named as in the flat netlist of the cell's
    module (`names.inside`), "XX1.M1" for M1 of instance X1."""

    inlets: list[tuple[str, str, int, float, float]]
    # Each device's kind, by its name in the flat netlist, and the resistors
    # and capacitors, which draw current only where the cell has their
    # strips or their plates.
    kinds: Mapping[str, str | None]
    passives: Mapping[str, str]
    drawn: frozenset[str]

    def entering(self, measured: Measured) -> Entering:
        """The current that enters each region at a DC state whose devices
        draw `measured`, or at each time of a period of an activity; none of
        a resistor or a capacitor that draws less than 1 pA at every time.
        Raises ElectromigrationError for a device of another kind than a
        MOSFET, a resistor or a capacitor that draws current, and for a
        resistor or a capacitor that draws current where the cell has none
        of its strips or its plates."""
        if isinstance(measured, Waveforms):
            currents, times = measured.currents, measured.times
        else:
            currents, times = measured, None
        for name, device in currents.items():
            kind = self.kinds.get(name)
            if kind in (None, *_PLACED):
                continue
            if _draws(device.values()):
                raise ElectromigrationError(
                    f"{name}, a {kind}, draws current, and the check knows only how "
                    "MOSFETs', resistors' and capacitors' enters their nets"
                )
        # Each strip is a resistor's and each plate a capacitor's, and each
        # that draws current has them, or its current would enter nothing.
        for name, what in sorted(self.passives.items()):
            if name not in self.drawn and _draws(currents.get(name, {}).values()):
                raise ElectromigrationError(
                    f"{name}, {what}, draws current, and the cell has none of its "
                    f"{_PARTS[self.kinds[name] or '']}"
                )
        # A resistor or a capacitor that draws less than 1 pA at every time
        # draws none, as the check reads "draws current" above, where it
        # needs no strips or plates: a capacitor at a DC state, whose
        # current is the simulator's rounding, and a resistor in series
        # with one.
        quiet = {
            name
            for name in self.passives
            if not _draws(currents.get(name, {}).values())
        }
        found: dict[int, Amperes] = defaultdict(float)
        gross: dict[int, Amperes] = defaultdict(float)
        for device, terminal, region, part, parts in self.inlets:
            if device in quiet:
                continue
            amperes = currents.get(device, {}).get(terminal, 0.0) * part / parts
            # Into the net, out of the device.
            found[region] = found[region] - amperes
            gross[region] = gross[region] + abs(amperes)
        return Entering(dict(found), dict(gross), times)


# The kinds of device whose current the check lets into the cell's nets,
# and, of the passives, what of their drawing it enters at.
_PLACED = ("mosfet", "pdk_resistor", "pdk_capacitor")
_PARTS = {
    "pdk_resistor": "strips, the bodies of the PDK's resistor cells between heads of its nets",
    "pdk_capacitor": "plates, the PDK's MIM capacitors' top plates over bottom plates of its nets",
}


def _draws(currents: Iterable[Amperes]) -> bool:
    """Whether any of `currents`, at any time, is 1 pA or more."""
    return any(bool(np.any(np.abs(amperes) > _FLOOR)) for amperes in currents)


def _nearest_tap(
    rect: Rect, taps: Sequence[int], shapes: Sequence[Shape]
) -> int | None:
    """Of `taps`, shapes of a net's taps, the nearest to `rect`, where a
    bulk's or a body's current from `rect` enters the net's metal: the
    well or the substrate carries it to the nearest, as it carries it
    least far, and the check has no network of the well's resistance that
    would share it; the first of those as near. None if there are none:
    its current then leaves the cell through the substrate, past its
    wires."""
    if not taps:
        return None
    return min(taps, key=lambda k: (rect.distance(shapes[k].rect), k))


def _flat_name(path: str, name: str) -> str:
    """Device or net `name` of the cell placed at `path` ("X1/X3"), as the
    flat netlist of the top module names it (`names.inside`): "XX1.XX3.M1"."""
    for instance in reversed(path.split("/") if path else []):
        name = names.inside(instance, name)
    return name


def inlets(cell: Cell, package: circuit_pb2.Package, tech: Tech) -> Inlets:
    """Where each device of `package`'s top module, which `cell` draws, and
    of the modules that it places, at every level, lets its current into
    `cell`'s nets, measured flat (`Flat`, `Inlets`). Raises
    ElectromigrationError for a finger without diffusion beside its channel
    or poly with a net over it, a resistor body without two heads, and
    resistor strips or capacitor plates between two nets that the module's
    resistors or capacitors on them don't have as many of."""
    return _inlets(Flat.of(cell, package), package, tech)


def _inlets(flat: Flat, package: circuit_pb2.Package, tech: Tech) -> Inlets:
    """`inlets` of `flat`'s cell."""
    shapes = list(flat.cell.shapes)
    region_of = regions(shapes)
    modules = {m.name: m for m in package.modules}
    taps: dict[str, list[int]] = defaultdict(list)
    polys = _Index()
    for k, shape in enumerate(shapes):
        if shape.layer == "tap" and shape.net:
            taps[shape.net].append(k)
        if shape.layer == "poly" and shape.net:
            polys.add(k, shape.rect)
    # Each placed cell's module's devices, by its path, and their kinds by
    # their flat names.
    placed = {
        path: modules[cell.name].netlist.devices
        for path, cell in _cells(flat.hierarchy)
        if cell.name in modules
    }
    kinds = {
        _flat_name(path, d.name): d.WhichOneof("kind")
        for path, devices in placed.items()
        for d in devices
    }
    found: list[tuple[str, str, int, float, float]] = []
    counted: dict[str, int] = defaultdict(int)
    every = fingers.fingers(flat.hierarchy, package)
    for finger in every:
        if not finger.dummy:
            counted[finger.name] += 1
    bulks = {
        (path, d.name): d.mosfet.b
        for path, devices in placed.items()
        for d in devices
        if d.WhichOneof("kind") == "mosfet"
    }
    for finger in every:
        if finger.dummy:
            continue
        parts = counted[finger.name]
        name = _flat_name(finger.path, finger.device)
        source = finger.source or _ENDS[finger.direction][0]
        for terminal, side in (("s", source), ("d", _OPPOSITE[source])):
            beside = _beside(finger.channel, side, shapes)
            if not beside:
                raise ElectromigrationError(
                    f"{finger.name}'s finger at {finger.channel} has no diffusion "
                    f"on its {side}"
                )
            found.append((name, terminal, region_of[beside[0]], 1.0, parts))
        gate = next(
            (
                k
                for k in sorted(polys.near(finger.channel))
                if shapes[k].rect.overlaps(finger.channel)
            ),
            None,
        )
        if gate is None:
            raise ElectromigrationError(
                f"{finger.name}'s finger at {finger.channel} has no poly with a "
                "net over it, its gate"
            )
        found.append((name, "g", region_of[gate], 1.0, parts))
        bulk = flat.nets.net(finger.path, bulks.get((finger.path, finger.device), ""))
        tap = _nearest_tap(finger.channel, taps.get(bulk, []), shapes)
        if tap is not None:
            found.append((name, "b", region_of[tap], 1.0, parts))
    passives: dict[str, str] = {}
    drawn: set[str] = set()
    # Each resistor and capacitor by the path of the cell that draws it,
    # with its terminals' nets as the top cell names them.
    resistors: dict[str, list[tuple[str, circuit_pb2.PdkResistor]]] = defaultdict(list)
    capacitors: dict[str, list[tuple[str, circuit_pb2.PdkCapacitor]]] = defaultdict(
        list
    )
    for path, devices in placed.items():
        for d in devices:
            name = _flat_name(path, d.name)
            if d.WhichOneof("kind") == "pdk_resistor":
                r = d.pdk_resistor
                resistors[path].append((name, r))
                passives[name] = (
                    f"a resistor between {flat.nets.net(path, r.a)} and "
                    f"{flat.nets.net(path, r.b)}"
                )
            elif d.WhichOneof("kind") == "pdk_capacitor":
                c = d.pdk_capacitor
                capacitors[path].append((name, c))
                passives[name] = (
                    f"a capacitor between {flat.nets.net(path, c.a)} and "
                    f"{flat.nets.net(path, c.b)}"
                )
    strips = _strips(shapes, tech)
    by_nets: dict[tuple[str, frozenset[str]], list[tuple[int, int, int]]] = defaultdict(
        list
    )
    for heads in strips:
        nets = frozenset(shapes[h].net for h in heads[:2])
        by_nets[(flat.paths[heads[2]], nets)].append(heads)
    for (path, nets), found_strips in sorted(
        by_nets.items(), key=lambda item: (item[0][0], sorted(item[0][1]))
    ):
        names_ = sorted(
            (
                (n, r)
                for n, r in resistors.get(path, [])
                if {flat.nets.net(path, r.a), flat.nets.net(path, r.b)} == set(nets)
            ),
            key=lambda item: item[0],
        )
        drawn.update(n for n, _ in names_)
        expected = sum(r.multiplier for _, r in names_)
        if len(found_strips) != expected:
            raise ElectromigrationError(
                f"the cell has {len(found_strips)} resistor strips between "
                f"{' and '.join(sorted(nets))}{_in(path)}, where the module's "
                f"resistors on them ({', '.join(n for n, _ in names_) or 'none'}) "
                f"have {expected}"
            )
        for first, second, body in found_strips:
            heads = (first, second)
            for name, device in names_:
                for terminal in ("a", "b"):
                    net = flat.nets.net(path, getattr(device, terminal))
                    head = next(h for h in heads if shapes[h].net == net)
                    # A resistor whose ends the cell joins: one end a head.
                    if len(nets) == 1 and terminal == "b":
                        head = heads[1]
                    found.append(
                        (name, terminal, region_of[head], 1.0, len(found_strips))
                    )
                tap = _nearest_tap(
                    shapes[body].rect,
                    taps.get(flat.nets.net(path, device.body), []),
                    shapes,
                )
                if tap is not None:
                    found.append((name, "body", region_of[tap], 1.0, len(found_strips)))
    # Each top plate and its bottom plate, by the path of the cell that
    # draws them and their nets as the top cell names them.
    by_plates: dict[tuple[str, str, str], list[tuple[Face, Face]]] = defaultdict(list)
    for top, bottom in plates(shapes, tech):
        key = (flat.paths[top.plate], shapes[top.plate].net, shapes[bottom.plate].net)
        by_plates[key].append((top, bottom))
    for (path, a, b), pairs in sorted(by_plates.items()):
        names_c = sorted(
            (
                (n, c)
                for n, c in capacitors.get(path, [])
                if (flat.nets.net(path, c.a), flat.nets.net(path, c.b)) == (a, b)
            ),
            key=lambda item: item[0],
        )
        drawn.update(n for n, _ in names_c)
        expected = sum(c.multiplier for _, c in names_c)
        if len(pairs) != expected:
            raise ElectromigrationError(
                f"the cell has {len(pairs)} capacitor top plates of {a} over "
                f"bottom plates of {b}{_in(path)}, where the module's capacitors "
                f"on them ({', '.join(n for n, _ in names_c) or 'none'}) have "
                f"{expected}"
            )
        area = sum(top.rect.area for top, _ in pairs)
        for name, _ in names_c:
            for top, bottom in pairs:
                found.append((name, "a", top.key, top.rect.area, area))
                found.append((name, "b", bottom.key, top.rect.area, area))
    return Inlets(found, kinds, passives, frozenset(drawn))


def _in(path: str) -> str:
    """Where a placed cell is, after what it draws: " in X1/X3"; "" for the
    cell's own."""
    return f" in {path}" if path else ""


def _cells(cell: Cell, path: str = "") -> Iterator[tuple[str, Cell]]:
    """`cell` and the cells placed in it, at every level, each with its
    path, as `Cell.flat` names it."""
    yield path, cell
    for instance in cell.instances:
        yield from _cells(
            instance.cell, f"{path}/{instance.name}" if path else instance.name
        )


def entering(
    cell: Cell, package: circuit_pb2.Package, tech: Tech, measured: Measured
) -> Entering:
    """The current that enters each diffusion, tap and poly region of
    `cell`'s nets (`regions`), and each capacitor's plate (`plates`), at a
    DC state whose devices draw `measured`, or over a period of an activity
    (`inlets`, `Inlets.entering`)."""
    return inlets(cell, package, tech).entering(measured)


def _strips(shapes: Sequence[Shape], tech: Tech) -> list[tuple[int, int, int]]:
    """Each resistor strip of `shapes`, the PDK's resistor cells' bodies:
    the indices of its two heads, the shapes with a net that its body
    touches at its ends, and of its body."""
    layouts = tech.rules.resistors
    bodies = {layout.body for layout in layouts}
    heads = {layout.head for layout in layouts}
    found = []
    for k, shape in enumerate(shapes):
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
        found.append((ends[0], ends[1], k))
    return found


def _at_rest(amperes: Mapping[int, Amperes]) -> dict[int, float]:
    """What enters each region at a DC state, a number each."""
    return {region: float(value) for region, value in amperes.items()}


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


def _unbalanced(left: Amperes, scale: Amperes) -> float | None:
    """`left`, what adds up to nothing within KCL_TOLERANCE of `scale`, the
    sum of the sizes of the currents that make it up, where it doesn't, at
    its worst time; None where it does."""
    left_, scale_ = np.atleast_1d(left), np.atleast_1d(scale)
    over = (np.abs(left_) > _FLOOR) & (np.abs(left_) > KCL_TOLERANCE * scale_)
    if not np.any(over):
        return None
    return float(left_[np.argmax(np.where(over, np.abs(left_), -1.0))])


def _contactless(
    cell: Cell, at: At, found: Entering, built: Mapping[str, Network]
) -> list[str]:
    """What enters diffusion, a tap or poly that no contact joins to metal,
    at a state or an activity and a condition, `at`, and doesn't leave
    through it to other devices: the currents into such a region, as
    series devices share one, add up to nothing, within KCL_TOLERANCE of
    their sizes' sum, at each time of an activity's period."""
    contacted = {region for n in built.values() for region in n.contacts}
    problems = []
    shapes = list(cell.shapes)
    for region, amperes in found.amperes.items():
        if region in contacted:
            continue
        left = _unbalanced(amperes, found.gross[region])
        if left is not None:
            shape = shapes[region]
            problems.append(
                f"{at.describe()}: {left * 1e6:.4g} uA enters {shape.net}'s "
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
) -> tuple[npt.NDArray[np.float64], list[int], npt.NDArray[np.int64]]:
    """Each edge's current, from a to b, in amperes, a row, for each
    distinct vector of `injected`, a column, with the nodes of `grounded`
    at 0 V: of the edges of `component`; 0 for the others; the index in
    `injected` of each column's vector, its first, in their order; and for
    each vector of `injected`, the column that holds its currents. One
    factorization solves them all, and a vector that another before it
    repeats into the component isn't solved again: at the passive corners,
    a block whose currents no resistor carries draws the same at each.
    Vectors are distinct by what enters the component's unknown nodes, so
    two that differ only on the grounded nodes share a column."""
    within = np.zeros(network.nodes, dtype=bool)
    within[list(component)] = True
    unknown = within.copy()
    unknown[list(grounded)] = False
    index = np.full(network.nodes, -1, dtype=np.int64)
    index[unknown] = np.arange(int(unknown.sum()))
    inside = within[network.a]
    # What enters the unknown nodes alone decides the potentials, a row
    # for each vector; each distinct row is solved once.
    entering = np.stack([vector[unknown] for vector in injected])
    first: dict[bytes, int] = {}
    kept = [
        k for k, row in enumerate(entering) if first.setdefault(row.tobytes(), k) == k
    ]
    column = {k: c for c, k in enumerate(kept)}
    inverse = np.array(
        [column[first[row.tobytes()]] for row in entering], dtype=np.int64
    )
    distinct = entering[kept]
    columns = len(distinct)
    potentials = np.zeros((network.nodes, columns))
    size = int(unknown.sum())
    if size:
        i, j, g = (
            index[network.a][inside],
            index[network.b][inside],
            conductances[inside],
        )
        both = (i >= 0) & (j >= 0)
        rows = np.concatenate([i[i >= 0], j[j >= 0], i[both], j[both]])
        ends = np.concatenate([i[i >= 0], j[j >= 0], j[both], i[both]])
        values = np.concatenate([g[i >= 0], g[j >= 0], -g[both], -g[both]])
        laplacian = sparse.csc_matrix((values, (rows, ends)), shape=(size, size))
        solver = sparse_linalg.splu(laplacian)
        right = np.ascontiguousarray(distinct.T)
        potentials[unknown] = solver.solve(right).reshape(size, columns)
    flows: npt.NDArray[np.float64] = np.where(
        inside[:, None],
        conductances[:, None] * (potentials[network.a] - potentials[network.b]),
        0.0,
    )
    return flows, kept, inverse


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
    found, _, inverse = _currents(
        network,
        component,
        exit.nodes,
        network.conductances(tech, corner),
        [_injected(network, into)],
    )
    return found[:, inverse[0]]


def through(network: Network, flow: npt.NDArray[np.float64]) -> npt.NDArray[np.float64]:
    """The current through each cross-section of `network` (`sections`),
    in amperes, across its line, of the edges' currents `flow`, a vector,
    or a matrix of them, a column each."""
    result: npt.NDArray[np.float64] = network.crossing @ flow[len(network.cuts) :]
    return result


@dataclass
class _Worst:
    """For each cross-section and cut of a net, the most of its limit (or
    of its value, without one) that a state or an activity at a
    condition, a set of resistances and an exit put through it, which
    figure of its current that is, its limit, and which put it there."""

    section_key: npt.NDArray[np.float64]
    section_value: npt.NDArray[np.float64]
    section_limit: npt.NDArray[np.float64]
    section_by: npt.NDArray[np.int64]
    cut_key: npt.NDArray[np.float64]
    cut_value: npt.NDArray[np.float64]
    cut_limit: npt.NDArray[np.float64]
    cut_by: npt.NDArray[np.int64]
    # Each (state or activity at a condition, set of resistances, exit,
    # figure) that `*_by` names.
    by: list[tuple[At, str, str, str]] = field(default_factory=list)

    @staticmethod
    def of(network: Network) -> _Worst:
        sections, cuts = len(network.sections), len(network.cuts)
        return _Worst(
            np.full(sections, -1.0),
            np.zeros(sections),
            np.zeros(sections),
            np.zeros(sections, dtype=np.int64),
            np.full(cuts, -1.0),
            np.zeros(cuts),
            np.zeros(cuts),
            np.zeros(cuts, dtype=np.int64),
        )


# How much larger a current must be than another to be another's worst, as
# a fraction: more than the rounding of the solutions' arithmetic, so that
# in a tree, where every set of resistances gives the same, the typical
# one is named, and where every corner gives the same, as through a
# resistor, which the MOSFET corners don't vary, or through a block
# without resistors, which the passive corners don't, the typical corner.
_ROUNDING = 1e-9

# The figures of a wire's current that the check holds to the PDK's limits
# (`WireCurrent.figure` in verification.proto), in the order in which it
# names the first of those as near their limits: a DC state's current, or
# an activity's time average, to the unidirectional limit; over an
# activity's period, the average over the direction with the higher peak
# to the bidirectional limit, where the PDK gives one, as GF180MCU's design
# manual holds a current that reverses (14.2), else each direction's
# average to the unidirectional limit, the conservative bound where it
# gives none, as SKY130's tech LEF doesn't; and the RMS current to the RMS
# limit, where it gives one (decisions/verification.md, "A current that
# reverses is held ...").
FIGURES = ("average", "bidirectional", "each direction", "rms")


def _figure_limits(
    tech: Tech, temperature_c: float, layer: str, below: str
) -> tuple[float, float, float, float]:
    """The limits of `FIGURES` of a wire or cut on `layer`, on `below` for
    a contact, at a junction of `temperature_c`, in mA per um or per cut:
    NaN for one that doesn't apply, 0 for a layer that no source limits,
    whose average and each direction's are reported by their values."""
    if layer in tech.unlimited:
        return (0.0, math.nan, 0.0, math.nan)
    below = below if tech.is_cut(layer) else ""
    steady = tech.current_limit(layer, temperature_c, below)
    reversing = (
        tech.reversing_limit(layer, temperature_c, "bidirectional", below)
        if tech.gives(layer, temperature_c, "bidirectional", below)
        else math.nan
    )
    rms = (
        tech.reversing_limit(layer, temperature_c, "rms", below)
        if tech.gives(layer, temperature_c, "rms", below)
        else math.nan
    )
    return (steady, reversing, steady if math.isnan(reversing) else math.nan, rms)


def measure(
    cell: Cell,
    package: circuit_pb2.Package,
    tech: Tech,
    temperature_c: float,
    states: Mapping[At, Measured],
    size: float = MESH_SIZE,
    aspect: float = MESH_ASPECT,
) -> tuple[verification_pb2.ElectromigrationReport, list[str]]:
    """The current in each wire and cut of `cell`, the layout of `package`'s
    top module, and of the cells that it places, measured flat (`Flat`),
    at each of `states`, a DC state or an activity at a condition, whose
    devices, at every level, draw the currents given (`inlets`,
    `measure_entering`)."""
    flat = Flat.of(cell, package)
    found = _inlets(flat, package, tech)
    return measure_entering(
        flat.cell,
        tech,
        temperature_c,
        {at: found.entering(measured) for at, measured in states.items()},
        size,
        aspect,
        flat.held,
    )


def measure_entering(
    cell: Cell,
    tech: Tech,
    temperature_c: float,
    states: Mapping[At, Entering],
    size: float = MESH_SIZE,
    aspect: float = MESH_ASPECT,
    held: Sequence[tuple[str, str]] = (),
) -> tuple[verification_pb2.ElectromigrationReport, list[str]]:
    """The current in each wire and cut of `cell`, which places no other
    (`Flat`), at each of `states`, a DC state or an activity at a
    condition, what enters its regions, against `tech`'s limits at a
    junction of `temperature_c`, its metal meshed within `size` and
    `aspect` (`networks`), the worst of them taken wire by wire and figure
    by figure (`FIGURES`), each with the placed cell that holds it, as
    `held` says (`Flat.held`); and what the network can't carry as drawn:
    current into metal that no pin leads out of, or into diffusion that no
    contact joins to metal. A net that carries less than 1 pA isn't
    reported."""
    column = tech.limit_column(temperature_c)
    dc = {at: found for at, found in states.items() if found.times is None}
    switching = {at: found for at, found in states.items() if found.times is not None}
    report = verification_pb2.ElectromigrationReport(
        cell=cell.name,
        pdk=tech.name,
        temperature_c=temperature_c,
        limits_c=column.temperature.celsius,
        states=list(dict.fromkeys(at.state for at in dc)),
        activities=list(dict.fromkeys(at.state for at in switching)),
    )
    built = networks(cell, tech, size, aspect, held)
    problems: list[str] = []
    for at, found in states.items():
        problems += _contactless(cell, at, found, built)
    limits: dict[tuple[str, str], tuple[float, float, float, float]] = {}

    def limit(layer: str, below: str = "") -> tuple[float, float, float, float]:
        key = (layer, below if tech.is_cut(layer) else "")
        if key not in limits:
            limits[key] = _figure_limits(tech, temperature_c, layer, key[1])
        return limits[key]

    order = {
        layer: i
        for i, layer in enumerate((*tech.wires, *(c.name for c in tech.rules.cuts)))
    }
    for net, network in built.items():
        injected = {
            at: _injected(network, _at_rest(found.amperes)) for at, found in dc.items()
        }
        sizes = {
            at: _injected(network, _at_rest(found.gross)) for at, found in dc.items()
        }
        # The net's regions, where its devices' currents enter, and what
        # enters each at each time of an activity's period, a row each.
        regions = sorted(network.contacts)
        index = {r: i for i, r in enumerate(regions)}
        waves = {
            at: (
                found.times,
                _by_region(found.amperes, regions, found.times),
                _by_region(found.gross, regions, found.times),
            )
            for at, found in switching.items()
            if found.times is not None
        }
        # What the net carries: the larger of what its regions let in and
        # what they draw, at a DC state, and that at each time averaged over
        # an activity's period, with its most at any time; it counts what
        # flows between its regions, as a bulk's current back to its tap,
        # beside what its pins carry (`NetCurrent.amperes`).
        steady = [
            max(float(v[v > 0].sum()), float(-v[v < 0].sum()))
            for v in injected.values()
        ]
        carried = [(c, c) for c in steady] + [
            _period_carried(times, w) for times, w, _ in waves.values()
        ]
        amperes = max((c[0] for c in carried), default=0.0)
        if not len(network.a) or max((c[1] for c in carried), default=0.0) < _FLOOR:
            continue
        section_limits = np.array(
            [limit(s.layer) for s in network.sections], dtype=float
        ).reshape(len(network.sections), len(FIGURES))
        cut_limits = np.array(
            [limit(c.layer, c.below) for c in network.cuts], dtype=float
        ).reshape(len(network.cuts), len(FIGURES))
        worst = _Worst.of(network)
        units = _Units.of(network)
        for component in components(network):
            nodes = sorted(component)
            vectors = {at: v for at, v in injected.items() if np.any(v[nodes])}
            units_here = {
                r: u
                for r in regions
                if np.any((u := _injected(network, {r: 1.0}))[nodes])
            }
            share = {r: float(u[nodes].sum()) for r, u in units_here.items()}
            active = {
                at: (times, w, gross)
                for at, (times, w, gross) in waves.items()
                if any(np.any(w[index[r]]) for r in units_here)
            }
            if not vectors and not active:
                continue
            leaving = exits(network, component)
            if not leaving:
                for at, v in vectors.items():
                    left = _unbalanced(
                        float(v[nodes].sum()), float(sizes[at][nodes].sum())
                    )
                    if left is not None:
                        problems.append(
                            f"{at.describe()}: {left * 1e6:.4g} uA enters a piece of "
                            f"{net}'s metal that no pin leads out of"
                        )
                for at, (_, w, gross) in active.items():
                    left = _unbalanced(
                        sum(share[r] * w[index[r]] for r in units_here),
                        sum(share[r] * gross[index[r]] for r in units_here),
                    )
                    if left is not None:
                        problems.append(
                            f"{at.describe()}: {left * 1e6:.4g} uA enters a piece of "
                            f"{net}'s metal that no pin leads out of, at its worst "
                            "time"
                        )
                fed = [v for v in vectors.values()] + [
                    units_here[r]
                    for r in units_here
                    if any(np.any(w[index[r]]) for _, w, _ in active.values())
                ]
                first = next(node for node in nodes if any(v[node] for v in fed))
                leaving = [
                    Exit(
                        (first,),
                        "no pin, so what enters it leaves through its other terminals",
                    )
                ]
            dc_ats = list(vectors)
            here = list(units_here)
            for resistances in RESISTANCES:
                conductances = network.conductances(tech, resistances)
                for exit in leaving:
                    if dc_ats:
                        found, kept, _ = _currents(
                            network,
                            component,
                            exit.nodes,
                            conductances,
                            [vectors[at] for at in dc_ats],
                        )
                        sections, cuts = units.signed(network, found)
                        # A state at a condition that repeats an earlier
                        # one's currents into the component puts nothing
                        # through it that the earlier one doesn't, which
                        # the report names.
                        _record(
                            worst,
                            np.abs(sections),
                            np.abs(cuts),
                            section_limits[:, :1],
                            cut_limits[:, :1],
                            [
                                (dc_ats[k], resistances, exit.name, FIGURES[0])
                                for k in kept
                            ],
                        )
                    if active:
                        found, _, inverse = _currents(
                            network,
                            component,
                            exit.nodes,
                            conductances,
                            [units_here[r] for r in here],
                        )
                        # A column for each region, as `rows` takes them,
                        # where two regions' units enter alike (none, where
                        # all of a region's contacts are on the exit).
                        sections, cuts = units.signed(network, found[:, inverse])
                        rows = [index[r] for r in here]
                        for at, (times, w, _) in active.items():
                            _record(
                                worst,
                                _over_period(sections, w[rows], times),
                                _over_period(cuts, w[rows], times),
                                section_limits,
                                cut_limits,
                                [
                                    (at, resistances, exit.name, figure)
                                    for figure in FIGURES
                                ],
                            )
        entry = report.nets.add(net=net, amperes=amperes)
        for layer, measured in sorted(
            _layers(network, worst).items(),
            key=lambda item: order.get(item[0], len(order)),
        ):
            entry.layers.append(measured)
    return report, problems


@dataclass(frozen=True)
class _Units:
    """What turns a net's edges' currents into what its cross-sections and
    cuts are held to their limits by: mA per um of a cross-section's
    length, and mA per cut."""

    per_section: npt.NDArray[np.float64]
    per_cut: npt.NDArray[np.float64]

    @staticmethod
    def of(network: Network) -> _Units:
        lengths = np.array([s.length_nm for s in network.sections], dtype=float)
        cuts = np.array([cut.cuts for cut in network.cuts], dtype=float)
        return _Units(1e6 / lengths, 1e3 / np.maximum(cuts, 1))

    def signed(
        self, network: Network, flows: npt.NDArray[np.float64]
    ) -> tuple[npt.NDArray[np.float64], npt.NDArray[np.float64]]:
        """The currents through each cross-section, across its line, and
        each cut, from below, in their units, of the edges' currents
        `flows`, a column each."""
        sections = through(network, flows) * self.per_section[:, None]
        cuts = flows[: len(network.cuts)] * self.per_cut[:, None]
        return sections, cuts


def _by_region(
    amperes: Mapping[int, Amperes],
    regions: Sequence[int],
    times: npt.NDArray[np.float64],
) -> npt.NDArray[np.float64]:
    """What enters each of `regions` at each of `times`, a row each, of
    `amperes`, by region; none where it has none."""
    rows = [
        np.broadcast_to(np.asarray(amperes.get(r, 0.0), dtype=float), times.shape)
        for r in regions
    ]
    return np.stack(rows) if rows else np.zeros((0, len(times)))


def _period_carried(
    times: npt.NDArray[np.float64], w: npt.NDArray[np.float64]
) -> tuple[float, float]:
    """What a net carries over an activity's period, of what enters its
    regions at each of `times` (`w`, a row each): its average over the
    period of the larger of what enters and what leaves, and its most."""
    if not len(w):
        return 0.0, 0.0
    each = np.maximum(
        np.where(w > 0, w, 0).sum(axis=0), -np.where(w < 0, w, 0).sum(axis=0)
    )
    weights = _trapezoid(times)
    return float(each @ weights / (times[-1] - times[0])), float(each.max())


def _trapezoid(times: npt.NDArray[np.float64]) -> npt.NDArray[np.float64]:
    """The weight of each of `times` in the integral, by the trapezoid rule,
    of a function linear between them."""
    steps = np.diff(times)
    weights = np.zeros(len(times))
    weights[:-1] += steps / 2
    weights[1:] += steps / 2
    return weights


def _over_period(
    response: npt.NDArray[np.float64],
    w: npt.NDArray[np.float64],
    times: npt.NDArray[np.float64],
) -> npt.NDArray[np.float64]:
    """The `FIGURES` of the current through each cross-section or cut, over
    an activity's period, a row each: `response`, its current in its unit
    for an ampere into each of the net's regions here, a column each, and
    `w`, what enters each of those regions, a row each, at each of
    `times`, linear between them. Its time average's size; its average
    over the direction with the higher peak; its larger direction's
    average; and its RMS: each exact for a current linear between times."""
    rows = len(response)
    if not rows:
        return np.zeros((0, len(FIGURES)))
    period = times[-1] - times[0]
    steps = np.diff(times)
    weights = _trapezoid(times)
    mean = response @ (w @ weights) / period
    # The integral of the square of a current linear between times, as a
    # quadratic form of what enters the regions.
    early, late = w[:, :-1] * steps, w[:, 1:]
    gram = (
        early @ w[:, :-1].T
        + (w[:, 1:] * steps) @ late.T
        + (early @ late.T + (early @ late.T).T) / 2
    ) / 3
    squares = np.einsum("ij,jk,ik->i", response, gram, response) / period
    current = response @ w
    size = np.abs(current) @ weights
    # Where the current changes sign within a step, the trapezoid's size
    # overstates its integral: |a| and |b| a step apart, of opposite signs,
    # have (a^2 + b^2) / (2 (|a| + |b|)) of it.
    a, b = current[:, :-1], current[:, 1:]
    i, j = np.nonzero(a * b < 0)
    if len(i):
        ends = np.abs(a[i, j]) + np.abs(b[i, j])
        exact = (a[i, j] ** 2 + b[i, j] ** 2) / (2 * ends) * steps[j]
        np.add.at(size, i, exact - ends / 2 * steps[j])
    size /= period
    up = np.maximum((size + mean) / 2, 0)
    down = np.maximum((size - mean) / 2, 0)
    higher = current.max(axis=1) >= -current.min(axis=1)
    return np.stack(
        [
            np.abs(mean),
            np.where(higher, up, down),
            np.maximum(up, down),
            np.sqrt(np.maximum(squares, 0)),
        ],
        axis=1,
    )


def _record(
    worst: _Worst,
    section_value: npt.NDArray[np.float64],
    cut_value: npt.NDArray[np.float64],
    section_limits: npt.NDArray[np.float64],
    cut_limits: npt.NDArray[np.float64],
    by: Sequence[tuple[At, str, str, str]],
) -> None:
    """Each cross-section's and cut's figures against their limits, a row
    each and a column for each of `by`, kept where one is the most yet:
    of the columns, the first within rounding of the most (`_ROUNDING`),
    and only where it is more than what was kept beyond rounding, so that
    an earlier state, condition, set of resistances, exit and figure is
    named where a later one is as near its limit. A limit of 0 is of a
    layer that no source limits, whose values are compared; NaN is of a
    figure that doesn't apply. The limits have a column for each of `by`,
    or for each of its figures, repeated for each of its states."""
    assert section_value.shape[1] == cut_value.shape[1] == len(by), (
        "a column of values for each of `by`"
    )
    first = len(worst.by)
    worst.by.extend(by)
    for value, limits, key, kept, kept_limit, kept_by in (
        (
            section_value,
            section_limits,
            worst.section_key,
            worst.section_value,
            worst.section_limit,
            worst.section_by,
        ),
        (
            cut_value,
            cut_limits,
            worst.cut_key,
            worst.cut_value,
            worst.cut_limit,
            worst.cut_by,
        ),
    ):
        if not len(value):
            continue
        limit = np.broadcast_to(
            np.tile(limits, (1, value.shape[1] // limits.shape[1])), value.shape
        )
        with np.errstate(invalid="ignore", divide="ignore"):
            current = np.where(
                limit > 0,
                value / np.where(limit > 0, limit, 1),
                np.where(limit == 0, value, -np.inf),
            )
        most = current.max(axis=1)
        column = np.argmax(current * (1 + _ROUNDING) >= most[:, None], axis=1)
        rows = np.arange(len(value))
        chosen, measured = current[rows, column], value[rows, column]
        better = (chosen > key * (1 + _ROUNDING)) & (measured > 0)
        key[better] = chosen[better]
        kept[better] = measured[better]
        kept_limit[better] = limit[rows, column][better]
        kept_by[better] = first + column[better]


def _layers(
    network: Network, worst: _Worst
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
        measured.worst.CopyFrom(_section(network, worst, k))
        over = [
            k for k in ks if worst.section_limit[k] > 0 and worst.section_key[k] > 1
        ]
        wires = [
            max(wire, key=lambda k: (worst.section_key[k], -k))
            for wire in _wires(network, over)
        ]
        measured.over.extend(
            _section(network, worst, k)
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
        measured.worst.CopyFrom(_cut(network, worst, k))
        measured.over.extend(
            _cut(network, worst, k)
            for k in sorted(
                (k for k in ks if worst.cut_limit[k] > 0 and worst.cut_key[k] > 1),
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


def _section(network: Network, worst: _Worst, k: int) -> verification_pb2.WireCurrent:
    section = network.sections[k]
    at, resistances, exit, figure = worst.by[worst.section_by[k]]
    x, y = section.middle
    limit = worst.section_limit[k]
    instance, instance_net = network.holder(section)
    return verification_pb2.WireCurrent(
        value_ma=worst.section_value[k],
        limit_ma=limit,
        ratio=worst.section_value[k] / limit if limit else 0.0,
        figure=figure,
        width_um=section.length_nm / 1000,
        x_um=x / 1000,
        y_um=y / 1000,
        state=at.state,
        condition=at.condition,
        resistances=resistances,
        exit=exit,
        shapes=[str(r) for r in network.crossed(section)],
        instance=instance,
        instance_net=instance_net,
    )


def _cut(network: Network, worst: _Worst, k: int) -> verification_pb2.WireCurrent:
    cut = network.cuts[k]
    at, resistances, exit, figure = worst.by[worst.cut_by[k]]
    limit = worst.cut_limit[k]
    return verification_pb2.WireCurrent(
        value_ma=worst.cut_value[k],
        limit_ma=limit,
        ratio=worst.cut_value[k] / limit if limit else 0.0,
        figure=figure,
        cuts=cut.cuts,
        below=cut.below,
        x_um=cut.x_nm / 1000,
        y_um=cut.y_nm / 1000,
        state=at.state,
        condition=at.condition,
        resistances=resistances,
        exit=exit,
        instance=cut.held[0],
        instance_net=cut.held[1],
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


def placed(
    children: Sequence[str],
    known: Sequence[str],
    locate: Callable[[str], Path] = Path,
) -> list[Placed]:
    """The children that `--child` arguments name (`child.parse`, their
    parameters read from the files that `locate` finds), each with what its
    own target's known_overcurrents lists, from `--known-child` arguments,
    "<field>|<net>|<layer>|<at_most>|<why>"."""
    by_field: dict[str, list[str]] = defaultdict(list)
    for entry in known:
        field_, _, rest = entry.partition("|")
        by_field[field_].append(rest)
    found = [child_lib.parse(argument, locate) for argument in children]
    unknown = sorted(set(by_field) - {c.field for c in found})
    if unknown:
        raise ValueError(f"--known-child names no child's field: {', '.join(unknown)}")
    return [Placed(c, known_overcurrents(by_field.get(c.field, []))) for c in found]


@dataclass(frozen=True)
class Placed:
    """A child that a parent places, as the parent's test reads it: the
    child (ic/ledare/child.py), and what its own target's
    `known_overcurrents` lists on the process, by the net as the child
    names it and the layer."""

    child: Child
    known: Mapping[tuple[str, str], Known]


def mark_inner(
    report: verification_pb2.ElectromigrationReport,
    schematic: Block,
    children: Sequence[Placed],
) -> None:
    """Marks, for a reader, each wire and cut over its limit in `report`
    that a child's own target lists too (`WireCurrent.inner`): one that
    the cell of an instance one level down holds whole (`instance`), which
    `schematic`, the parent's, places as one of `children`, by the child's
    generator at its parameters, whose own `known_overcurrents` lists the
    net as the child names it (`instance_net`) and the layer. It is
    information only: the shortfall counts against the parent all the
    same, which lists it in its own `known_overcurrents`, as the parent's
    test has no figure of the child's own to compare its own with
    (decisions/verification.md, "A block of blocks is measured flat, ...").
    It doesn't check that the cell placed is the one that the child's own
    test measures, which the matching test checks ("A cell placed that
    another block's code made is one that a block's own test draws, ...")."""
    for net in report.nets:
        for measured in net.layers:
            for wire in measured.over:
                placed = schematic.blocks.get(wire.instance) if wire.instance else None
                origin = placed.origin if placed is not None else None
                if origin is None:
                    continue
                child = next(
                    (
                        c
                        for c in children
                        if c.child.generator is origin.generator
                        and c.child.parameters == origin.parameters
                    ),
                    None,
                )
                if (
                    child is not None
                    and (wire.instance_net, measured.layer) in child.known
                ):
                    wire.inner = child.child.target


def known_problems(
    report: verification_pb2.ElectromigrationReport,
    known: Mapping[tuple[str, str], Known],
) -> list[str]:
    """What fails `report` by what `known` lists: a wire over its limit on
    a net and layer that it doesn't list, or more over it than the entry
    accepts; and an entry of a net and layer that no longer falls short, or
    that the report doesn't have, or that no source limits. A shortfall in
    a child's cell counts as any other, whether or not the child's own
    target lists it too (`mark_inner`). Marks each listed layer in `report`
    with its entry."""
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


# A figure of a wire's current (`FIGURES`) in words, after its value; none
# for the average, a DC state's current.
_FIGURE_WORDS = {
    "bidirectional": " averaged over the direction with the higher peak",
    "each direction": " averaged in one direction",
    "rms": " RMS",
}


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
    figure = _FIGURE_WORDS.get(wire.figure, "")
    text = (
        f"{wire.value_ma:.3g} {unit}{figure}, {size}, at ({wire.x_um:.2f}, "
        f"{wire.y_um:.2f}) um"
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
    if not report.states and not report.activities:
        # Nothing simulated or measured: the use, the layout or the circuit
        # that the check couldn't take as they are.
        return f"Electromigration of {report.cell} on {report.pdk}: not measured: {report.error}"
    at = f" at {report.conditions}" if report.conditions else ""
    measured = [
        *(f"the DC state {state}" for state in report.states),
        *(f"the activity {name}" for name in report.activities),
    ]
    lines = [
        f"Electromigration of {report.cell} on {report.pdk}, at a junction of "
        f"{report.temperature_c:g} °C, held to the limits of {report.limits_c:g} °C; "
        f"{', '.join(measured)}{at}"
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
            childs = sorted({wire.inner for wire in measured.over if wire.inner})
            count = (
                f"; {many} {what}{'s' if many > 1 else ''} over the limit"
                + (
                    f", some in children's cells whose targets list them too: "
                    f"{', '.join(childs)}"
                    if childs
                    else ""
                )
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


def _hooks(spec_class: type[Spec[Any, Any]] | None) -> list[str]:
    """What a block's spec class declares that the check reads, for
    people: its DC states and its activities, by their methods' names."""
    if spec_class is None:
        return []
    return [
        *(f"the DC state {state.name}" for state in dc_states(spec_class)),
        *(f"the activity {found.name}" for found in activities(spec_class)),
    ]


def _refusals(spec_class: type[Spec[Any, Any]]) -> str:
    """Why `spec_class`'s block has no DC state and no activity, as its
    class statement says."""
    return (
        f"no_operating_point={no_operating_point_reason(spec_class)!r}, "
        f"no_activity={no_activity_reason(spec_class)!r}"
    )


def opt_out_problem(
    spec_class: type[Spec[Any, Any]] | None, no_check: str, target: str
) -> str | None:
    """What is wrong with a target's `no_electromigration_check`, `no_check`
    ("" for none), given its block's spec class (None for a block without a
    spec): the check needs it where nothing declares a DC state or an
    activity, and refuses it where the spec declares one, so that it
    can't go stale."""
    hooks = _hooks(spec_class)
    if hooks and no_check:
        return (
            f"{target} lists no_electromigration_check ({no_check!r}), but its "
            f"spec declares {', '.join(hooks)}, which the check reads: remove it "
            "from its BUILD.bazel"
        )
    if not hooks and not no_check:
        why = (
            "has no spec"
            if spec_class is None
            else "has a spec that declares no DC state and no activity "
            f"({_refusals(spec_class)})"
        )
        return (
            f"{target} {why}, so the electromigration check has nothing to read: "
            'its target says so, with why, in its BUILD.bazel: no_electromigration_check = "why"'
        )
    return None


def conditions_of(spec: Spec[Any, Any], tech: Tech, target: str) -> list[Condition]:
    """The conditions at which the check simulates the DC states and the
    activities that `spec` declares: every combination of a MOSFET corner
    (`corners()`) and a corner of the resistors and capacitors
    (`passive_corners()`), the typical ones first, at each supply that the
    use states, at the junction temperature that it states. None (`[]`)
    where the spec declares neither. Raises ElectromigrationError for a
    PDK whose descriptor gives no limits, RequirementError for a use that
    states no lifetime (`requirements.lifetime`), and TechError for one
    that no limits cover."""
    if not _hooks(type(spec)):
        return []
    if not tech.current_limits:
        raise ElectromigrationError(
            f"{target} on {tech.name}: {tech.name}'s descriptor gives no "
            "electromigration limits, which the check holds the layout's wires "
            "and cuts to: give it its sources' limits (`electromigration` in "
            "the descriptor, ElectromigrationRules in ic/ledare/pdk/pdk.proto)"
        )
    use = requirements_lib.lifetime(spec.requirements, target, tech.name)
    tech.limit_column(use.temperature.celsius)
    stated = (
        corners()
        * passive_corners()
        * temperatures(use.temperature.celsius)
        * supplies(*use.supply_scales)
    )
    return list(stated.resolve(spec.pdk))


def described(conditions: Sequence[Condition]) -> str:
    """`conditions`, every combination of their corners, passive corners,
    temperatures and supplies, for people: "tt, ff, ss, fs and sf, passives
    tt, ll, hh, hl and lh, 125 °C, vdd 2.97, 3.3 and 3.63 V"."""

    def listed(items: Sequence[str]) -> str:
        unique = list(dict.fromkeys(items))
        return (
            f"{', '.join(unique[:-1])} and {unique[-1]}"
            if len(unique) > 1
            else "".join(unique)
        )

    return (
        f"{listed([c.corner for c in conditions])}, "
        f"passives {listed([c.passive_corner for c in conditions])}, "
        f"{listed([f'{c.temperature_c:g} °C' for c in conditions])}, "
        f"vdd {listed([f'{c.vdd:.4g}' for c in conditions])} V"
    )


def _state(spec: Spec[Any, Any], name: str) -> DcState:
    return next(s for s in dc_states(type(spec)) if s.name == name)


def _activity(spec: Spec[Any, Any], name: str) -> DeclaredActivity:
    return next(a for a in activities(type(spec)) if a.name == name)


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


class _ActivityCurrents(Bench):
    """The devices' currents over a period of a block's activities, at one
    condition: a transient of a copy of the activity's testbench with the
    block's devices placed in it, each terminal through a 0 V source
    (`operating_point.metered`), as ngspice reports currents only of
    sources. The check declares one for each of its conditions
    (`catalog`)."""

    def __init__(self, spec: Spec[Any, Any], condition: Condition) -> None:
        self.spec = spec
        self.condition = condition

    def _prepare(self, name: str) -> Simulation:
        built = _activity(self.spec, name).activity(self.spec, self.condition)
        return Simulation(
            operating_point.metered(built.testbench, self.spec.dut),
            self.condition,
            (built.transient,),
        )

    @measurement(prepare=_prepare)
    def waveforms(self, data: MeasurementData, name: str) -> Waveforms:
        """Each device's current into each terminal over the period that
        the activity's transient ends with."""
        built = _activity(self.spec, name).activity(self.spec, self.condition)
        result = data.sessions[0][0]
        return Waveforms.over(
            result.x,
            operating_point.metered_currents(built.testbench, self.spec.dut, result),
            built.start_s,
            built.transient.stop_s,
        )


def catalog(
    spec: Spec[Any, Any] | None, conditions: Sequence[Condition]
) -> preparation.Catalog:
    """The simulations of the DC states and the activities that `spec`
    declares, at each of `conditions` (`conditions_of`), a bench of each
    kind each; none without either."""
    if spec is None or not conditions:
        return preparation.Catalog.empty()
    states = [_DcCurrents.currents.call(s.name) for s in dc_states(type(spec))]
    switching = [
        _ActivityCurrents.waveforms.call(a.name) for a in activities(type(spec))
    ]
    uses: list[BenchUse[Any]] = []
    for condition in conditions:
        if states:
            uses.append(use(_DcCurrents(spec, condition), *states))
        if switching:
            uses.append(use(_ActivityCurrents(spec, condition), *switching))
    return preparation.Catalog.for_bench(*uses)


def _read(spec: Spec[Any, Any], benches: Sequence[object]) -> dict[At, Measured]:
    """Each DC state's currents and each activity's at each condition, from
    `catalog`'s benches, prepared. Raises ElectromigrationError where two
    benches of a kind are at one condition, as `Condition.describe` says
    it, whose currents one entry would keep."""
    states = [state.name for state in dc_states(type(spec))]
    switching = [found.name for found in activities(type(spec))]
    ats: list[tuple[At, Callable[[], Measured]]] = []
    for bench in benches:
        if isinstance(bench, _DcCurrents):
            ats += [
                (At(name, bench.condition.describe()), partial(bench.currents, name))
                for name in states
            ]
        else:
            assert isinstance(bench, _ActivityCurrents)
            ats += [
                (At(name, bench.condition.describe()), partial(bench.waveforms, name))
                for name in switching
            ]
    found = dict(ats)
    if len(found) != len(ats):
        twice = sorted(
            {at.describe() for at, _ in ats if sum(a == at for a, _ in ats) > 1}
        )
        raise ElectromigrationError(
            "the DC states or the activities are simulated twice at one "
            f"condition: {', '.join(twice)}"
        )
    return {at: read() for at, read in found.items()}


def simulated(
    spec: Spec[Any, Any], conditions: Sequence[Condition]
) -> dict[At, Measured]:
    """Each DC state's currents and each activity's at each of
    `conditions`, simulated in process, as many at once as LEDARE_WORKERS
    allows (`preparation.local`), as a sweep simulates them, and the test
    without its pool."""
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
    simulate: Callable[[Spec[Any, Any], Sequence[Condition]], Mapping[At, Measured]],
    no_check: str = "",
) -> tuple[verification_pb2.ElectromigrationReport, list[str]]:
    """The current in the wires and cuts of `cell`, the layout of `package`,
    by `target`, whose block's spec is `spec` (None for a block without
    one), on `tech`'s PDK, at every state and over every activity's period
    at every condition (`conditions_of`), whose currents `simulate` gives,
    a cell that places others with the cells that it places, flat (`Flat`),
    their wires carrying its currents; and what the network can't carry as
    drawn (`measure_entering`), which the report's `error` says too.
    Reported as unchecked: a target that opts out (`no_check`), and a block
    without a DC state or an activity. Raises ValueError
    (ElectromigrationError, RequirementError or TechError) for a PDK without
    limits, a use that states no lifetime, or that no limits cover, and for
    a layout or a circuit that the check can't measure."""
    report = verification_pb2.ElectromigrationReport(cell=cell.name, pdk=tech.name)
    if no_check:
        report.unchecked = no_check
    elif spec is None:
        report.unchecked = f"{target} has no spec"
    elif not _hooks(type(spec)):
        report.unchecked = (
            "its spec declares no DC state and no activity: "
            f"{no_operating_point_reason(type(spec))}; {no_activity_reason(type(spec))}"
        )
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
    simulate: Callable[[Spec[Any, Any], Sequence[Condition]], Mapping[At, Measured]],
    children: Sequence[Placed] = (),
) -> tuple[verification_pb2.ElectromigrationReport, list[str]]:
    """The electromigration check of `cell`, the layout of `package`, by
    `target`, whose block's spec is `spec` (of `spec_class`, both None for a
    block without one), on `tech`'s PDK; its report and what fails it.
    `simulate` gives each DC state's currents and each activity's at each
    condition. Its
    target's opt-out (`no_check`) must say what the spec does
    (`opt_out_problem`); a shortfall must be what `known` lists, in a
    child's cell too, which the report marks where the child's own target
    lists it (`children`, `mark_inner`), and a listed one is stale where
    the check measures nothing (`measure_layout`)."""
    report = verification_pb2.ElectromigrationReport(cell=cell.name, pdk=tech.name)
    problem = opt_out_problem(spec_class, no_check, target)
    if problem is not None:
        return report, [problem]
    try:
        measured, problems = measure_layout(
            cell, package, tech, spec, target, simulate, no_check
        )
    except ValueError as error:
        # ElectromigrationError (a PDK without limits), RequirementError (a
        # use without a lifetime), or TechError for a use that no limits
        # cover.
        report.error = str(error)
        return report, [str(error)]
    if measured.unchecked:
        stale = [
            f"known_overcurrents lists {layer} of {net}, which the check doesn't "
            f"measure on {tech.name}: {measured.unchecked}"
            for net, layer in sorted(known)
        ]
        return measured, stale
    assert spec is not None
    mark_inner(measured, spec.dut, children)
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
    ) -> Mapping[At, Measured]:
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
        placed(args.child, args.known_child, _runfile),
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
    """Plans the pool's simulations of the DC states and the activities, or
    none where the check simulates nothing (a block without either) or
    fails before simulating (a PDK without limits, a use without a
    lifetime), which the test reports. The currents depend on the circuit
    and the use, not on the drawn cells, which it doesn't read."""
    if os.environ.get("LEDARE_WORKERS", "1") != "1":
        raise ValueError("electromigration planning must use one CPU")
    pdk = pdk_lib.load(args.pdk)
    tech = Tech(pdk)
    package = circuit_pb2.Package.FromString(Path(args.circuit).read_bytes())
    spec = _spec(args, pdk, package, Path) if args.spec else None
    conditions: list[Condition] = []
    if spec is not None:
        try:
            conditions = conditions_of(spec, tech, args.block)
        except ValueError:
            # The test reports it: ElectromigrationError, RequirementError
            # or TechError.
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
        raise ValueError(
            "the DC states' and the activities' currents exceeded their "
            "allocated stages"
        )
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
    checking.add_argument("--cells", required=True)
    for command in (checking, planning):
        command.add_argument("--pdk", required=True)
        command.add_argument("--circuit", required=True)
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
    checking.add_argument(
        "--child",
        action="append",
        default=[],
        help="<field>|<target>|<module:function>|<parameters>",
    )
    checking.add_argument(
        "--known-child",
        action="append",
        default=[],
        help="<field>|<net>|<layer>|<at_most>|<why>",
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
