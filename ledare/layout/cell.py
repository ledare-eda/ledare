"""Cells: the shapes of a layout, with their nets, as Python objects.

A `Cell` is built by adding shapes, instances of other cells and pins to it,
and the dummy transistors that its shapes draw beyond its module's devices
(`dummies`), and then frozen; `Cell.proto` and `library` give it as data
(cell.proto).
"""

from __future__ import annotations

import hashlib
from collections.abc import Iterable, Iterator
from dataclasses import dataclass, field
from typing import Literal

from google.protobuf.message import Message

from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2
from ledare.layout.geometry import Rect, Transform

# Where the schematic says that a parent joins a port, at an edge of the
# cell: intent, which the cell's pins must keep (`pinning`), and the sides
# on which a cell abuts its neighbours (`abutment`).
Edge = Literal["top", "bottom", "left", "right"]

# The edges in the order a cell records them, and each as cell.proto has it.
_SIDES: tuple[Edge, ...] = ("top", "bottom", "left", "right")
_EDGES: dict[Edge, circuit_pb2.Port.Edge] = {
    "top": circuit_pb2.Port.TOP,
    "bottom": circuit_pb2.Port.BOTTOM,
    "left": circuit_pb2.Port.LEFT,
    "right": circuit_pb2.Port.RIGHT,
}
_SIDE_OF: dict[int, Edge] = {edge: side for side, edge in _EDGES.items()}


def _abutting(name: str, edges: Iterable[int]) -> frozenset[Edge]:
    """The sides of a cell's recorded abutting edges (`Geometry.abutting`)."""
    sides: list[Edge] = []
    for edge in edges:
        if edge not in _SIDE_OF:
            raise CellError(f"{name} records that it abuts at no edge ({edge})")
        sides.append(_SIDE_OF[edge])
    return frozenset(sides)


class CellError(ValueError):
    """A cell was built or used wrongly."""


@dataclass(frozen=True)
class Shape:
    """A rectangle on a layer, part of `net` ("" for implants and markers,
    for diffusion under a gate, and for a well until `Layout.finish` gives an
    n-well the net of its taps, `connectivity.well_nets`, as the cell names
    it, which joins nothing); in a cell that flattened a
    subcell of its block's stick diagram, the path of the subcell whose own
    drawing drew it (`scope`, cell.proto's `Shape.scope`), "" for the cell's
    own, which the readers of a statement or a record of a drawing take its
    shapes by."""

    layer: str
    rect: Rect
    net: str = ""
    source: int = field(default=cell_pb2.Shape.UNKNOWN, compare=False)
    relaxed_strip: bool = False
    # Out of its text, as what drew it changes no message that names it.
    scope: str = field(default="", compare=False, repr=False)

    def transformed(self, transform: Transform) -> Shape:
        return Shape(
            self.layer,
            transform.rect(self.rect),
            self.net,
            self.source,
            self.relaxed_strip,
            self.scope,
        )


@dataclass(frozen=True)
class SingleCutsStatement:
    """A statement that nets' connections keep single cuts, as a cell
    records it (`Layout.single_cuts`, cell.proto's `SingleCuts`): the nets,
    the reason, and the routing's vias that keep one cut, by name, where it
    names them (`at`), else every connection of the nets."""

    nets: tuple[str, ...]
    why: str
    at: tuple[str, ...] = ()


@dataclass(frozen=True)
class NoMatchedEnclosuresStatement:
    """A statement that matched devices' cuts keep their layers' own least
    enclosures, as a cell records it (`Layout.no_matched_enclosures`, cell.proto's
    `NoMatchedEnclosures`): the devices, every matched device of the cell's
    module where it names none, and the reason."""

    devices: tuple[str, ...]
    why: str


@dataclass(frozen=True)
class AllowUnrelatedStatement:
    """A statement that a block allows other nets' conductors over a matched
    group's gates, as a cell records it (`Layout.allow_unrelated_conductors`,
    cell.proto's `AllowUnrelatedConductors`): the group's members and the
    reason."""

    members: tuple[str, ...]
    why: str


@dataclass(frozen=True)
class PartialSameMetalStatement:
    """A subcell's own statement of the same metal over part of a matched
    group, the members that it draws, as a cell records it (cell.proto's
    `PartialSameMetal`): its members; the scope of the drawing that stated
    it, "" for the cell's own, a subcell's path once its placer flattened it
    (`Shape.scope`); and the groups that it may mean, each its members
    sorted, as the subcell's own drawing found them. The block's own
    `finish` refuses it unless the block states one of them whole at
    coverage "none"."""

    members: tuple[str, ...]
    scope: str = ""
    eligible: tuple[tuple[str, ...], ...] = ()


@dataclass(frozen=True)
class GapsAlikeStatement:
    """A statement that gaps between native rows are held equal, as a cell
    records it (`Layout.state` of `alike(...)`, cell.proto's `GapsAlike`):
    each gap, by the row above it and the row below it, with its width in
    nm as the rows finally stand, and the reason."""

    gaps: tuple[tuple[str, str, int], ...]
    why: str


