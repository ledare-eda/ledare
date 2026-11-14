"""Native row placement for authored routing: the rows placed, none of them routed.

The rows are rows of transistors (`row`), of taps (`tap`), of resistors
(`resistors`) and of a capacitor (`capacitors`), from the top down. A
resistor row and a capacitor row are passive rows: one drawing, of
matched resistors (`passives.resistors`) or of a MIM capacitor
(`passives.capacitor`), centred on the axis, which stacks among the other
rows by the rules between their shapes and its drawing's clearance
(rows/stacking.rs's `native_offsets`); its terminals, and a resistor row's tap's
rail, are named contacts as a row's are.

Rows so placed are one frame (`place`). Several frames (`frame`) stand
side by side (`place_frames`), each placed as one is, aligned at their top
rows' tops, their bottom rows' bottoms or the middles of a named row's
rail in each, each as near the frames before it as the rules between
their shapes allow, but at least the gap stated from the one before:
pinned, or at least a value, which a lowering widens.

The placement is the rows' crate's (rows/native.rs), on messages
(placement.proto): `request` writes the declarations, the circuit, the
statements and the rules into a `PlaceRequest`, `placed` sends it through
the extension (`_placement.place`) and reads its `PlaceResult` into a
`NativeRows`, which keeps the declarations that it was given and the
`Placed` message that it was read from, or raises the error that it
names, the rows' problems rendered by `DeclarationError`. `place` and
`place_frames` do both, of the schematic's devices given by name.
"""

from __future__ import annotations

from collections.abc import Collection, Mapping, Sequence
from dataclasses import dataclass, field, replace
from types import MappingProxyType
from typing import Literal

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import cell_pb2
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.devices import mos
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.rows import (
    _placement,
    building,
    placed_pb2,
    placement_pb2,
    planning,
)
from ic.ledare.layout.rows.declarations import (
    DeclarationError,
    Problem,
    RowsError,
    Taps,
    Transistors,
    crate,
)
from ic.ledare.layout.rows.facing import Edges
from ic.ledare.layout.rows.facing import Facing as Facing
from ic.ledare.layout.rows.placed import (
    Align,
    Apart,
    AtLeast,
    Gap,
    Reach,
    Stepped,
    StepReach,
)
from ic.ledare.layout.rows.placed import adjacent as _adjacent
from ic.ledare.layout.rows.placed import aligned as _aligned
from ic.ledare.layout.rows.placed import at_least as at_least
from ic.ledare.layout.rows.placed import auto as auto
from ic.ledare.layout.rows.placed import free as _free
from ic.ledare.layout.taps.taps import Furthest
from ic.ledare.layout.tech import Tech


@dataclass(frozen=True)
class Resistors:
    """A row of the schematic's PDK resistors, as the item `resistors`
    writes it: ``left``, the whole row or the left half of a mirrored one,
    and ``right``, a mirrored row's right half, as many as ``left`` (None
    if the row isn't mirrored), each resistor named once; and ``flipped``,
    the resistors drawn with terminal b at the top rather than a. They are
    drawn as matched resistors are (`passives.resistors`): of one size,
    side by side at the descriptor's strip space, upright, each multiplier
    a strip, merging each marker where its layer's minimum space requires
    it, with a substrate tap below them whose "m1" rail is their body
    terminal. The resistors at a mirrored row's mirrored places are mirror
    images, of as many strips each; which way round each is turned, the
    schematic's nets decide, which `Layout.place_rows` checks against its
    pairs. A row that isn't one is a RowsError."""

    left: tuple[str, ...]
    right: tuple[str, ...] | None
    name: str
    flipped: tuple[str, ...] = ()

    def __post_init__(self) -> None:
        crate.check_resistors(self)

    @property
    def names(self) -> tuple[str, ...]:
        """The resistors, left to right."""
        return self.left + (self.right or ())

    def images(self) -> dict[str, str]:
        """Each resistor of a mirrored row and its mirror image."""
        return dict(crate.resistor_images(self))

    def __repr__(self) -> str:
        return crate.resistors_code(self)


def resistors(names: str, *, name: str, flipped: Collection[str] = ()) -> Resistors:
    """A row of the schematic's resistors for `Layout.place_rows`, as an
    item among its rows: ``names``, left to right, separated by spaces,
    with ``|``, the axis, between the halves of a mirrored row, which name
    as many each, the resistors at mirrored places mirror images; each
    resistor named once. ``flipped`` names those drawn with terminal b at
    the top: resistors("R1 | R2", name="loads"), resistors("R0 R1 R2",
    name="chain", flipped=("R1",)). A row string that isn't one, a name
    twice, and a flipped name that isn't the row's, are a RowsError."""
    left, right = crate.resistors(names, name, flipped)
    return Resistors(
        tuple(left), None if right is None else tuple(right), name, tuple(flipped)
    )


