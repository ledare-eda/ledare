"""A net's resistor network, built from a cell's shapes and pins
(`networks`, `Network`): each piece of its metal on each layer meshed on
its own edges and its cuts' (`meshed`), each face between two cells an
edge of the layer's resistance per square times its geometry; each cut,
or compact array of cuts, a resistor (`Cut`); the nodes where currents
enter, the contacts on diffusion, taps and poly by their region and the
cells of a capacitor's plates; the cross-sections that the check holds
to the limits (`Section`); and the points where the current leaves at
each pin (`Exit`).

Each piece consists of shapes that overlap or share a stretch of edge.
Its mesh keeps every shape's and cut's edges, so no cell straddles one,
each piece of metal counts once however its shapes were drawn, and each
cut covers whole cells (`mesh.meshed`, `MESH_SIZE`, `MESH_ASPECT`).
Neighbouring cells are joined by the layer's resistance per square times
the distance between their centres over their shared edge's length.
Narrow corner overlaps are refused (`mesh.narrow_corners`): the metal
narrows along a diagonal that no cross-section crosses.

A cut or contact joins the cells under it as one node on each layer.
Each compact array, no longer than the widest conductor it joins is
wide, is one resistor of its cut's resistance divided by its cuts,
whose current they share; other cuts, as a finger's row of contacts,
are separate resistors. Diffusion, taps and poly (`NODE_LAYERS`) join
nothing: a contact on one is a node of its own, where its share of the
current entering that region enters, by its cuts. Given poly's resistance
per square, as the poly checks give it (ic/ledare/signoff/
poly_currents/poly_currents.py), poly is meshed as metal is instead, its contacts cuts
between it and the metal above, and a device's current enters it where
its `entries` say (`inlets_of`'s `poly`).

A cross-section is a maximal span of the metal's union along a grid line,
from edge to edge (`Section`). Its current divided by its length is what
the check holds to the metal's limit per um of drawn width: for a straight
wire, its current over its width. A wire's cross-sections are the spans
across it, on the lines of either axis. The density at a point isn't
checked: at an inside corner it peaks higher the finer the mesh, which
the limits don't mean. Cuts are held to their limit per cut."""

from __future__ import annotations

import math
from collections import defaultdict
from collections.abc import Collection, Mapping, Sequence
from dataclasses import dataclass, field

import numpy as np
import numpy.typing as npt
from scipy import sparse

