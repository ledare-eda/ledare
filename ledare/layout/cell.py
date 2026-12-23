# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Cells: the shapes of a layout, with their nets, as Python objects.

A `Cell` is built by adding shapes, instances of other cells and pins to it,
and the dummy transistors that its shapes draw beyond its module's devices
(`dummies`), and then frozen; `Cell.proto` and `library` give it as data
(cell.proto).
"""

from __future__ import annotations

from collections.abc import Iterable
from dataclasses import dataclass
from typing import TYPE_CHECKING, Literal, Self

from ledare.circuit import circuit_pb2
from ledare.layout import _core, cell_pb2

# A cell's shapes, instances and pins, each a list of its kind, which the
# cell holds as it held a list: given as it is, live, so that a name for it
# sees what the cell's changes do, and set to a new one by assigning the
# field a list or a tuple, which is read into a new one, or a list of the
# kind, which is shared; each item exactly of the kind and the same object
# whenever it is read. Of a list's operations they have those that the
# layout's code uses: `len`, truth, `in`, `repr`, `==` with a list,
# iteration, live by position, an item or a slice read, set or deleted,
# `append`, `extend`, `+=` and `remove`. One compares as a built-in list
# does, so that a list's subclass on its right is compared as a list, its
# own `__eq__` unasked. A cell isn't pickled or copied shallowly, as nothing
# does either: `copy.deepcopy` copies it whole, and its message (`proto`,
# `library`) carries it.
from ledare.layout._core import CellBase

# A cell placed in another, as instance `name` of the module's netlist: the
# extension's, its name, cell and transform its Rust's, each exactly of its
# type, a str, a `Cell` and a `Transform`; moved by `move`, `orient` and
# `place` until the cell that it is placed in, its `_parent`, is finished.
# It is an object of its own, compared by its identity, copied deeply as
# its fields were (`copy.deepcopy`), its name as its value, and can't be
# subclassed, pickled or copied shallowly.
from ledare.layout._core import Instance as Instance
from ledare.layout._core import Instances as Instances

# A rectangle on a layer, part of a net, and a port of the cell's module on
# a conductor: the extension's types, as `Rect` and `Transform` are
# (geometry.py), frozen values that compare by their layer, rectangle, net
# and strip, or net, layer and rectangle, not by what drew them, their
# `source` and `scope`, which their `repr` leaves out too; `replace` makes
# one with the fields given changed, as `dataclasses.replace` did.
from ledare.layout._core import Pin as Pin
from ledare.layout._core import Pins as Pins
from ledare.layout._core import Shape as Shape
from ledare.layout._core import Shapes as Shapes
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
    `TransistorRow`): its diffusion as placed and its plan, with the joins
    between its groups whose regions it draws without a contact."""

    active: Rect
    groups: tuple[RowGroupRecord, ...]
    symmetric: bool
    images: tuple[RowGroupRecord, ...]
    up: bool
    dummies: int
    butted: bool
    marks: tuple[str, ...]
    uncontacted: tuple[int, ...] = ()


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
class DeviceRectRecord:
    """A strip of a PDK resistor, a top plate of a MIM capacitor or a
    MOSFET's channel that the cell draws, as it records it (cell.proto's
    `DeviceRect`): its device, by its name in the cell's module, "" of a
    dummy finger, and its rectangle in the cell's frame, which a post-layout
    reader gives an extracted card its device by."""

    device: str
    rect: Rect


@dataclass(frozen=True)
class DrawnUnitsRecord:
    """The top plates that a subcell's finished drawing draws of capacitors
    that a plate can't tell apart, as its cell records them (cell.proto's
    `DrawnUnits`): the capacitors, sorted, and how many plates, which its
    placer holds to its part and credits it with."""

    devices: tuple[str, ...]
    count: int


