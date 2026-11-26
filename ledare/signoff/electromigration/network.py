"""A net's resistor network, built from a cell's shapes and pins
(`networks`, `Network`): each piece of its metal on each layer meshed on
its own edges and its cuts' (mesh.rs's `meshed`), each face between two cells an
edge of the layer's resistance per square times its geometry; each cut,
or compact array of cuts, a resistor (`Cut`); the nodes where currents
enter, the contacts on diffusion, taps and poly by their region and the
cells of a capacitor's plates; the cross-sections that the check holds
to the limits (`Section`); and the points where the current leaves at
each pin (`Exit`).

Each piece consists of shapes that overlap or share a stretch of edge.
Its mesh keeps every shape's and cut's edges, so no cell straddles one,
each piece of metal counts once however its shapes were drawn, and each
cut covers whole cells (mesh.rs's `meshed`, `MESH_SIZE`, `MESH_ASPECT`).
Neighbouring cells are joined by the layer's resistance per square times
the distance between their centres over their shared edge's length.
Narrow corner overlaps are refused (network.rs's `narrow_corner`): the metal
narrows along a diagonal that no cross-section crosses.

A cut or contact joins the cells under it as one node on each layer.
Each compact array, no longer than the widest conductor it joins is
wide, is one resistor of its cut's resistance divided by its cuts,
whose current they share; other cuts, as a finger's row of contacts,
are separate resistors. Diffusion, taps and poly (`NODE_LAYERS`) join
nothing: a contact on one is a node of its own, where its share of the
current entering that region enters, by its cuts. Given poly's resistance
per square, as the poly checks give it (ledare/signoff/
poly_currents/poly_currents.py), poly is meshed as metal is instead, its contacts cuts
between it and the metal above, and a device's current enters it where
its `entries` say (`inlets_of`'s `poly`).

A cross-section is a maximal span of the metal's union along a grid line,
from edge to edge (`Section`). Its current divided by its length is what
the check holds to the metal's limit per um of drawn width: for a straight
wire, its current over its width. A wire's cross-sections are the spans
across it, on the lines of either axis. The density at a point isn't
checked: at an inside corner it peaks higher the finer the mesh, which
the limits don't mean. Cuts are held to their limit per cut.

The crate `em_network` builds it (network.rs, mesh.rs), through
electromigration's extension `_network`, each float the one that the
Python computed (proposals/layout_in_rust.md, step 16g): the cell crosses
once, as plain data that this module reads of it, which a Rust reading of
the cell will build in its place with the check's program; each network
crosses back as it is built; and its arrays are NumPy's views of the
crate's memory, writable, as the arrays that the Python made were, but an
empty one, which is NumPy's own, as theirs was."""

from __future__ import annotations

from collections.abc import Collection, Iterator, Mapping, Sequence
from dataclasses import dataclass, field
from typing import cast

import numpy as np
import numpy.typing as npt
from scipy import sparse

from ledare.layout.cell import Cell, Shape
from ledare.layout.geometry import Rect
from ledare.layout.tech import NODE_LAYERS, Resistances, Tech
from ledare.signoff.cell_tree import rect
from ledare.signoff.electromigration import _network
from ledare.signoff.electromigration.mesh import MESH_ASPECT, MESH_SIZE, Axis
from ledare.signoff.electromigration.shapes import (
    ElectromigrationError,
    Face,
    plates,
)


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
    the faces between the cells of its metal's meshes (`Mesh`), each an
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
    # The resistance per square, in ohms, at each set of resistances, of a
    # layer that the network meshes and the descriptor gives none of:
    # poly's, where the poly checks mesh it (`networks`' `poly`).
    sheets: dict[str, Mapping[Resistances, float]] = field(default_factory=dict)

    def conductances(self, tech: Tech, corner: Resistances) -> npt.NDArray[np.float64]:
        """Each edge's conductance at `corner`'s resistances, in siemens."""
        cuts = [1 / cut.ohms(tech, corner) for cut in self.cuts]
        sheets = np.array(
            [
                self.sheets[layer][corner]
                if layer in self.sheets
                else tech.resistance(layer, corner)
                for layer in self.layers
            ]
        )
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