@dataclass(frozen=True)
class Capacitors:
    """A row of one of the schematic's MIM capacitors, as the item
    `capacitors` writes it: ``names``, the capacitor, one; and
    ``contacts``, the side ("left" or "right") of its top plates on which
    its bottom plate's cuts stand, terminal b. It is drawn as
    `Layout.capacitor` draws one (`passives.capacitor`): each multiplier a
    top plate, side by side, on one bottom plate, both terminals on the
    metal above the bottom plate, a over the top plates and b over the
    cuts. A row that isn't one is a RowsError."""

    names: tuple[str, ...]
    name: str
    contacts: Literal["left", "right"]

    def __post_init__(self) -> None:
        crate.check_capacitors(self)

    def images(self) -> dict[str, str]:
        """None: a row of one capacitor has no axis."""
        return {}

    def __repr__(self) -> str:
        return crate.capacitors_code(self)


def capacitors(
    names: str, *, name: str, contacts: Literal["left", "right"]
) -> Capacitors:
    """A row of one of the schematic's MIM capacitors for
    `Layout.place_rows`, as an item among its rows: ``names``, the
    capacitor; ``contacts``, the side of its top plates on which its bottom
    plate's cuts, terminal b, stand, "left" or "right", which a row states
    as a row of transistors states ``sd``: capacitors("CC", name="cc",
    contacts="left"). A row of no capacitor or of several, an axis, and
    contacts that are neither side, are a RowsError."""
    words = crate.capacitors(names, name, contacts)
    return Capacitors(tuple(words), name, contacts)


# A native row's declaration: transistors, taps, resistors or a capacitor.
Native = Transistors | Taps | Resistors | Capacitors

# A passive row's declaration, which native placement draws as one drawing
# (`passives.Drawing`) and stacks among the rows.
PassiveRow = Resistors | Capacitors


@dataclass(frozen=True)
class NativeContact:
    """A named landing on actual M1, with its supporting metal rectangle.

    ``shape`` is a fixed-x window for a transistor contact, the whole rail
    for a tap, and a passive device's terminal's metal for a terminal (a
    resistor's head, or a capacitor's metal above its bottom plate, over
    its top plates or over its bottom plate's cuts). ``kind`` distinguishes
    gates, source/drain contacts, rails and terminals; ``up`` is the native
    escape direction (None for a horizontal tap rail, and for a terminal,
    which nothing escapes). A ``matched`` contact's metal is a matched
    device's strap, head or terminal, where the PDK holds a matched
    device's cuts (`mos.Terminal.matched`), whose first via above it the
    lowering encloses by the PDK's figure (`Tech.matched_enclosure`).
    """

    name: str
    shape: Shape
    region: Rect
    kind: Literal["gate", "sd", "rail", "terminal"]
    up: bool | None
    matched: bool = False

    @property
    def obstacle(self) -> str:
        """The name of this contact's supporting rectangle in NativeRows.objects."""
        return "native." + self.name


@dataclass(frozen=True)
class TapDistance:
    """A row's checked tap distance at its actual placement: its furthest
    point and distance (nm), the PDK's limit (nm), and the tap rows measured
    together, even where one suffices to hold it alone.
    Kept from `check_distances`, rather than solved again for a description.
    A whole frame's translation moves the point and preserves the distance
    and limit; changed gaps need a new placement's check."""

    furthest: Furthest
    limit: int
    taps: tuple[str, ...]

    def moved(self, dx: int, dy: int) -> TapDistance:
        return replace(
            self,
            furthest=replace(
                self.furthest, x=self.furthest.x + dx, y=self.furthest.y + dy
            ),
        )

    def describe(self) -> str:
        far = self.furthest
        rows = "tap row" if len(self.taps) == 1 else "tap rows"
        return (
            f"furthest point ({far.x / 1000:g}, {far.y / 1000:g}) um, "
            f"tap distance {far.distance / 1000:.3f} um, "
            f"limit {self.limit / 1000:g} um, held by {rows} " + " and ".join(self.taps)
        )