@dataclass(frozen=True)
class GuardRingStatement:
    """A guard ring that a block states around its rows, as a cell records
    it (cell.proto's `GuardRing`): its name, its taps' net, whether they
    are a well's, the devices that it surrounds, its sides' taps as drawn,
    top, bottom, left and right, the rows of contacts across them, and
    the ring that it surrounds, for a second ring (`Taps.around`)."""

    name: str
    net: str
    well: bool
    devices: tuple[str, ...]
    top: Rect
    bottom: Rect
    left: Rect
    right: Rect
    contact_rows: int = 1
    around: str = ""

    def sides(self) -> dict[str, Rect]:
        """Its sides' taps, by side."""
        return {
            "top": self.top,
            "bottom": self.bottom,
            "left": self.left,
            "right": self.right,
        }


@dataclass(frozen=True)
class TapRowRecord:
    """A tap row of the rows as a cell records it (cell.proto's `TapRow`):
    its tap as placed, the rows of contacts across it and its rail's
    height."""

    tap: Rect
    contact_rows: int
    rail_height: int


@dataclass(frozen=True)
class RowGroupRecord:
    """A group of a transistor row's plan as a cell records it (cell.proto's
    `RowGroup`)."""

    device: str
    fingers: int
    flipped: bool
    matched: bool


@dataclass(frozen=True)
class TransistorRowRecord:
    """A transistor row of the rows as a cell records it (cell.proto's
    `TransistorRow`): its diffusion as placed and its plan."""

    active: Rect
    groups: tuple[RowGroupRecord, ...]
    symmetric: bool
    images: tuple[RowGroupRecord, ...]
    up: bool
    dummies: int
    butted: bool
    marks: tuple[str, ...]


@dataclass(frozen=True)
class TurnedDeviceRecord:
    """A device whose drawing the cell turns a quarter, as a cell records it
    (cell.proto's `TurnedDevice`): its name in the cell's module, its
    drawing's turn, 90 or 270, after a mirror about x where `mirror`, and,
    of a MIM capacitor, the top plates of its units that the cell turns, in
    the cell's frame, sorted. A subcell's own drawing's cell records each
    MIM capacitor and resistor that it draws, its turn 0 or 180 too, with
    all of its top plates, for its placer to compose (layout/subcells.py)."""

    device: str
    rotation: int
    mirror: bool = False
    plates: tuple[Rect, ...] = ()


@dataclass(frozen=True)
class RelaxationStatement:
    """A block's scoped reason for keeping a G13 minimum: by nets and
    layers, and, for a `no_end_pads` that names the routing's vias, by
    those vias (`at`), whose cuts alone it covers (`Cell.named_cuts`);
    empty for every cut of its nets and layers, and for every other
    kind."""

    nets: tuple[str, ...]
    layers: tuple[str, ...]
    why: str
    at: tuple[str, ...] = ()


@dataclass(frozen=True)
class OpenLayersStatement:
    """Layers that a block leaves open for what places it, with why
    (`Layout.leave_open`)."""

    layers: tuple[str, ...]
    why: str


@dataclass(frozen=True)
class G13Line:
    """A minimum-width line, a gate's least end cap or a cut's least
    enclosure that has room for the PDK's relaxed figure; its `line`
    keeps the drawing that drew it (`Shape.scope`), so that two drawings'
    findings at one line stay two (signoff/main.py's `record_g13_lines`)."""

    line: Shape
    target_width_nm: int
    drawn_width_nm: int
    statement: str = ""
    why: str = ""
    # "" for a line's width, "end_cap", "enclosure" or "space"
    # (cell.proto).
    kind: str = ""


@dataclass(frozen=True)
class G13Outcome:
    """Why the width pass left one original line at least width."""

    line: Shape
    reason: str


@dataclass(frozen=True)
class EndPadOutcome:
    """A recorded cut's measured end-pad answer on one metal; in a cell that
    a flatten can meet two of one cut in, a subcell's own drawing's or its
    placer's, the direction of the line whose end it is, "x" or "y"
    (`along`), as the pass tells two ends of one cut on one metal apart,
    and the path of the subcell whose drawing judged it (`scope`), "" for
    the cell's own."""

    cut: Shape
    metal: str
    drawn: bool
    blocker: str = ""
    statement_why: str = ""
    along: str = ""
    scope: str = ""


@dataclass(frozen=True)
class NamedCut:
    """A cut that a via that a statement of single cuts names drew
    (`SingleCutsStatement.at`), with the via's name, as the lowering knew
    it (cell.proto's `NamedCut`)."""

    via: str
    cut: Shape


@dataclass(frozen=True)
class SubcellScope:
    """A subcell of the block's stick diagram that a cell's drawing placed
    and flattened, as the cell records it (cell.proto's `SubcellScope`):
    its path, its def's name, or, of a subcell that it flattened in turn,
    its path and that one's ("first/inner"); where it stood in the cell; its
    cell's bounding box; and what its own drawing recorded and stated, the
    box and these in its own frame: its transistor rows, tap rows and guard
    rings, its statements of the rows' least figures and gaps alike, and its
    statements of single cuts, end pads and least widths, the cuts that the
    vias that they name drew, and its statements that allow other nets'
    conductors over a matched group's gates, each of which covers what its
    own drawing drew alone, the shapes of the cell of its scope
    (`Shape.scope`); and the blocks that its drawing placed, by their
    instance names, sorted, which the flatten places in the cell under
    those names, within its drawing (`instances`)."""

    path: str
    transform: Transform
    box: Rect
    transistor_rows: tuple[TransistorRowRecord, ...] = ()
    tap_rows: tuple[TapRowRecord, ...] = ()
    guard_rings: tuple[GuardRingStatement, ...] = ()
    least_rows: tuple[RelaxationStatement, ...] = ()
    gaps_alike: tuple[GapsAlikeStatement, ...] = ()
    single_cuts: tuple[SingleCutsStatement, ...] = ()
    no_end_pads: tuple[RelaxationStatement, ...] = ()
    least_widths: tuple[RelaxationStatement, ...] = ()
    named_cuts: tuple[NamedCut, ...] = ()
    allow_unrelated_conductors: tuple[AllowUnrelatedStatement, ...] = ()
    instances: tuple[str, ...] = ()