@dataclass(frozen=True)
class FillStripRecord:
    """A frame's strip of a layout of several frames, as its cell records it
    (cell.proto's `FillStrip`): its frame's name, its span across, x0 < x1
    in nm, over the drawn box's full height, and, where its fill is
    mirrored, its axes: left to right about x = `axis_x`, top to bottom
    about y = `twice_axis_y` / 2. None where it isn't mirrored so."""

    frame: str
    x0: int
    x1: int
    axis_x: int | None = None
    twice_axis_y: int | None = None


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
class G13Line:
    """A minimum-width line, a gate's least end cap or a cut's least
    enclosure that has room for the PDK's relaxed figure; its `line`
    keeps the drawing that drew it (`Shape.scope`), so that two drawings'
    findings at one line stay two (the crate `signoff_records`'s
    `record_g13_lines`, signoff/records)."""

    line: Shape
    target_width_nm: int
    drawn_width_nm: int
    explanation: cell_pb2.RelaxedExplanation.ValueType = (
        cell_pb2.RELAXED_EXPLANATION_UNEXPLAINED
    )
    why: str = ""
    kind: cell_pb2.RelaxedKind.ValueType = cell_pb2.RELAXED_WIDTH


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
    status: cell_pb2.EndPadStatus.ValueType
    why: str = ""
    along: str = ""
    scope: str = ""


@dataclass(frozen=True)
class NamedCut:
    """A cut that a via that a statement of single cuts names drew
    (`SingleCutsStatement.at`), with the via's name, as the lowering knew
    it, or, with `head`, a cut of a row's gate head that a statement names
    by its pin (cell.proto's `NamedCut`)."""

    via: str
    cut: Shape
    head: bool = False


@dataclass(frozen=True)
class SizedCut:
    """A cut that the rows drew alone where the size of what it contacts
    sets how many fit, with what holds it, a device and its terminal or a
    tap row (cell.proto's `SizedCut`): carried as the cell holds it, so that
    a cell drawn in a process keeps it."""

    device: str
    terminal: str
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
    no_widening: tuple[RelaxationStatement, ...] = ()
    named_cuts: tuple[NamedCut, ...] = ()
    allow_unrelated_conductors: tuple[AllowUnrelatedStatement, ...] = ()
    instances: tuple[str, ...] = ()
    sized_cuts: tuple[SizedCut, ...] = ()