def networks(
    cell: Cell,
    tech: Tech,
    size: float = MESH_SIZE,
    aspect: float = MESH_ASPECT,
    held: Sequence[tuple[str, str]] = (),
    poly: Mapping[Resistances, float] | None = None,
    entries: Sequence[Face] = (),
    nets: Collection[str] | None = None,
) -> dict[str, Network]:
    """Each net's resistor network, by net, built from `cell`'s shapes and
    pins, a cell that places none (a placed cell's are measured in it flat:
    `Flat`), its metal on each layer meshed within the bounds `size` and
    `aspect` (`MESH_SIZE`, `MESH_ASPECT`), and where a capacitor's current
    enters each of its plates (`plates`); `held` says which instance one
    level down holds each shape, as `Flat.held`, none if empty. Given
    `poly`, poly's resistance per square at each set of resistances, poly is
    meshed as metal is, rather than joining nothing, and the current of each
    of `entries` enters its cells (`inlets_of`'s `poly`); given `nets`, only
    theirs are built. Raises
    ElectromigrationError for a cell that places others, for two shapes of
    a net's metal that overlap only at a corner, narrowly (network.rs's
    `narrow_corner`), and
    for a pin whose middle or ends, where the current leaves it, aren't
    over metal of its net; past 2^53 nm, where a mesh's grid lines round
    together, the OverflowError, ValueError or IndexError that the
    Python's arithmetic raised; and a MemoryError for a count past the
    crate's bounds (mesh.rs's), where the Python would have run out of
    memory."""
    shapes = list(cell.shapes)
    crossing = crossed(cell, tech, poly is not None, entries)
    owners = list(held) or [("", "")] * len(shapes)
    sheets = {"poly": poly} if poly is not None else {}
    # The cell's own strings of its layers and nets, which each network's
    # names are, as the Python's were, rather than a copy each.
    names = {name: name for s in shapes for name in (s.layer, s.net)}
    found: dict[str, Network] = {}

    def convert(built: _network.Built) -> None:
        # Each crate network as it is built, so that the crate holds one at
        # a time.
        network = _network_of(built, shapes, owners, sheets, names)
        found[network.net] = network

    _network.networks(
        *crossing,
        size,
        aspect,
        None if nets is None else set(nets),
        ElectromigrationError,
        convert,
    )
    return found


Rules = tuple[
    list[str],
    list[str],
    list[tuple[str, list[str], str, int, int]],
    list[tuple[str, int]],
]

# A flat cell as the crate takes it: its shapes, (layer, rectangle, net)
# each; its pins, (net, layer, rectangle) each; the faces where a
# capacitor's or a device's current enters, (key, plate, layer,
# rectangle) each; and the PDK's rules that its network reads.
Crossing = tuple[
    Iterator[tuple[str, tuple[int, int, int, int], str]],
    Iterator[tuple[str, str, tuple[int, int, int, int]]],
    Iterator[tuple[int, int, str, tuple[int, int, int, int]]],
    Rules,
]


def crossed(
    cell: Cell, tech: Tech, poly: bool = False, entries: Sequence[Face] = ()
) -> Crossing:
    """`cell`, a cell that places none, as the crate takes it (`Crossing`),
    with where a capacitor's current enters each of its plates (`plates`)
    and each of `entries`; poly meshed as metal is, given `poly`. Raises
    ElectromigrationError for a cell that places others."""
    if cell.instances:
        raise ElectromigrationError(
            f"{cell.name} places other cells "
            f"({', '.join(i.name for i in cell.instances)}): measure it flat (Flat)"
        )
    shapes = list(cell.shapes)
    faces = [face for pair in plates(shapes, tech) for face in pair] + list(entries)
    return (
        ((s.layer, rect(s.rect), s.net) for s in shapes),
        ((pin.net, pin.layer, rect(pin.rect)) for pin in cell.pins),
        ((f.key, f.plate, f.layer, rect(f.rect)) for f in faces),
        _rules(tech, shapes, poly),
    )