from ic.ledare.layout.cell import Cell, Pin, Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.tech import NODE_LAYERS, Resistances, Tech
from ic.ledare.signoff.electromigration.mesh import (
    MESH_ASPECT,
    MESH_SIZE,
    Axis,
    Mesh,
    meshed,
    narrow_corners,
)
from ic.ledare.signoff.electromigration.shapes import (
    ElectromigrationError,
    Face,
    Index,
    Sets,
    plates,
    regions,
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
    a net's metal that overlap only at a corner, narrowly (`narrow_corners`), and
    for a pin whose middle or ends, where the current leaves it, aren't
    over metal of its net."""
    if cell.instances:
        raise ElectromigrationError(
            f"{cell.name} places other cells "
            f"({', '.join(i.name for i in cell.instances)}): measure it flat (Flat)"
        )
    shapes = list(cell.shapes)
    region_of = regions(shapes)
    faces = [face for pair in plates(shapes, tech) for face in pair] + list(entries)
    owners = list(held) or [("", "")] * len(shapes)
    by_net: dict[str, list[int]] = defaultdict(list)
    for k, shape in enumerate(shapes):
        if shape.net and (nets is None or shape.net in nets):
            by_net[shape.net].append(k)
    implants = Index()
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
            poly,
        ).build()
        for net, members in sorted(by_net.items())
    }


def _pieces(rects: Sequence[Rect]) -> list[list[Rect]]:
    """`rects` by piece of metal: those that overlap or share a stretch of
    edge are one (`Rect.touches`), as those that touch only at a corner
    share no face of a mesh; each piece's in their order."""
    sets = Sets()
    index = Index()
    for k, rect in enumerate(rects):
        sets.new()
        index.add(k, rect)
    for k, rect in enumerate(rects):
        for j in index.near(rect):
            if j > k and rect.touches(rects[j]):
                sets.union(k, j)
    found: dict[int, list[Rect]] = defaultdict(list)
    for k, rect in enumerate(rects):
        found[sets.find(k)].append(rect)
    return list(found.values())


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
        implants: Index,
        size: float,
        aspect: float,
        faces: Sequence[Face],
        owners: Sequence[tuple[str, str]],
        poly: Mapping[Resistances, float] | None = None,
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
        self.index: dict[str, Index] = defaultdict(Index)
        for k in members:
            self.index[shapes[k].layer].add(k, shapes[k].rect)
        wires = set(tech.wires) | ({"poly"} if poly is not None else set())
        # The conductors on which a contact is a node of its own, where its
        # share of what enters the region enters.
        self.node_layers = tuple(layer for layer in NODE_LAYERS if layer not in wires)
        self.sheets = {"poly": poly} if poly is not None else {}
        self.rects: dict[str, list[Rect]] = defaultdict(list)
        self.held: dict[str, list[tuple[str, str]]] = defaultdict(list)
        for k in members:
            if shapes[k].layer in wires:
                self.rects[shapes[k].layer].append(shapes[k].rect)
                self.held[shapes[k].layer].append(owners[k])
        self.nodes = Sets()
        # Each layer's meshes, one for each piece of the net's metal there
        # (`_pieces`), each with the node of its first cell: a cell's node
        # is the first's plus its index; and the pieces by where they are.
        self.meshes: dict[str, list[tuple[Mesh, int]]] = {}
        self.where: dict[str, Index] = defaultdict(Index)
        for layer, rects in sorted(self.rects.items()):
            for a, b, overlap in narrow_corners(rects):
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
            joining = Index()
            cuts = self._joining(layer)
            for k, cut in enumerate(cuts):
                joining.add(k, cut)
            self.meshes[layer] = []
            for piece in _pieces(rects):
                under = {
                    k for r in piece for k in joining.near(r) if cuts[k].overlaps(r)
                }
                mesh = meshed(
                    piece, least * size, aspect, [cuts[k] for k in sorted(under)]
                )
                first = [self.nodes.new() for _ in mesh.cells][0]
                self.where[layer].add(len(self.meshes[layer]), Rect.bounding(piece))
                self.meshes[layer].append((mesh, first))
        self.cuts: list[Cut] = []
        self.ends: list[tuple[int, int]] = []
        self.contacts: dict[int, list[tuple[int, float]]] = defaultdict(list)

    def _joining(self, layer: str) -> list[Rect]:
        """The net's cuts that join wire layer `layer` to another, whose
        edges are grid lines of its mesh, so that each covers whole cells
        and joins only those under it."""
        found: list[Rect] = []
        for k in self.members:
            layer_of = self.shapes[k].layer
            if self.tech.is_cut(layer_of):
                cut = self.tech.cut(layer_of)
                if layer == cut.above or layer in cut.below:
                    found.append(self.shapes[k].rect)
        return found

    def _joined(self, nodes: Sequence[int]) -> int | None:
        """One node for the cells' `nodes`, joined; None for none."""
        if not nodes:
            return None
        for node in nodes[1:]:
            self.nodes.union(nodes[0], node)
        return nodes[0]

    def _near(self, layer: str, rect: Rect) -> list[tuple[Mesh, int]]:
        """The meshes of wire layer `layer`'s pieces near `rect`, with the
        node of each one's first cell."""
        meshes = self.meshes.get(layer, [])
        return [meshes[k] for k in self.where[layer].near(rect)] if meshes else []

    def _at(self, layer: str, x: float, y: float) -> list[int]:
        """The nodes of the cells of wire layer `layer`'s meshes whose closed
        rectangles hold (x, y)."""
        x0, y0 = math.floor(x), math.floor(y)
        near = Rect(x0, y0, x0 + 1, y0 + 1)
        return [
            first + k for mesh, first in self._near(layer, near) for k in mesh.at(x, y)
        ]

    def _under(self, layer: str, rect: Rect) -> list[int]:
        """The nodes of the cells of wire layer `layer`'s meshes that `rect`
        overlaps."""
        return [
            first + k
            for mesh, first in self._near(layer, rect)
            for k in mesh.over(rect)
        ]

    def point(self, layer: str, x: float, y: float) -> int | None:
        """A node joining the cells of wire layer `layer`'s meshes that hold
        (x, y); None if none does."""
        return self._joined(self._at(layer, x, y))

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
        for layer, pieces in self.meshes.items():
            layers.append(layer)
            # The layer's cross-sections, its pieces' together, in the order
            # of their lines and their places along them, as one mesh of the
            # layer would give them.
            found: list[tuple[Axis, float, float, float, list[int]]] = []
            for mesh, first in pieces:
                offset = len(face_layer)
                face_layer += [len(layers) - 1] * len(mesh.a)
                factors += mesh.factor
                a += [number(first + k) for k in mesh.a]
                b += [number(first + k) for k in mesh.b]
                found += [
                    (axis, at, low, high, [offset + face for face in faces])
                    for axis, at, low, high, faces in mesh.sections
                ]
            for axis, at, low, high, faces in sorted(found, key=lambda s: s[:3]):
                rows += [len(sections)] * len(faces)
                columns += faces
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
            dict(self.sheets),
        )

    def _faces(self) -> None:
        """Where a capacitor's current enters each of its plates of the net:
        the cells of the plate's mesh over the area where it faces the other
        plate, each a share of it by its area there."""
        for face in self.faces:
            r = face.rect
            for mesh, first in self._near(face.layer, r):
                for k in mesh.over(r):
                    x0, y0, x1, y1 = mesh.cells[k]
                    area = (min(x1, r.x1) - max(x0, r.x0)) * (
                        min(y1, r.y1) - max(y0, r.y0)
                    )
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
            low = [j for j in below if self.shapes[j].layer in self.node_layers]
            if low:
                lows[k] = self.region_of[low[0]]
                key = f"region {lows[k]}"
            else:
                key = self.shapes[below[0]].layer
            by_layer[(layer, key)].append(k)
        for (layer, _), ks in sorted(by_layer.items()):
            cut = self.tech.cut(layer)
            gap = max(cut.space_nm, cut.array_space_nm)
            arrays = Sets()
            for _ in ks:
                arrays.new()
            position = {k: i for i, k in enumerate(ks)}
            index = Index()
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
        """One node on wire layer `layer` for `array`: the cells of its
        meshes that its cuts overlap, joined."""
        cells = sorted(
            {c for k in array for c in self._under(layer, self.shapes[k].rect)}
        )
        node = self._joined(cells)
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
                if self.shapes[j].layer in self.node_layers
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
        if not self._under(pin.layer, r):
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