class Cell(CellBase):
    """A cell under construction, or finished (frozen).

    Its geometry is the extension's (`CellBase`): its name, a str; whether it
    is finished (`frozen`, `freeze`), after which `add`, `place` and `pin`
    refuse; its shapes, instances and pins (`Shapes`, `Instances`, `Pins`);
    and its bounding box (`bbox`). Its records are its own fields, here.
    """

    if TYPE_CHECKING:
        # `CellBase`'s `__new__`, which makes the cell of its class, as the
        # extension's stubs can't say.
        def __new__(cls, name: str) -> Self: ...

    def __init_subclass__(cls, **kwargs: object) -> None:
        # A subclass keeps its state in its `__dict__`, which a deep copy
        # copies (`CellBase.__deepcopy__`); its slots the copy wouldn't.
        if "__slots__" in vars(cls):
            raise TypeError(
                f"{cls.__name__} declares __slots__: a Cell's subclass keeps its "
                "state in its __dict__, which copy.deepcopy copies"
            )
        super().__init_subclass__(**kwargs)

    def __init__(self, name: str) -> None:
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
        self.no_widening: list[RelaxationStatement] = []
        self.no_matched_enclosures: list[NoMatchedEnclosuresStatement] = []
        # The matched groups over whose gates the block allows other nets'
        # conductors, each with its reason (see cell.proto).
        self.allow_unrelated_conductors: list[AllowUnrelatedStatement] = []
        # A subcell's statements of the same metal over part of a matched
        # group, and those of the subcells that it flattened (see
        # cell.proto).
        self.partial_same_metal: list[PartialSameMetalStatement] = []
        # A subcell's own drawing's top plates of the block's capacitors,
        # which its placer credits it with (see cell.proto).
        self.units: list[DrawnUnitsRecord] = []
        # The gaps between the rows held equal, each statement with its gaps
        # as they stand and its reason (see cell.proto).
        self.gaps_alike: list[GapsAlikeStatement] = []
        self.no_end_pads: list[RelaxationStatement] = []
        self.least_rows: list[RelaxationStatement] = []
        # Whether the layout asks for its fill to be mirrored across its drawn
        # box's middle row as well as across its axis (see cell.proto).
        self.top_to_bottom = False
        # Of a layout of several frames, its frames' strips, left to right,
        # which its fill mirrors about their own axes (see cell.proto).
        self.strips: list[FillStripRecord] = []
        # Whether a procedural layout drew it, whose parameters state its
        # single cuts for all its drawings (see cell.proto).
        self.procedural = False
        # Of a subcell's own drawing's cell whose layout is its own image top
        # to bottom, the height about which, twice over, or why its sources
        # give none, or what stands it between two grid points (see cell.proto).
        self.twice_axis_y: int | None = None
        self.axis_unsettled = ""
        self.axis_off_grid = ""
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
        self.sized_cuts: list[SizedCut] = []
        # Each strip and top plate that the cell's drawing draws, with its
        # device (see cell.proto).
        self.passives: list[DeviceRectRecord] = []
        # Each channel of a MOSFET's finger that the cell's drawing draws,
        # with its device, "" of a dummy's (see cell.proto).
        self.fingers: list[DeviceRectRecord] = []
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

    @staticmethod
    def from_gds(name: str, gds: bytes, pins: Iterable[Pin]) -> Cell:
        """A finished cell drawn elsewhere: cell `name` of a GDS file, with
        its ports' pins as given."""
        cell = Cell(name)
        cell.external = (gds, name)
        cell.pins = list(pins)
        cell.freeze()
        return cell

    def dummy(self, device: circuit_pb2.Device) -> None:
        """Reports `device`, a MOSFET that the cell's shapes draw and its
        module's netlist doesn't have: dummies (see cell.proto)."""
        self._check_open()
        if device.WhichOneof("kind") != "mosfet":
            raise CellError(f"dummy {device.name} of {self.name} is not a MOSFET")
        copy = circuit_pb2.Device()
        copy.CopyFrom(device)
        self.dummies.append(copy)

    def placements(self) -> dict[str, Transform]:
        """Where each cell placed in this one, at every level, stands in it,
        by its path as `walk` names it, "" for this cell itself."""
        found = {"": Transform()}

        def placed(inside: Cell, path: str, transform: Transform) -> None:
            for instance in inside.instances:
                at = f"{path}/{instance.name}" if path else instance.name
                found[at] = instance.transform.then(transform)
                placed(instance.cell, at, found[at])

        placed(self, "", Transform())
        return found

    def proto(self) -> cell_pb2.Cell:
        """The cell as data, without the cells it places: its drawing written
        by the extension and its records' bytes (`_records`) after it
        (`CellBase._proto_bytes`), parsed."""
        return cell_pb2.Cell.FromString(self._proto_bytes())

    def library(self, pdk: str) -> cell_pb2.Library:
        """This cell and every cell below it, as data (`CellBase.cells`,
        `CellBase._library_bytes`), parsed."""
        return cell_pb2.Library.FromString(self._library_bytes(pdk))

    def _records(self) -> bytes:
        """The cell's records, `Geometry`'s fields after its drawing
        (cell.proto), as protobuf writes them deterministically, which the
        extension appends to the drawing that it writes: deterministic
        writing puts a message's fields in their numbers' order, and every
        record is numbered after every drawn field
        (`test_the_drawing_is_numbered_before_the_records`)."""
        geometry = cell_pb2.Geometry()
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
        for drawn in self.units:
            geometry.units.add(devices=drawn.devices, count=drawn.count)
        geometry.gaps_alike.extend(_gaps_alike_proto(held) for held in self.gaps_alike)
        geometry.no_widening.extend(_relaxation_proto(s) for s in self.no_widening)
        geometry.no_end_pads.extend(_relaxation_proto(s) for s in self.no_end_pads)
        geometry.least_rows.extend(_relaxation_proto(s) for s in self.least_rows)
        geometry.top_to_bottom = self.top_to_bottom
        geometry.strips.extend(_strip_proto(strip) for strip in self.strips)
        geometry.procedural = self.procedural
        if self.twice_axis_y is not None:
            geometry.twice_axis_y = self.twice_axis_y
        geometry.axis_unsettled = self.axis_unsettled
        geometry.axis_off_grid = self.axis_off_grid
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
                explanation=finding.explanation,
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
                status=outcome.status,
                why=outcome.why,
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
                head=named.head,
            )
        geometry.sized_cuts.extend(_sized_proto(s) for s in self.sized_cuts)
        for unit in self.passives:
            geometry.passives.add(device=unit.device, rect=unit.rect.proto())
        for unit in self.fingers:
            geometry.fingers.add(device=unit.device, rect=unit.rect.proto())
        geometry.subcells.extend(_scope_proto(scope) for scope in self.subcells)
        geometry.subcell = self.subcell
        return geometry.SerializeToString(deterministic=True)

    def _read_records(self, geometry: cell_pb2.Geometry) -> None:
        """The cell's records read from `geometry`, its message's, as the
        library that holds it was parsed: `Geometry`'s fields after its
        drawing (cell.proto), as `from_library` reads a cell drawn here: its
        dummies, then the statements and the rows' records, which the
        extension calls once it has made the cell's drawing."""
        for device in geometry.dummies:
            self.dummy(device)
        self.turned = [
            TurnedDeviceRecord(
                t.device,
                t.rotation,
                t.mirror,
                tuple(Rect.of(plate) for plate in t.plates),
            )
            for t in geometry.turned
        ]
        self.single_cuts = [
            SingleCutsStatement(tuple(stated.nets), stated.why, tuple(stated.at))
            for stated in geometry.single_cuts
        ]
        self.no_matched_enclosures = [
            NoMatchedEnclosuresStatement(tuple(s.devices), s.why)
            for s in geometry.no_matched_enclosures
        ]
        self.allow_unrelated_conductors = [
            AllowUnrelatedStatement(tuple(s.members), s.why)
            for s in geometry.allow_unrelated_conductors
        ]
        self.partial_same_metal = [
            PartialSameMetalStatement(
                tuple(s.members),
                s.scope,
                tuple(tuple(g.members) for g in s.eligible),
            )
            for s in geometry.partial_same_metal
        ]
        self.units = [
            DrawnUnitsRecord(tuple(u.devices), u.count) for u in geometry.units
        ]
        self.gaps_alike = [_gaps_alike_record(s) for s in geometry.gaps_alike]
        self.no_widening = [_relaxation_record(s) for s in geometry.no_widening]
        self.no_end_pads = [_relaxation_record(s) for s in geometry.no_end_pads]
        self.least_rows = [_relaxation_record(s) for s in geometry.least_rows]
        self.top_to_bottom = geometry.top_to_bottom
        self.strips = [_strip_record(strip) for strip in geometry.strips]
        self.procedural = geometry.procedural
        self.twice_axis_y = (
            geometry.twice_axis_y if geometry.HasField("twice_axis_y") else None
        )
        self.axis_unsettled = geometry.axis_unsettled
        self.axis_off_grid = geometry.axis_off_grid
        self.abutting = _abutting(self.name, geometry.abutting)
        self.g13_lines = [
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
                f.explanation,
                f.why,
                f.kind,
            )
            for f in geometry.g13_lines
        ]
        self.guard_rings = [_ring_record(r) for r in geometry.guard_rings]
        self.tap_rows = [_tap_row_record(r) for r in geometry.tap_rows]
        self.transistor_rows = [
            _transistor_row_record(r) for r in geometry.transistor_rows
        ]
        self.g13_outcomes = [
            G13Outcome(Shape(o.line.layer, Rect.of(o.line.rect), o.line.net), o.reason)
            for o in geometry.g13_outcomes
        ]
        self.end_pad_outcomes = [
            EndPadOutcome(
                Shape(o.cut.layer, Rect.of(o.cut.rect), o.cut.net),
                o.metal,
                o.status,
                o.why,
                o.along,
                o.scope,
            )
            for o in geometry.end_pad_outcomes
        ]
        self.named_cuts = [
            NamedCut(
                named.via,
                Shape(named.cut.layer, Rect.of(named.cut.rect), named.cut.net),
                named.head,
            )
            for named in geometry.named_cuts
        ]
        self.sized_cuts = [_sized_record(s) for s in geometry.sized_cuts]
        self.passives = [
            DeviceRectRecord(u.device, Rect.of(u.rect)) for u in geometry.passives
        ]
        self.fingers = [
            DeviceRectRecord(u.device, Rect.of(u.rect)) for u in geometry.fingers
        ]
        self.subcells = [_scope_record(s) for s in geometry.subcells]
        self.subcell = geometry.subcell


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
        uncontacted=placed.uncontacted,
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
        tuple(placed.uncontacted),
    )