@dataclass(frozen=True)
class NativeRow:
    """One placed declaration, with contacts ordered physically left to right.

    ``active`` is a transistor row's diffusion, a tap row's tap, and a
    passive row's conductors and cuts, its bound (``obstacle``).
    ``nets`` are the row's own: its devices' terminals and bulks, or its
    tap's net, whose metal may cross a row kept clear (`Cleared`).
    ``offset`` is how far up the row was moved from its own coordinates,
    which every shape, contact and bound of the row moves with. A passive
    row's contacts are its devices' terminals a and b (``terminal``); a
    resistor row's ``rail`` is its tap's, their body terminal, and a
    capacitor row has none. ``frame`` names the frame that the row is in,
    where several stand side by side (`place_frames`), else "".
    ``clearance`` is a passive row's drawing's clearance
    (`passives.Drawing.clearance`), which other rows' shapes keep from its
    envelope; 0 for other rows. ``metal`` names the row's boxes of one net's
    "m1" among NativeRows.objects, each with its net. ``plan`` is a
    transistor row's as planned, which `building.build_mos` draws, and which
    a cell records for the source's distance to its taps' check to draw
    again; None for other rows.
    """

    declaration: Native
    active: Rect
    envelope: Rect
    contacts: tuple[NativeContact, ...]
    rail: NativeContact | None
    nets: frozenset[str] = frozenset()
    offset: int = 0
    frame: str = ""
    clearance: int = 0
    tap_distance: TapDistance | None = None
    metal: tuple[tuple[str, str], ...] = ()
    # Not compared: a plan is mutable, and the row is its placement.
    plan: planning.MosRow | None = field(default=None, compare=False)

    @property
    def name(self) -> str:
        """The row's name, its declaration's."""
        return self.declaration.name

    @property
    def obstacle(self) -> str:
        """The name of this row's active-region bound in NativeRows.objects."""
        return "row." + self.declaration.name

    def sources(self, net: str, *, kind: Literal["gate", "sd"]) -> tuple[str, ...]:
        """Binding names for a routing bundle, in physical left-to-right order."""
        return tuple(
            c.name for c in self.contacts if c.shape.net == net and c.kind == kind
        )

    def terminal(self, device: str, terminal: str) -> NativeContact | None:
        """Terminal ``terminal`` ("a" or "b") of passive device ``device``
        of a passive row; None if the row has none such."""
        name = f"{self.declaration.name}.{device}.{terminal}"
        return next(
            (c for c in self.contacts if c.kind == "terminal" and c.name == name),
            None,
        )


@dataclass(frozen=True)
class Frame:
    """A frame of `Layout.place_frames`, as the item `frame` writes it:
    ``rows``, named rows of transistors, taps, resistors or a capacitor
    from the top down, placed as `Layout.place_rows` places rows, about an
    axis of their own, with ``gaps`` between them as `place_rows` takes
    them; and its ``name``, which the frames' gaps and errors name it by."""

    name: str
    rows: tuple[Native, ...]
    gaps: tuple[Gap, ...] = ()

    def __post_init__(self) -> None:
        crate.check_frame(self.name, len(self.rows))

    def __repr__(self) -> str:
        rows = ", ".join(repr(r) for r in self.rows)
        gaps = f", gaps={list(self.gaps)!r}" if self.gaps else ""
        return f"frame({self.name!r}, {rows}{gaps})"


def frame(name: str, *rows: Native, gaps: Sequence[Gap] = ()) -> Frame:
    """A frame for `Layout.place_frames`: ``rows`` from the top down, as
    `Layout.place_rows` takes them, with ``gaps`` between them as it takes
    them (omitted, every gap ``auto``): frame("core", tap("vdd",
    name="top"), row("M1 | M2", name="pair", sd="down"), tap("vss",
    name="ground")). A name that isn't a word, and no rows, are a
    RowsError."""
    return Frame(name, tuple(rows), tuple(gaps))


@dataclass(frozen=True)
class NativeFrame:
    """A frame as `place_frames` placed it beside the others: its name, its
    rows' names from the top down, and how far right it was moved from its
    own coordinates, whose axis is at x = 0 (``offset``), which every one
    of its rows' shapes, contacts and bounds moved with; its ``envelope``,
    the box of its rows' envelopes, between which the gaps between frames
    are measured; and its ``extent``, the box of every shape that it draws,
    its implants and wells among them, which are its ``shapes``."""

    name: str
    rows: tuple[str, ...]
    offset: int
    envelope: Rect
    extent: Rect
    shapes: tuple[Shape, ...] = field(default=(), repr=False)


@dataclass(frozen=True)
class NativeRing:
    """A guard ring as placed (`declarations.ring`): its `name`, its tap
    rows' `net` and `kind` ("ptap" or "ntap"), its top and bottom tap rows'
    names (`taps`), the rows between them, which it surrounds (`rows`), its
    columns' taps, left and right (`columns`), and their shapes, which no
    row owns (`shapes`); and the ring that it surrounds, of the other
    region's taps, if any (`around`, `Taps.around`), whose rows are among
    its `rows`."""

    name: str
    net: str
    kind: str
    taps: tuple[str, str]
    rows: tuple[str, ...]
    columns: tuple[Rect, Rect]
    shapes: tuple[Shape, ...]
    around: str = ""

    def moved(self, dx: int, dy: int) -> NativeRing:
        return replace(
            self,
            columns=(self.columns[0].moved(dx, dy), self.columns[1].moved(dx, dy)),
            shapes=tuple(
                Shape(s.layer, s.rect.moved(dx, dy), s.net) for s in self.shapes
            ),
        )