@dataclass(frozen=True)
class Pin:
    """A port of the cell's module on a conductor; where its metal is
    another drawing's, which the cell re-exports, a `pass_through`'s copy
    of a placed cell's pin (`Layout.pass_pin`), that drawing's path
    (`scope`, cell.proto's `Pin.scope`), "" for the cell's own, so that a
    cell that passes the pin on keeps the drawing that drew it."""

    net: str
    layer: str
    rect: Rect
    scope: str = field(default="", compare=False, repr=False)

    def transformed(self, transform: Transform) -> Pin:
        return Pin(self.net, self.layer, transform.rect(self.rect), self.scope)


class Instance:
    """A cell placed in another, as instance `name` of the module's netlist.

    Move it with `move` or `place` until the cell it is in is finished.
    """

    def __init__(self, name: str, cell: Cell, parent: Cell) -> None:
        self.name = name
        self.cell = cell
        self.transform = Transform()
        self._parent = parent

    def move(self, dx: int, dy: int) -> Instance:
        """Moves the instance by (dx, dy)."""
        self._parent._check_open()
        t = self.transform
        self.transform = Transform(t.x + dx, t.y + dy, t.rotation, t.mirror)
        return self

    def orient(self, rotation: int = 0, mirror: bool = False) -> Instance:
        """Turns the instance about its cell's origin: mirrored about the x
        axis if `mirror`, then rotated by `rotation` degrees, keeping its
        position."""
        self._parent._check_open()
        t = self.transform
        self.transform = Transform(t.x, t.y, rotation, mirror)
        return self

    def place(
        self,
        *,
        left: int | None = None,
        right: int | None = None,
        bottom: int | None = None,
        top: int | None = None,
    ) -> Instance:
        """Moves the instance so that its bounding box's edges are where
        given."""
        box = self.bbox
        dx = dy = 0
        if left is not None:
            dx = left - box.x0
        elif right is not None:
            dx = right - box.x1
        if bottom is not None:
            dy = bottom - box.y0
        elif top is not None:
            dy = top - box.y1
        return self.move(dx, dy)

    @property
    def bbox(self) -> Rect:
        return self.transform.rect(self.cell.bbox)

    def pins(self, net: str | None = None) -> list[Pin]:
        """The placed cell's pins, of port `net` or all, where they are in the
        cell the instance is in."""
        return [
            pin.transformed(self.transform)
            for pin in self.cell.pins
            if net is None or pin.net == net
        ]

    def pin(self, net: str) -> Pin:
        """The placed cell's pin of port `net`; it must have exactly one."""
        pins = self.pins(net)
        if len(pins) != 1:
            raise CellError(
                f"{self.name} ({self.cell.name}) has {len(pins)} pins of {net!r}"
            )
        return pins[0]