def _relaxation_proto(stated: RelaxationStatement) -> cell_pb2.RelaxationStatement:
    return cell_pb2.RelaxationStatement(
        nets=stated.nets, layers=stated.layers, why=stated.why, at=stated.at
    )


def _relaxation_record(stated: cell_pb2.RelaxationStatement) -> RelaxationStatement:
    return RelaxationStatement(
        tuple(stated.nets), tuple(stated.layers), stated.why, tuple(stated.at)
    )


def _strip_proto(strip: FillStripRecord) -> cell_pb2.FillStrip:
    found = cell_pb2.FillStrip(frame=strip.frame, x0=strip.x0, x1=strip.x1)
    if strip.axis_x is not None:
        found.axis_x = strip.axis_x
    if strip.twice_axis_y is not None:
        found.twice_axis_y = strip.twice_axis_y
    return found


def _strip_record(strip: cell_pb2.FillStrip) -> FillStripRecord:
    return FillStripRecord(
        strip.frame,
        strip.x0,
        strip.x1,
        strip.axis_x if strip.HasField("axis_x") else None,
        strip.twice_axis_y if strip.HasField("twice_axis_y") else None,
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
        head=named.head,
    )


def _named_record(named: cell_pb2.NamedCut) -> NamedCut:
    return NamedCut(
        named.via,
        Shape(named.cut.layer, Rect.of(named.cut.rect), named.cut.net),
        named.head,
    )