@dataclass(frozen=True)
class NativeRows:
    """Native geometry and named bindings, with no inter-row routing or port pins.

    ``rows`` follows declaration order, top to bottom. ``pins`` binds routing
    sources to real native metal; these are not module-port exports. ``objects``
    supplies active regions, tap rails, individual contact supports and per-net
    M1 bounding boxes for explicitly authored spatial orders. ``object_layers``
    gives a row's active region the row's own layers (its diffusion, poly,
    contacts and metal), which an order keeps other shapes from by their
    layers' rules; the other objects stand for every layer.

    What moves with each row, for a lowering that asks how far apart the
    rows would have to be (see ic/ledare/docs/routing.md, "When
    constraints contradict"): ``anchors`` names the row of each pin and
    object, and ``owners`` that of each of the rows' shapes (not the
    implants and wells, which span rows); ``reaches`` are the latch-up
    distances, which keep rows within reach of their taps, as every other
    rule between rows keeps them apart, measured with every gap at its
    least, and of a row whose limit steps as the rows move apart what every
    step holds; ``stepped`` are those rows' steps, each a choice of the
    solve's (decisions/rows.md, "As a lowering spreads the rows, ...").
    ``stated`` are the gaps as the
    layout stated them, top to bottom, and ``free`` says which of them a
    lowering may widen (``AtLeast``); ``rail_widths`` is the compatibility
    input, by name, kept for placing legacy declarations again. New
    declarations carry their rail heights in `Taps.rail_width`.
    ``fingers`` are each transistor's fingers drawn, ``strips`` each
    resistor's strips (its multiplier) and ``plates`` each capacitor's top
    plates (its multiplier). ``object_spaces`` gives a capacitor row's
    bound the space that other shapes on its bottom plate's layer keep from
    it, its drawing's clearance (the capacitor rules' ``space_nm``), which
    is no rule between layers: an order keeps it as it keeps the rules'
    (see `lowered.lower`). It also gives the no-straddle layers zero
    space: their projections allow abutment, and the proof checks that
    their shapes are disjoint from, or enclose, every top plate.

    Where several frames stand side by side (`place_frames`), ``frames``
    are they, left to right, and ``rows`` theirs, frame by frame, each
    frame's from the top down; ``stated`` are each frame's gaps in turn,
    between its rows (``adjacent`` gives each gap's rows), ``frame_gaps``
    the gaps between the frames as the layout stated them, left to right,
    pinned (nm) or at least a value (``AtLeast``), and ``frames_free``
    says which of them a lowering may widen; ``align`` is where they are
    aligned, and ``aligned`` each frame's row that the alignment holds.
    Where one frame is placed (`place`), ``frames`` and ``frame_gaps`` are
    empty and ``align`` None. ``least`` is, for each gap that ``stated``
    counts, in their order, how far above the lower row's offset the upper
    row's stands at least, as placement places them with no gap stated:
    the rules between the rows' own shapes and the wells' spaces
    (rows/stacking.rs's `least_apart`), which a lowering's discovery reads
    (decisions/authored_routing.md, "The lowering's input, the IR and the
    statements, ..."). ``edges`` gives each implant's, well's and guard
    ring's tap's bottom and top, which no row owns, by the row that sets it
    and how far above the row's offset it stands (stacking.rs's `edged`,
    native.rs's ring edges), which `facing` reads. ``placed`` is the result's
    message that the rows were read from (`placed`), whose ``rows`` are the
    lowering's (rows/placed.proto), None for rows made otherwise. A row is
    found by its declaration's name (`row`).
    """

    rows: tuple[NativeRow, ...]
    shapes: tuple[Shape, ...]
    fingers: Mapping[str, int]
    dummies: tuple[circuit_pb2.Mosfet, ...]
    pins: Mapping[str, Shape]
    objects: Mapping[str, Rect]
    description: str
    object_layers: Mapping[str, tuple[str, ...]]
    anchors: Mapping[str, str] = MappingProxyType({})
    owners: Mapping[Shape, str] = MappingProxyType({})
    reaches: tuple[Reach, ...] = ()
    stated: tuple[Gap, ...] = ()
    rail_widths: Mapping[str, int] = MappingProxyType({})
    strips: Mapping[str, int] = MappingProxyType({})
    plates: Mapping[str, int] = MappingProxyType({})
    object_spaces: Mapping[str, Mapping[str, int]] = MappingProxyType({})
    frames: tuple[NativeFrame, ...] = ()
    frame_gaps: tuple[Gap, ...] = ()
    align: Align | None = None
    rings: tuple[NativeRing, ...] = ()
    least: tuple[int, ...] = ()
    edges: Mapping[Shape, Edges] = MappingProxyType({})
    stepped: tuple[Stepped, ...] = ()
    # The message that the rows were read from, None for rows made
    # otherwise: its lowering's rows are rows/placed.proto's.
    placed: placement_pb2.Placed | None = field(default=None, compare=False, repr=False)

    @property
    def matched(self) -> frozenset[str]:
        """The pins whose metal is a matched device's strap, head or
        terminal (`NativeContact.matched`)."""
        return frozenset(c.name for r in self.rows for c in r.contacts if c.matched)

    @property
    def free(self) -> tuple[bool, ...]:
        """Which gaps, top to bottom, a lowering may widen."""
        return _free(self.stated)

    @property
    def frames_free(self) -> tuple[bool, ...]:
        """Which gaps between the frames, left to right, a lowering may
        widen."""
        return _free(self.frame_gaps)

    @property
    def any_free(self) -> bool:
        """Whether a lowering may widen any gap: between rows or between
        frames."""
        return any(self.free) or any(self.frames_free)

    @property
    def aligned(self) -> tuple[int, ...]:
        """Each frame's row that the alignment holds where it stands, by its
        index in ``rows``, left to right: its top row for frames aligned at
        their tops, its bottom row for those aligned at their bottoms, else
        the row of it that ``align`` names. Empty where one frame is
        placed."""
        return _aligned(
            [f.name for f in self.frames],
            [r.frame for r in self.rows],
            [r.declaration.name for r in self.rows],
            self.align,
        )

    @property
    def adjacent(self) -> tuple[tuple[int, int], ...]:
        """The rows of each gap of ``stated``, the one above and the one
        below it, by their index in ``rows``: each two neighbours of one
        frame, top to bottom, frame by frame."""
        return _adjacent([r.frame for r in self.rows])

    def row(self, declaration: Native | str) -> NativeRow:
        """The row of ``declaration``, or of that name: a row is found by
        its name, which is unique among the rows."""
        name = declaration if isinstance(declaration, str) else declaration.name
        for row in self.rows:
            if row.declaration.name == name:
                return row
        raise RowsError(f"row {name!r} does not belong to this placement")

    @property
    def bbox(self) -> Rect:
        return Rect.bounding(s.rect for s in self.shapes)