class Cell:
    """A cell under construction, or finished (frozen)."""

    def __init__(self, name: str) -> None:
        self.name = name
        self.shapes: list[Shape] = []
        self.instances: list[Instance] = []
        self.pins: list[Pin] = []
        # The dummy transistors that the shapes draw, which the module's
        # netlist doesn't have: MOSFETs of its nets (see cell.proto).
        self.dummies: list[circuit_pb2.Device] = []
        # The devices of the module whose drawing the cell turns a quarter,
        # in its own frame (see cell.proto).
        self.turned: list[TurnedDeviceRecord] = []
        # The nets whose connections the block states keep single cuts,
        # each statement with its reason, and the cuts of the vias that
        # they name (see cell.proto).
        self.single_cuts: list[SingleCutsStatement] = []
        self.least_widths: list[RelaxationStatement] = []
        self.no_matched_enclosures: list[NoMatchedEnclosuresStatement] = []
        # The matched groups over whose gates the block allows other nets'
        # conductors, each with its reason (see cell.proto).
        self.allow_unrelated_conductors: list[AllowUnrelatedStatement] = []
        # A subcell's statements of the same metal over part of a matched
        # group, and those of the subcells that it flattened (see
        # cell.proto).
        self.partial_same_metal: list[PartialSameMetalStatement] = []
        # The gaps between the rows held equal, each statement with its gaps
        # as they stand and its reason (see cell.proto).
        self.gaps_alike: list[GapsAlikeStatement] = []
        self.no_end_pads: list[RelaxationStatement] = []
        self.least_rows: list[RelaxationStatement] = []
        # The layers that the block leaves open (see cell.proto).
        self.open_layers: list[OpenLayersStatement] = []
        # Whether the drawing is its own image top to bottom (see
        # cell.proto).
        self.top_to_bottom = False
        # The edges at which the block states that the cell abuts its
        # neighbours (see cell.proto).
        self.abutting: frozenset[Edge] = frozenset()
        self.g13_lines: list[G13Line] = []
        self.g13_outcomes: list[G13Outcome] = []
        # The guard rings that the block states around its rows (see
        # cell.proto).
        self.guard_rings: list[GuardRingStatement] = []
        # The rows' tap rows and transistor rows (see cell.proto).
        self.tap_rows: list[TapRowRecord] = []
        self.transistor_rows: list[TransistorRowRecord] = []
        self.end_pad_outcomes: list[EndPadOutcome] = []
        self.named_cuts: list[NamedCut] = []
        # For external cells: their GDS and the name of the cell in it.
        self.external: tuple[bytes, str] | None = None
        # Whether it is a subcell's cell, of its placer's stick diagram
        # (stick_format.md, "Subcells"), which its placer's row of cells
        # places until its placer's `finish` flattens it: transparent, its
        # nets its placer's own, the blocks that it places instances of its
        # placer's module, at their own paths. It never reaches a GDS.
        self.subcell = False
        # The subcells that the cell's drawing flattened, each with its
        # records that hold in its own frame (see cell.proto).
        self.subcells: list[SubcellScope] = []
        self._frozen = False

    @staticmethod
    def from_gds(name: str, gds: bytes, pins: list[Pin]) -> Cell:
        """A finished cell drawn elsewhere: cell `name` of a GDS file, with
        its ports' pins as given."""
        cell = Cell(name)
        cell.external = (gds, name)
        cell.pins = list(pins)
        cell.freeze()
        return cell

    @property
    def frozen(self) -> bool:
        return self._frozen

    def freeze(self) -> None:
        """Finishes the cell; it can't change afterwards."""
        self._frozen = True

    def _check_open(self) -> None:
        if self._frozen:
            raise CellError(f"{self.name} is finished and can't change")

    def add(
        self,
        layer: str,
        rect: Rect,
        net: str = "",
        source: int = cell_pb2.Shape.UNKNOWN,
        relaxed_strip: bool = False,
        scope: str = "",
    ) -> Shape:
        self._check_open()
        shape = Shape(layer, rect, net, source, relaxed_strip, scope)
        self.shapes.append(shape)
        return shape

    def place(self, name: str, cell: Cell) -> Instance:
        """Places finished cell `cell` as instance `name`, at the origin."""
        self._check_open()
        if not cell.frozen:
            raise CellError(f"{cell.name} must be finished before it is placed")
        if any(instance.name == name for instance in self.instances):
            raise CellError(f"{self.name} already has an instance {name}")
        instance = Instance(name, cell, self)
        self.instances.append(instance)
        return instance

    def pin(self, net: str, layer: str, rect: Rect, scope: str = "") -> Pin:
        self._check_open()
        pin = Pin(net, layer, rect, scope)
        self.pins.append(pin)
        return pin

    def dummy(self, device: circuit_pb2.Device) -> None:
        """Reports `device`, a MOSFET that the cell's shapes draw and its
        module's netlist doesn't have: dummies (see cell.proto)."""
        self._check_open()
        if device.WhichOneof("kind") != "mosfet":
            raise CellError(f"dummy {device.name} of {self.name} is not a MOSFET")
        copy = circuit_pb2.Device()
        copy.CopyFrom(device)
        self.dummies.append(copy)

    def opened(self) -> set[str]:
        """The layers that the block leaves open (`open_layers`)."""
        return {layer for stated in self.open_layers for layer in stated.layers}

    @property
    def bbox(self) -> Rect:
        """The bounding box of the cell's shapes, pins and instances."""
        rects = [shape.rect for shape in self.shapes]
        rects += [pin.rect for pin in self.pins]
        rects += [instance.bbox for instance in self.instances]
        if not rects:
            raise CellError(f"{self.name} is empty")
        return Rect.bounding(rects)

    def flat(self) -> Iterator[tuple[str, Shape]]:
        """Every shape in the cell and the cells below it, where it is in
        this cell, with the path of instances it is in ("" for the cell's
        own shapes, "X1/X3" for a shape two levels down). External cells'
        shapes aren't known."""
        for shape in self.shapes:
            yield "", shape
        for instance in self.instances:
            for path, shape in instance.cell.flat():
                yield (
                    f"{instance.name}/{path}" if path else instance.name,
                    shape.transformed(instance.transform),
                )

    def walk(self, path: str = "") -> Iterator[tuple[str, Cell]]:
        """This cell, at `path`, and the cells placed in it, at every level,
        each with its path, as `flat` names it ("X1/X3" two levels down),
        depth first, in the order they were placed."""
        yield path, self
        for instance in self.instances:
            yield from instance.cell.walk(
                f"{path}/{instance.name}" if path else instance.name
            )

    def proto(self) -> cell_pb2.Cell:
        """The cell as data, without the cells it places."""
        cell = cell_pb2.Cell(name=self.name)
        pins = [
            cell_pb2.Pin(
                net=pin.net, layer=pin.layer, rect=pin.rect.proto(), scope=pin.scope
            )
            for pin in self.pins
        ]
        if self.external is not None:
            gds, name = self.external
            cell.external_gds.CopyFrom(
                cell_pb2.ExternalGds(gds=gds, cell=name, pins=pins)
            )
            return cell
        geometry = cell.geometry
        geometry.SetInParent()
        for shape in self.shapes:
            geometry.shapes.add(
                layer=shape.layer,
                net=shape.net,
                rect=shape.rect.proto(),
                source=shape.source,
                relaxed_strip=shape.relaxed_strip,
                scope=shape.scope,
            )
        for instance in self.instances:
            t = instance.transform
            geometry.placements.add(
                name=instance.name,
                cell=instance.cell.name,
                x=t.x,
                y=t.y,
                rotation=t.rotation,
                mirror=t.mirror,
            )
        geometry.pins.extend(pins)
        geometry.dummies.extend(self.dummies)
        for turned in self.turned:
            geometry.turned.add(
                device=turned.device,
                rotation=turned.rotation,
                mirror=turned.mirror,
                plates=[plate.proto() for plate in turned.plates],
            )
        for stated in self.single_cuts:
            geometry.single_cuts.add(nets=stated.nets, why=stated.why, at=stated.at)
        for declined in self.no_matched_enclosures:
            geometry.no_matched_enclosures.add(
                devices=declined.devices, why=declined.why
            )
        for allowed in self.allow_unrelated_conductors:
            geometry.allow_unrelated_conductors.add(
                members=allowed.members, why=allowed.why
            )
        for partial in self.partial_same_metal:
            geometry.partial_same_metal.add(
                members=partial.members,
                scope=partial.scope,
                eligible=[
                    cell_pb2.SameMetalGroup(members=group) for group in partial.eligible
                ],
            )
        geometry.gaps_alike.extend(_gaps_alike_proto(held) for held in self.gaps_alike)
        geometry.least_widths.extend(_relaxation_proto(s) for s in self.least_widths)
        geometry.no_end_pads.extend(_relaxation_proto(s) for s in self.no_end_pads)
        geometry.least_rows.extend(_relaxation_proto(s) for s in self.least_rows)
        for opened in self.open_layers:
            geometry.open_layers.add(layers=opened.layers, why=opened.why)
        geometry.top_to_bottom = self.top_to_bottom
        geometry.abutting.extend(
            _EDGES[side] for side in _SIDES if side in self.abutting
        )
        for finding in self.g13_lines:
            geometry.g13_lines.add(
                line=cell_pb2.Shape(
                    layer=finding.line.layer,
                    net=finding.line.net,
                    rect=finding.line.rect.proto(),
                    scope=finding.line.scope,
                ),
                target_width_nm=finding.target_width_nm,
                drawn_width_nm=finding.drawn_width_nm,
                statement=finding.statement,
                why=finding.why,
                kind=finding.kind,
            )
        geometry.guard_rings.extend(_ring_proto(r) for r in self.guard_rings)
        geometry.tap_rows.extend(_tap_row_proto(r) for r in self.tap_rows)
        geometry.transistor_rows.extend(
            _transistor_row_proto(r) for r in self.transistor_rows
        )
        for outcome in self.g13_outcomes:
            geometry.g13_outcomes.add(
                line=cell_pb2.Shape(
                    layer=outcome.line.layer,
                    net=outcome.line.net,
                    rect=outcome.line.rect.proto(),
                ),
                reason=outcome.reason,
            )
        for outcome in self.end_pad_outcomes:
            geometry.end_pad_outcomes.add(
                cut=cell_pb2.Shape(
                    layer=outcome.cut.layer,
                    net=outcome.cut.net,
                    rect=outcome.cut.rect.proto(),
                ),
                metal=outcome.metal,
                drawn=outcome.drawn,
                blocker=outcome.blocker,
                statement_why=outcome.statement_why,
                along=outcome.along,
                scope=outcome.scope,
            )
        for named in self.named_cuts:
            geometry.named_cuts.add(
                via=named.via,
                cut=cell_pb2.Shape(
                    layer=named.cut.layer,
                    net=named.cut.net,
                    rect=named.cut.rect.proto(),
                ),
            )
        geometry.subcells.extend(_scope_proto(scope) for scope in self.subcells)
        geometry.subcell = self.subcell
        return cell

    def cells(self) -> dict[str, Cell]:
        """This cell and every cell below it, by name. Two different cells of
        one name are an error: a GDS has one cell per name."""
        found: dict[str, Cell] = {}
        fingerprints: dict[str, str] = {}

        def visit(cell: Cell) -> None:
            known = found.get(cell.name)
            if known is not None:
                if known is not cell:
                    if cell.name not in fingerprints:
                        fingerprints[cell.name] = known.fingerprint()
                    if cell.fingerprint() != fingerprints[cell.name]:
                        raise CellError(f"two different cells are named {cell.name}")
                return
            found[cell.name] = cell
            for instance in cell.instances:
                visit(instance.cell)

        visit(self)
        return found

    def library(self, pdk: str) -> cell_pb2.Library:
        """This cell and every cell below it, as data."""
        cells = self.cells()
        encoded = {name: cell.proto() for name, cell in cells.items()}
        # A GDS library has one cell of each name. Identical geometry may
        # have been built along different paths, so combine its source
        # conservatively before recording it for guideline attribution.
        sources: dict[str, dict[bytes, cell_pb2.Shape.Source]] = {}
        priority = {
            cell_pb2.Shape.GENERATED: 0,
            cell_pb2.Shape.UNKNOWN: 1,
            cell_pb2.Shape.BLOCK: 2,
        }

        def key(shape: cell_pb2.Shape) -> bytes:
            copy = cell_pb2.Shape()
            copy.CopyFrom(shape)
            copy.ClearField("source")
            return copy.SerializeToString(deterministic=True)

        def visit(cell: Cell) -> None:
            by_shape = sources.setdefault(cell.name, {})
            for shape in cell.proto().geometry.shapes:
                identity = key(shape)
                previous = by_shape.get(identity, cell_pb2.Shape.GENERATED)
                if priority[shape.source] > priority[previous]:
                    by_shape[identity] = shape.source
                else:
                    by_shape.setdefault(identity, previous)
            for instance in cell.instances:
                visit(instance.cell)

        visit(self)
        for name, proto in encoded.items():
            for shape in proto.geometry.shapes:
                shape.source = sources[name][key(shape)]
        return cell_pb2.Library(
            cells=[encoded[name] for name in sorted(encoded)],
            top=self.name,
            pdk=pdk,
        )

    def fingerprint(self) -> str:
        """A hash of the cell's contents and of the contents of every cell
        below it, independent of the order its shapes were added in: its
        shapes, placements, pins, dummies and turned devices, which LVS's
        reference reads, and what a parent that places it reads of it, the
        edges where it abuts and its fill's settings (the layers that it
        leaves open, without the reasons, and whether it is drawn top to
        bottom, which fill.py reads of every placed cell), so that two
        cells of one name that differ in those are different cells
        (`cells`), rather than one standing for both."""
        cell = self.proto()
        if cell.HasField("geometry"):
            geometry = cell.geometry
            # Provenance changes how a DRC marker is attributed, not the
            # geometry or identity of a cell shared by two instances.
            for shape in geometry.shapes:
                shape.ClearField("source")

            def key(message: Message) -> bytes:
                return message.SerializeToString(deterministic=True)

            shapes = sorted(geometry.shapes, key=key)
            placements = sorted(geometry.placements, key=key)
            pins = sorted(geometry.pins, key=key)
            dummies = sorted(geometry.dummies, key=key)
            turned = sorted(geometry.turned, key=key)
            abutting = list(geometry.abutting)
            # The layers that fill reads, not the statements' reasons.
            open_layers = sorted(
                {layer for s in geometry.open_layers for layer in s.layers}
            )
            top_to_bottom = geometry.top_to_bottom
            geometry.Clear()
            geometry.shapes.extend(shapes)
            geometry.placements.extend(placements)
            geometry.pins.extend(pins)
            geometry.dummies.extend(dummies)
            geometry.turned.extend(turned)
            geometry.abutting.extend(abutting)
            if open_layers:
                geometry.open_layers.add(layers=open_layers)
            geometry.top_to_bottom = top_to_bottom
        digest = hashlib.sha256(cell.SerializeToString(deterministic=True))
        for instance in sorted(self.instances, key=lambda i: i.name):
            digest.update(instance.cell.fingerprint().encode())
        return digest.hexdigest()