def _sized_proto(sized: SizedCut) -> cell_pb2.SizedCut:
    return cell_pb2.SizedCut(
        device=sized.device,
        terminal=sized.terminal,
        cut=cell_pb2.Shape(
            layer=sized.cut.layer, net=sized.cut.net, rect=sized.cut.rect.proto()
        ),
    )


def _sized_record(sized: cell_pb2.SizedCut) -> SizedCut:
    return SizedCut(
        sized.device,
        sized.terminal,
        Shape(sized.cut.layer, Rect.of(sized.cut.rect), sized.cut.net),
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
        no_widening=[_relaxation_proto(s) for s in scope.no_widening],
        named_cuts=[_named_proto(n) for n in scope.named_cuts],
        allow_unrelated_conductors=[
            cell_pb2.AllowUnrelatedConductors(members=s.members, why=s.why)
            for s in scope.allow_unrelated_conductors
        ],
        instances=scope.instances,
        sized_cuts=[_sized_proto(s) for s in scope.sized_cuts],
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
        tuple(_relaxation_record(s) for s in scope.no_widening),
        tuple(_named_record(n) for n in scope.named_cuts),
        tuple(
            AllowUnrelatedStatement(tuple(s.members), s.why)
            for s in scope.allow_unrelated_conductors
        ),
        tuple(scope.instances),
        tuple(_sized_record(s) for s in scope.sized_cuts),
    )


def from_library(library: cell_pb2.Library) -> Cell:
    """The top cell of `library`, with the cells it places, as Python
    objects, each made once, of its message, as the extension reads it
    (`_core.cells_from_library`): each cell by `Cell`, its drawing by the
    extension, its records by `Cell._read_records` of its geometry as the
    library holds it."""
    return _core.cells_from_library(library)