def own_nets(
    rows: Sequence[Transistors | Taps], devices: Mapping[str, circuit_pb2.Mosfet]
) -> set[str]:
    """The nets of `rows`, whose metal may cross them where they are kept
    clear (`Cleared`): their devices' terminals and bulks (of `devices`),
    and their tap rows' nets (rows/native.rs's `own_nets`)."""
    return set(_REQUESTS.own_nets(rows, devices))


def tap_width(tech: Tech, declaration: Taps) -> int:
    """The least width that a tap row of `declaration` is drawn at across
    its length, 0 for what its contacts need: its own (`Taps.width`), and,
    of a ring around a ring, at least the PDK's width for a second ring
    (`LayoutRules.second_ring`, GF180MCU's IO.2 and IO.4), which its
    columns take too (rows/native.rs's `tap_width`)."""
    return building.rules(tech).tap_width(declaration.width, bool(declaration.around))


# Python's classes of the declarations, of which the extension writes a
# request's.
_REQUESTS = _placement.Requests(
    Taps, Transistors, Resistors, Capacitors, Frame, AtLeast
)


def request(
    tech: Tech,
    circuit: circuit_pb2.Module,
    *,
    rows: Sequence[object] | None = None,
    frames: Sequence[object] | None = None,
    gaps: Sequence[object] = (),
    align: object = None,
    rail_widths: Mapping[str, object] | None = None,
    matched: Collection[str] = (),
    current: Sequence[Collection[str]] = (),
    single: Collection[str] = (),
    at: Sequence[Sequence[int]] | None = None,
    apart: Sequence[int] | None = None,
) -> placement_pb2.PlaceRequest:
    """The request that places ``rows`` as `place_rows` places them, with
    ``gaps`` between them, or else ``frames`` side by side as
    `place_frames` places them, with ``gaps`` between them and aligned as
    ``align`` says: each declaration as given, ``circuit`` the module whose
    devices they draw, ``tech``'s rules with the rows' figures that it
    keeps at the least, the devices of ``matched``, the groups of
    ``current`` and the nets of ``single`` (as `place` takes them), and the
    legacy ``rail_widths``. Placed again at the gaps that a lowering found,
    ``at`` are each frame's gaps between its rows, ``rows``' one frame's
    too, and ``apart`` the gaps between the frames (`Again`)."""
    found = placement_pb2.PlaceRequest.FromString(
        _REQUESTS.request(rows, frames, list(gaps), align, rail_widths or {})
    )
    found.rules.CopyFrom(tech.pdk.descriptor)
    found.least_rows.extend(sorted(tech.least_rows))
    found.circuit.CopyFrom(circuit)
    found.matched.extend(sorted(matched))
    for members in current:
        found.current.add(members=sorted(members))
    found.single.extend(sorted(single))
    if at is not None:
        found.again.at.SetInParent()
        for frame_gaps in at:
            found.again.at.frames.add(nm=list(frame_gaps))
    if apart is not None:
        found.again.apart.SetInParent()
        found.again.apart.nm.extend(apart)
    return found