class Nets:
    """The nets of the cells placed in a cell, at every level, as the cell
    names them: a placed block's port by the net that its instance joins it
    to, and its other nets by their path, "X1/mid", as `Cell.flat` names
    the paths of its shapes. The cells are named after the modules of
    `package`, whose instances are named as the cells' instances are."""

    def __init__(self, cell: Cell, package: circuit_pb2.Package) -> None:
        self._modules = {module.name: module for module in package.modules}
        # Each placed cell's ports as the cell names them, and the prefix of
        # its other nets, by its path.
        self._names: dict[str, tuple[dict[str, str], str]] = {}
        self._visit(cell, "", {}, "")

    def _visit(self, cell: Cell, path: str, outer: dict[str, str], prefix: str) -> None:
        self._names[path] = (outer, prefix)
        module = self._modules.get(cell.name)
        if module is None or not module.HasField("netlist"):
            return
        connections = {
            i.name: {c.port: self.net(path, c.net) for c in i.connections}
            for i in module.netlist.instances
        }
        for instance in cell.instances:
            self._visit(
                instance.cell,
                f"{path}/{instance.name}" if path else instance.name,
                connections.get(instance.name, {}),
                f"{prefix}{instance.name}/",
            )

    def net(self, path: str, net: str) -> str:
        """Net `net` of the cell placed at `path`, as the cell names it; ""
        for no net."""
        outer, prefix = self._names.get(path, ({}, f"{path}/" if path else ""))
        return outer.get(net, prefix + net) if net else ""