def _rules(tech: Tech, shapes: Sequence[Shape], poly: bool) -> Rules:
    """The PDK's rules that the network reads, as the crate takes them: the
    wire layers, poly among them where it is meshed, the node layers, the
    cut layers of `shapes` with a net, each its layers below and above and
    its spaces, and each wire layer's least width."""
    wires = list(tech.wires) + (["poly"] if poly and "poly" not in tech.wires else [])
    cuts = []
    for layer in sorted({s.layer for s in shapes if s.net}):
        if tech.is_cut(layer):
            cut = tech.cut(layer)
            cuts.append(
                (layer, list(cut.below), cut.above, cut.space_nm, cut.array_space_nm)
            )
    widths = [(layer, tech.layer(layer).min_width_nm) for layer in wires]
    return wires, list(NODE_LAYERS), cuts, widths


def _holder(owners: Sequence[tuple[str, str]], ks: Sequence[int]) -> tuple[str, str]:
    """The instance that draws every one of shapes `ks`, as `owners` says,
    "" and "" where they are of more than one."""
    holders = {owners[k] for k in ks}
    return holders.pop() if len(holders) == 1 else ("", "")


def _share(cuts: int | None, area: float | None) -> float:
    """A node's share of its region's current: a contact's cuts, an int, or
    a plate's area under a cell, an int where the cell's edges it took were
    the face's, else NumPy's float, as the Python computed it."""
    if area is not None:
        return cast(float, np.float64(area))
    assert cuts is not None
    return cuts


def _view(
    buffer: _network.Buffer, dtype: type, count: int, offset: int
) -> npt.NDArray[np.int64] | npt.NDArray[np.float64]:
    """`count` elements of `dtype` at element `offset` of the crate's
    `buffer`, NumPy's view of its memory; an empty array as network.py made
    one, of its own, as a view of nothing would be (its strides and its
    `resize` differ)."""
    if not count:
        return np.array([], dtype=dtype)
    return np.frombuffer(buffer, dtype=dtype, count=count, offset=8 * offset)


def _network_of(
    built: _network.Built,
    shapes: Sequence[Shape],
    owners: Sequence[tuple[str, str]],
    sheets: dict[str, Mapping[Resistances, float]],
    names: Mapping[str, str],
) -> Network:
    """The crate's network `built` as a `Network`: its arrays NumPy's views
    of its memory, a cross-section's span and a plate's area NumPy's floats,
    a shape its cell's own `Rect` and a layer's or net's name the cell's own
    string (`names`), as the Python held them."""

    def name(of: str) -> str:
        return names.get(of, of)

    # A span's ends were NumPy's floats, of the mesh's arrays.
    sections = [
        Section(
            name(layer),
            "x" if axis == "x" else "y",
            at,
            cast(float, np.float64(low)),
            cast(float, np.float64(high)),
        )
        for layer, axis, at, low, high in built.sections
    ]
    edges, faces, entries = built.edges, built.faces, built.entries
    rows = _view(built.crossing, np.int64, entries, 0)
    columns = _view(built.crossing, np.int64, entries, entries)
    face_layer = cast(
        npt.NDArray[np.int64], _view(built.arrays, np.int64, faces, 2 * edges)
    )
    crossing = sparse.csr_matrix(
        ([1.0] * len(rows), (rows, columns)), shape=(len(sections), faces)
    )
    shaped = [(name(layer), ks) for layer, ks in built.shapes]
    return Network(
        name(built.net),
        built.nodes,
        cast(npt.NDArray[np.int64], _view(built.arrays, np.int64, edges, 0)),
        cast(npt.NDArray[np.int64], _view(built.arrays, np.int64, edges, edges)),
        [
            Cut(
                name(layer), cuts, name(below), name(implant), x, y, _holder(owners, ks)
            )
            for layer, cuts, below, implant, x, y, ks in built.cuts
        ],
        [name(layer) for layer in built.layers],
        face_layer,
        cast(
            npt.NDArray[np.float64],
            _view(built.arrays, np.float64, faces, 2 * edges + faces),
        ),
        sections,
        crossing,
        {layer: [shapes[k].rect for k in ks] for layer, ks in shaped},
        [
            (Exit(tuple(m[0]), m[1]), Exit(tuple(a[0]), a[1]), Exit(tuple(b[0]), b[1]))
            for m, a, b in built.pins
        ],
        {
            region: [(node, _share(cuts, area)) for node, cuts, area in shares]
            for region, shares in built.contacts
        },
        {layer: [owners[k] for k in ks] for layer, ks in shaped},
        dict(sheets),
    )