def placed(
    found: placement_pb2.PlaceRequest,
    *,
    rows: Sequence[Native] | None = None,
    frames: Sequence[Frame] | None = None,
    mosfets: Mapping[str, circuit_pb2.Mosfet],
    rail_widths: Mapping[str, int] | None = None,
) -> NativeRows:
    """The rows that request ``found`` places, its declarations ``rows``,
    `place_rows`'s, or ``frames``', `place_frames`'s, as given, of which
    the rows keep theirs; ``mosfets`` the schematic's, of which their plans
    keep the groups' devices'; ``rail_widths`` the legacy mapping as given.
    Where they can't be placed, the error that the result names: the rows'
    problems as `DeclarationError` renders them with their rows, a
    `RowsError`, or Python's own."""
    result = placement_pb2.PlaceResult.FromString(
        _placement.place(found.SerializeToString())
    )
    if result.HasField("problems"):
        raise _error(result.problems, rows, frames)
    declared: dict[str, Native] = {}
    for row in rows if rows is not None else [r for f in frames or () for r in f.rows]:
        declared.setdefault(row.name, row)
    return _view(result.placed, declared, mosfets, rail_widths or {})


# The class of each failure's error that the result names.
_RAISED: dict[int, type[Exception]] = {
    placement_pb2.Failure.ROWS: RowsError,
    placement_pb2.Failure.VALUE: ValueError,
    placement_pb2.Failure.KEY: KeyError,
    placement_pb2.Failure.INDEX: IndexError,
    placement_pb2.Failure.ASSERTION: AssertionError,
    placement_pb2.Failure.OVERFLOW: OverflowError,
    placement_pb2.Failure.RUNTIME: RuntimeError,
    placement_pb2.Failure.ZERO_DIVISION: ZeroDivisionError,
    placement_pb2.Failure.STOP_ITERATION: StopIteration,
    placement_pb2.Failure.DECLARATION: DeclarationError,
}


def _error(
    problems: placement_pb2.Problems,
    rows: Sequence[Native] | None,
    frames: Sequence[Frame] | None,
) -> Exception:
    """The error of ``problems``: the rows' problems of a frame's rows, as
    `DeclarationError.invalid_native` renders them with the rows as
    given, or the failure's error with its words (none for an assertion
    or a `StopIteration` of none)."""
    if problems.problems:
        own: list[Native] = (
            list(rows)
            if rows is not None
            else list((frames or ())[problems.index].rows)
        )
        cells = [r for r in own if isinstance(r, (Taps, Transistors))]
        return DeclarationError.invalid_native(
            own,
            cells,
            [Problem(p.path, p.wrong, p.valid) for p in problems.problems],
            problems.frame,
            problems.index,
        )
    failure = problems.failure
    raised = _RAISED[failure.kind]
    words = failure.words
    if raised in (AssertionError, StopIteration) and not words:
        return raised()
    return raised(words)


def _rect(r: cell_pb2.Rect) -> Rect:
    return Rect(r.x0, r.y0, r.x1, r.y1)


def _shape(s: cell_pb2.Shape) -> Shape:
    return Shape(s.layer, _rect(s.rect), s.net)


def _gap(g: placed_pb2.Gap) -> Gap:
    return AtLeast(g.at_least) if g.WhichOneof("gap") == "at_least" else g.nm