def _group_proto(group: RowGroupRecord) -> cell_pb2.RowGroup:
    return cell_pb2.RowGroup(
        device=group.device,
        fingers=group.fingers,
        flipped=group.flipped,
        matched=group.matched,
    )


def _group_record(group: cell_pb2.RowGroup) -> RowGroupRecord:
    return RowGroupRecord(group.device, group.fingers, group.flipped, group.matched)


def _ring_proto(ring: GuardRingStatement) -> cell_pb2.GuardRing:
    return cell_pb2.GuardRing(
        name=ring.name,
        net=ring.net,
        well=ring.well,
        devices=ring.devices,
        top=ring.top.proto(),
        bottom=ring.bottom.proto(),
        left=ring.left.proto(),
        right=ring.right.proto(),
        contact_rows=ring.contact_rows,
        around=ring.around,
    )


def _ring_record(ring: cell_pb2.GuardRing) -> GuardRingStatement:
    return GuardRingStatement(
        ring.name,
        ring.net,
        ring.well,
        tuple(ring.devices),
        Rect.of(ring.top),
        Rect.of(ring.bottom),
        Rect.of(ring.left),
        Rect.of(ring.right),
        ring.contact_rows,
        ring.around,
    )


def _tap_row_proto(record: TapRowRecord) -> cell_pb2.TapRow:
    return cell_pb2.TapRow(
        tap=record.tap.proto(),
        contact_rows=record.contact_rows,
        rail_height_nm=record.rail_height,
    )