def _view(
    found: placement_pb2.Placed,
    declared: Mapping[str, Native],
    mosfets: Mapping[str, circuit_pb2.Mosfet],
    rail_widths: Mapping[str, int],
) -> NativeRows:
    """The rows that ``found`` holds, each with its declaration of
    ``declared``, by its name, and its plan's groups with the devices'
    MOSFETs of ``mosfets``; ``rail_widths`` as given."""
    rows = found.rows
    shapes = tuple(_shape(s) for s in rows.shapes)
    pins = {p.name: _shape(p.shape) for p in rows.pins}

    def contact(c: placed_pb2.Contact) -> NativeContact:
        # A contact's shape is its pin's, as the placement gave both.
        return NativeContact(
            c.name,
            pins[c.name],
            _rect(c.region),
            _KINDS[c.kind],
            c.up if c.HasField("up") else None,
            c.matched,
        )

    def groups(found: Sequence[placement_pb2.PlannedGroup]) -> list[mos.Group]:
        return [
            mos.Group(
                g.device, mosfets[g.device], g.fingers, g.flipped, matched=g.matched
            )
            for g in found
        ]

    native: list[NativeRow] = []
    for r, extra in zip(rows.rows, found.placed_rows, strict=True):
        declaration = declared[r.name]
        plan = None
        if extra.HasField("plan"):
            p = extra.plan
            assert isinstance(declaration, Transistors)
            plan = planning.MosRow(
                declaration.source,
                groups(p.groups),
                p.symmetric,
                groups(p.images),
                up=p.up,
                dummies=p.dummies,
                butted=p.butted,
                marks=tuple(p.marks),
            )
        distance = None
        if extra.HasField("tap_distance"):
            t = extra.tap_distance
            distance = TapDistance(
                Furthest(t.distance, t.x, t.y), t.limit, tuple(t.taps)
            )
        native.append(
            NativeRow(
                declaration,
                _rect(extra.active),
                _rect(r.envelope),
                tuple(contact(c) for c in r.contacts),
                contact(r.rail) if r.HasField("rail") else None,
                frozenset(extra.nets),
                r.offset,
                r.frame,
                r.clearance,
                distance,
                tuple((m.object, m.net) for m in extra.metal),
                plan,
            )
        )
    objects = rows.objects
    align: Align | None = None
    if rows.HasField("align"):
        a = rows.align
        if a.WhichOneof("align") == "rows":
            align = tuple(a.rows.rows)
        else:
            align = "top" if a.side == placed_pb2.Align.TOP else "bottom"
    return NativeRows(
        tuple(native),
        shapes,
        MappingProxyType({c.name: c.count for c in found.fingers}),
        tuple(found.dummies),
        MappingProxyType(pins),
        MappingProxyType({o.name: _rect(o.rect) for o in objects}),
        found.description,
        MappingProxyType(
            {o.name: tuple(o.layers) for o in objects if o.role == _BOUND}
        ),
        MappingProxyType({a.name: a.row for a in rows.anchors}),
        MappingProxyType({shapes[o.shape]: o.row for o in rows.owners}),
        tuple(Reach(r.lower, r.upper, r.most, r.reason) for r in rows.reaches),
        tuple(_gap(g) for g in rows.stated),
        MappingProxyType(dict(rail_widths)),
        MappingProxyType({c.name: c.count for c in found.strips}),
        MappingProxyType({c.name: c.count for c in found.plates}),
        MappingProxyType(
            {
                o.name: MappingProxyType({s.layer: s.nm for s in o.spaces})
                for o in objects
                if o.spaces
            }
        ),
        _frames(rows.frames, shapes),
        tuple(_gap(g) for g in rows.frame_gaps),
        align,
        tuple(
            NativeRing(
                g.name,
                g.net,
                g.kind,
                (g.top, g.bottom),
                tuple(g.rows),
                (_rect(g.left), _rect(g.right)),
                tuple(shapes[i] for i in g.shapes),
                g.around,
            )
            for g in found.rings
        ),
        tuple(rows.least),
        MappingProxyType(
            {
                shapes[e.shape]: (
                    (e.bottom.row, e.bottom.above),
                    (e.top.row, e.top.above),
                )
                for e in rows.edges
            }
        ),
        tuple(
            Stepped(
                s.row,
                tuple(
                    StepReach(
                        step.limit,
                        Reach(
                            step.reach.lower,
                            step.reach.upper,
                            step.reach.most,
                            step.reach.reason,
                        ),
                        tuple(
                            Apart(a.lower, a.upper, a.least, a.reason)
                            for a in step.apart
                        ),
                    )
                    for step in s.steps
                ),
            )
            for s in rows.stepped
        ),
        found,
    )


def _frames(
    frames: Sequence[placed_pb2.Frame], shapes: tuple[Shape, ...]
) -> tuple[NativeFrame, ...]:
    """Each of ``frames``, its shapes those of the rows' ``shapes`` that it
    draws: the frames' shapes in turn, left to right."""
    found: list[NativeFrame] = []
    start = 0
    for f in frames:
        end = start + len(f.shapes)
        found.append(
            NativeFrame(
                f.name,
                tuple(f.rows),
                f.offset,
                _rect(f.envelope),
                _rect(f.extent),
                shapes[start:end],
            )
        )
        start = end
    return tuple(found)


# A contact's kind by its message's (rows/placed.proto's `Contact.Kind`).
_KINDS: dict[int, Literal["gate", "sd", "rail", "terminal"]] = {
    placed_pb2.Contact.GATE: "gate",
    placed_pb2.Contact.SD: "sd",
    placed_pb2.Contact.RAIL: "rail",
    placed_pb2.Contact.TERMINAL: "terminal",
}
_BOUND = placed_pb2.Object.BOUND


def _module(
    devices: Mapping[str, circuit_pb2.Mosfet],
    resistors: Mapping[str, circuit_pb2.PdkResistor],
    capacitors: Mapping[str, circuit_pb2.PdkCapacitor],
) -> circuit_pb2.Module:
    """A module of the devices given by name, as a request holds a
    schematic's."""
    module = circuit_pb2.Module()
    found = module.netlist.devices
    for name, mosfet in devices.items():
        found.add(name=name, mosfet=mosfet)
    for name, resistor in resistors.items():
        found.add(name=name, pdk_resistor=resistor)
    for name, capacitor in capacitors.items():
        found.add(name=name, pdk_capacitor=capacitor)
    return module


def _nm(gap: Gap) -> int:
    """A gap that a lowering found, in nm."""
    return gap.nm if isinstance(gap, AtLeast) else gap


def place(
    tech: Tech,
    rows: Sequence[Native],
    devices: Mapping[str, circuit_pb2.Mosfet],
    *,
    resistors: Mapping[str, circuit_pb2.PdkResistor] = MappingProxyType({}),
    capacitors: Mapping[str, circuit_pb2.PdkCapacitor] = MappingProxyType({}),
    gaps: Sequence[Gap] = (),
    stated: Sequence[Gap] | None = None,
    rail_widths: Mapping[str, int] | None = None,
    matched: Collection[str] = (),
    current: Sequence[Collection[str]] = (),
    single: Collection[str] = (),
) -> NativeRows:
    """Place a flat named picture top down, with minimum adjacent gaps in nm.

    Orientations must be stated. Omitted, every gap is ``auto``: as near as
    the PDK's clearances let the rows be. Tap rails span the native diffusion
    width, and the lowest row keeps its primitive origin; each is the least
    that holds a via's pad, or as tall as `tap(..., rail_width=nm)` states, or
    the legacy ``rail_widths`` for taps without a declared width, not both.
    A gap given as a number is pinned: a route cannot move the rows apart
    there; one that is ``AtLeast`` a number, the lowering may widen. Where
    the lowering places the rows again, wider, at ``gaps``, ``stated`` are
    the gaps as the layout stated them. A resistor row
    draws ``resistors``, the schematic's, by name, and a
    capacitor row ``capacitors``. The transistors of
    ``matched``, the schematic's matched ones, have their cuts enclosed as
    the PDK asks for a matched transistor's (`mos.Group.matched`), and the
    rows that hold the members of ``current``, the schematic's matched
    groups that ask for the same current direction, are turned for it where
    turning them can (`planning.plan`). A gate's head holds two cuts at
    least, but on the nets of ``single``, those that the block states keep
    single cuts (`Layout.single_cuts`), one (`mos.mos_row`)."""
    found = request(
        tech,
        _module(devices, resistors, capacitors),
        rows=rows,
        gaps=gaps if stated is None else stated,
        rail_widths=rail_widths,
        matched=matched,
        current=current,
        single=single,
        at=None if stated is None else [[_nm(g) for g in gaps]],
    )
    return placed(found, rows=rows, mosfets=devices, rail_widths=rail_widths)


def place_frames(
    tech: Tech,
    frames: Sequence[Frame],
    devices: Mapping[str, circuit_pb2.Mosfet],
    *,
    resistors: Mapping[str, circuit_pb2.PdkResistor] = MappingProxyType({}),
    capacitors: Mapping[str, circuit_pb2.PdkCapacitor] = MappingProxyType({}),
    gaps: Sequence[Gap] = (),
    align: str | tuple[str, ...],
    rail_widths: Mapping[str, int] | None = None,
    at: Sequence[Sequence[int]] | None = None,
    apart: Sequence[int] | None = None,
    matched: Collection[str] = (),
    current: Sequence[Collection[str]] = (),
    single: Collection[str] = (),
) -> NativeRows:
    """Place ``frames`` side by side, left to right: each frame's rows as
    `place` places one frame's, about an axis of its own, with its gaps;
    the frames aligned at their top rows' tops or their bottom rows'
    bottoms (``align``), or at the middles of the rails of the rows that
    ``align`` names, one row with a rail in each frame, left to right (a
    tap row, or a resistor row with its tap), the first where `place` puts
    it, its axis at x = 0 and its bottom row's origin at y = 0; and each
    frame as near the frames before it as the rules between their shapes
    allow, implants and wells among them, a passive row's drawing's
    clearance kept from its envelope, and n+ and p+ implants not
    overlapping, but at least the gap stated from the one before, envelope
    to envelope.
    ``gaps`` gives one between each two neighbouring frames, as `place`
    takes a gap between rows: ``auto``, ``at_least(n)``, which a lowering
    may widen, or a number of nm, pinned; omitted, every one is ``auto``.
    Where a lowering places the frames again (`Layout._widened`), ``at`` are
    each frame's gaps between its rows, and ``apart`` the gaps between the
    frames where its solve put them, the pinned too: each frame then stands
    there, refused where that breaks the gap stated before it or the rules
    between their shapes. ``rail_widths``, by tap rows'
    names, unique across the frames as all rows' names are, ``matched`` and
    ``current`` are as `place` takes them, each frame's rows turned for
    ``current`` by what they hold, apart from the others'."""
    found = request(
        tech,
        _module(devices, resistors, capacitors),
        frames=frames,
        gaps=gaps,
        align=align,
        rail_widths=rail_widths,
        matched=matched,
        current=current,
        single=single,
        at=at,
        apart=apart,
    )
    return placed(found, frames=frames, mosfets=devices, rail_widths=rail_widths)