def _tap_row_record(record: cell_pb2.TapRow) -> TapRowRecord:
    return TapRowRecord(Rect.of(record.tap), record.contact_rows, record.rail_height_nm)


def _transistor_row_proto(placed: TransistorRowRecord) -> cell_pb2.TransistorRow:
    return cell_pb2.TransistorRow(
        active=placed.active.proto(),
        groups=[_group_proto(g) for g in placed.groups],
        symmetric=placed.symmetric,
        images=[_group_proto(g) for g in placed.images],
        up=placed.up,
        dummies=placed.dummies,
        butted=placed.butted,
        marks=placed.marks,
    )


def _transistor_row_record(placed: cell_pb2.TransistorRow) -> TransistorRowRecord:
    return TransistorRowRecord(
        Rect.of(placed.active),
        tuple(_group_record(g) for g in placed.groups),
        placed.symmetric,
        tuple(_group_record(g) for g in placed.images),
        placed.up,
        placed.dummies,
        placed.butted,
        tuple(placed.marks),
    )


def _relaxation_proto(stated: RelaxationStatement) -> cell_pb2.RelaxationStatement:
    return cell_pb2.RelaxationStatement(
        nets=stated.nets, layers=stated.layers, why=stated.why, at=stated.at
    )


def _relaxation_record(stated: cell_pb2.RelaxationStatement) -> RelaxationStatement:
    return RelaxationStatement(
        tuple(stated.nets), tuple(stated.layers), stated.why, tuple(stated.at)
    )


def _gaps_alike_proto(held: GapsAlikeStatement) -> cell_pb2.GapsAlike:
    return cell_pb2.GapsAlike(
        gaps=[
            cell_pb2.GapAlike(upper=upper, lower=lower, width=width)
            for upper, lower, width in held.gaps
        ],
        why=held.why,
    )


def _gaps_alike_record(held: cell_pb2.GapsAlike) -> GapsAlikeStatement:
    return GapsAlikeStatement(
        tuple((g.upper, g.lower, g.width) for g in held.gaps), held.why
    )


def _named_proto(named: NamedCut) -> cell_pb2.NamedCut:
    return cell_pb2.NamedCut(
        via=named.via,
        cut=cell_pb2.Shape(
            layer=named.cut.layer, net=named.cut.net, rect=named.cut.rect.proto()
        ),
    )


def _named_record(named: cell_pb2.NamedCut) -> NamedCut:
    return NamedCut(
        named.via, Shape(named.cut.layer, Rect.of(named.cut.rect), named.cut.net)
    )


def _scope_proto(scope: SubcellScope) -> cell_pb2.SubcellScope:
    t = scope.transform
    proto = cell_pb2.SubcellScope(
        path=scope.path,
        x=t.x,
        y=t.y,
        rotation=t.rotation,
        mirror=t.mirror,
        box=scope.box.proto(),
        transistor_rows=[_transistor_row_proto(r) for r in scope.transistor_rows],
        tap_rows=[_tap_row_proto(r) for r in scope.tap_rows],
        guard_rings=[_ring_proto(r) for r in scope.guard_rings],
        least_rows=[_relaxation_proto(s) for s in scope.least_rows],
        gaps_alike=[_gaps_alike_proto(s) for s in scope.gaps_alike],
        no_end_pads=[_relaxation_proto(s) for s in scope.no_end_pads],
        least_widths=[_relaxation_proto(s) for s in scope.least_widths],
        named_cuts=[_named_proto(n) for n in scope.named_cuts],
        allow_unrelated_conductors=[
            cell_pb2.AllowUnrelatedConductors(members=s.members, why=s.why)
            for s in scope.allow_unrelated_conductors
        ],
        instances=scope.instances,
    )
    for stated in scope.single_cuts:
        proto.single_cuts.add(nets=stated.nets, why=stated.why, at=stated.at)
    return proto


def _scope_record(scope: cell_pb2.SubcellScope) -> SubcellScope:
    return SubcellScope(
        scope.path,
        Transform(scope.x, scope.y, scope.rotation, scope.mirror),
        Rect.of(scope.box),
        tuple(_transistor_row_record(r) for r in scope.transistor_rows),
        tuple(_tap_row_record(r) for r in scope.tap_rows),
        tuple(_ring_record(r) for r in scope.guard_rings),
        tuple(_relaxation_record(s) for s in scope.least_rows),
        tuple(_gaps_alike_record(s) for s in scope.gaps_alike),
        tuple(
            SingleCutsStatement(tuple(s.nets), s.why, tuple(s.at))
            for s in scope.single_cuts
        ),
        tuple(_relaxation_record(s) for s in scope.no_end_pads),
        tuple(_relaxation_record(s) for s in scope.least_widths),
        tuple(_named_record(n) for n in scope.named_cuts),
        tuple(
            AllowUnrelatedStatement(tuple(s.members), s.why)
            for s in scope.allow_unrelated_conductors
        ),
        tuple(scope.instances),
    )


def from_library(library: cell_pb2.Library) -> Cell:
    """The top cell of `library`, with the cells it places, as Python
    objects."""
    protos = {cell.name: cell for cell in library.cells}
    made: dict[str, Cell] = {}

    def make(name: str) -> Cell:
        if name in made:
            return made[name]
        proto = protos.get(name)
        if proto is None:
            raise CellError(f"the library has no cell {name}")
        pins = [
            Pin(pin.net, pin.layer, Rect.of(pin.rect), pin.scope)
            for pin in (
                proto.external_gds.pins
                if proto.HasField("external_gds")
                else proto.geometry.pins
            )
        ]
        if proto.HasField("external_gds"):
            cell = Cell.from_gds(name, proto.external_gds.gds, pins)
            cell.external = (proto.external_gds.gds, proto.external_gds.cell)
        else:
            cell = Cell(name)
            for shape in proto.geometry.shapes:
                cell.add(
                    shape.layer,
                    Rect.of(shape.rect),
                    shape.net,
                    shape.source,
                    shape.relaxed_strip,
                    shape.scope,
                )
            for placement in proto.geometry.placements:
                instance = cell.place(placement.name, make(placement.cell))
                instance.transform = Transform(
                    placement.x, placement.y, placement.rotation, placement.mirror
                )
            for device in proto.geometry.dummies:
                cell.dummy(device)
            cell.turned = [
                TurnedDeviceRecord(
                    t.device,
                    t.rotation,
                    t.mirror,
                    tuple(Rect.of(plate) for plate in t.plates),
                )
                for t in proto.geometry.turned
            ]
            cell.single_cuts = [
                SingleCutsStatement(tuple(stated.nets), stated.why, tuple(stated.at))
                for stated in proto.geometry.single_cuts
            ]
            cell.no_matched_enclosures = [
                NoMatchedEnclosuresStatement(tuple(s.devices), s.why)
                for s in proto.geometry.no_matched_enclosures
            ]
            cell.allow_unrelated_conductors = [
                AllowUnrelatedStatement(tuple(s.members), s.why)
                for s in proto.geometry.allow_unrelated_conductors
            ]
            cell.partial_same_metal = [
                PartialSameMetalStatement(
                    tuple(s.members),
                    s.scope,
                    tuple(tuple(g.members) for g in s.eligible),
                )
                for s in proto.geometry.partial_same_metal
            ]
            cell.gaps_alike = [_gaps_alike_record(s) for s in proto.geometry.gaps_alike]
            cell.least_widths = [
                _relaxation_record(s) for s in proto.geometry.least_widths
            ]
            cell.no_end_pads = [
                _relaxation_record(s) for s in proto.geometry.no_end_pads
            ]
            cell.least_rows = [_relaxation_record(s) for s in proto.geometry.least_rows]
            cell.open_layers = [
                OpenLayersStatement(tuple(s.layers), s.why)
                for s in proto.geometry.open_layers
            ]
            cell.top_to_bottom = proto.geometry.top_to_bottom
            cell.abutting = _abutting(name, proto.geometry.abutting)
            cell.g13_lines = [
                G13Line(
                    Shape(
                        f.line.layer,
                        Rect.of(f.line.rect),
                        f.line.net,
                        f.line.source,
                        scope=f.line.scope,
                    ),
                    f.target_width_nm,
                    f.drawn_width_nm,
                    f.statement,
                    f.why,
                    f.kind,
                )
                for f in proto.geometry.g13_lines
            ]
            cell.guard_rings = [_ring_record(r) for r in proto.geometry.guard_rings]
            cell.tap_rows = [_tap_row_record(r) for r in proto.geometry.tap_rows]
            cell.transistor_rows = [
                _transistor_row_record(r) for r in proto.geometry.transistor_rows
            ]
            cell.g13_outcomes = [
                G13Outcome(
                    Shape(o.line.layer, Rect.of(o.line.rect), o.line.net), o.reason
                )
                for o in proto.geometry.g13_outcomes
            ]
            cell.end_pad_outcomes = [
                EndPadOutcome(
                    Shape(o.cut.layer, Rect.of(o.cut.rect), o.cut.net),
                    o.metal,
                    o.drawn,
                    o.blocker,
                    o.statement_why,
                    o.along,
                    o.scope,
                )
                for o in proto.geometry.end_pad_outcomes
            ]
            cell.named_cuts = [
                NamedCut(
                    named.via,
                    Shape(named.cut.layer, Rect.of(named.cut.rect), named.cut.net),
                )
                for named in proto.geometry.named_cuts
            ]
            cell.subcells = [_scope_record(s) for s in proto.geometry.subcells]
            cell.subcell = proto.geometry.subcell
            cell.pins = pins
            cell.freeze()
        made[name] = cell
        return cell

    return make(library.top)
