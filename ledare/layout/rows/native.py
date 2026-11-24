"""Native row placement for authored routing: the rows placed, none of them routed.

The rows are rows of transistors (`row`), of taps (`tap`), of resistors
(`resistors`), of a capacitor (`capacitors`), of capacitor units
(`capacitor_units`) and of a diode (`Diodes`, which a stick diagram's and
a script's `diodes` declare), from the top down. A resistor row, a
capacitor row, a row of units and a diode row are passive rows: one
drawing, of matched resistors (`passives.resistors`), of a MIM capacitor
(`passives.capacitor`), of units of MIM capacitors, each on a bottom plate
of its own with a leg (rows/units.rs), or of a diode with its own tap
(`passives.diode`), centred on the axis, which stacks among the other rows
by the rules between their shapes and its drawing's clearance, a
capacitor's on its bottom plate's layer
(rows/stacking.rs's `native_offsets`); its terminals, and a resistor row's
or a diode row's tap's rail, are named contacts as a row's are. Tap rows among passive rows
alone, or rows of cells, are substrate ties, which span them.

A row of cells (`instances`) places the schematic's instances as the
cells that their blocks' own layouts drew, which a request carries
(`PlaceRequest.cells`): side by side, each mirrored and turned as the row
says, centred on the axis, a lone cell with an axis of its own on it, a
mirrored row's halves mirror images about it, and moved across where a
stick diagram's meet joins its pins to a neighbouring row's; it stacks
among the rows by the rules between its cells' shapes and theirs where
they stand across; its cells' pins are named contacts, and its cells'
placements are where `Layout` places them, as instances of its cell
(`NativeRow.placements`).

Rows so placed are one frame (`Layout.place_rows`). Several frames
(`frame`) stand side by side (`Layout.place_frames`), each placed as one is, aligned at their top
rows' tops, their bottom rows' bottoms or the middles of a named row's
rail in each, each as near the frames before it as the rules between
their shapes allow, but at least the gap stated from the one before:
pinned, or at least a value, which a lowering widens.

The placement is the rows' crate's (rows/native.rs), on messages
(placement.proto): `declared` writes the declarations as given into a
`PlaceRequest`, `placed` sends a request through the extension
(`_placement.place`) and reads its `PlaceResult` into a `NativeRows`,
which keeps the declarations that it was given and the `Placed` message
that it was read from, or raises the error that it names, the rows'
problems in the crate's words (`DeclarationError.invalid_native`).
rows/inputs.py has the rows' inputs' crate derive the rest of a layout's
request from its module and statements; `request` fills it in with the
inputs that rows/testing.py's `place` and `place_frames` give for the
tests, of the schematic's devices given by name.
"""

from __future__ import annotations

import weakref
from collections.abc import Collection, Mapping, Sequence
from dataclasses import dataclass, field, replace
from types import MappingProxyType
from typing import Literal

from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2
from ledare.layout.cell import Shape
from ledare.layout.devices import mos
from ledare.layout.geometry import Rect, Transform
from ledare.layout.rows import (
    _placement,
    declarations_pb2,
    placed_pb2,
    placement_pb2,
)
from ledare.layout.rows.declarations import (
    DeclarationError,
    RowsError,
    Source,
    Taps,
    Transistors,
    _caller,
    _Statement,
    crate,
    located,
)
from ledare.layout.rows.facing import Edges
from ledare.layout.rows.facing import Facing as Facing
from ledare.layout.rows.placed import (
    Align,
    Apart,
    AtLeast,
    Gap,
    MatchedGroup,
    MatchedMember,
    PlacedChannels,
    Reach,
    Stepped,
    StepReach,
)
from ledare.layout.rows.placed import adjacent as _adjacent
from ledare.layout.rows.placed import aligned as _aligned
from ledare.layout.rows.placed import at_least as at_least
from ledare.layout.rows.placed import auto as auto
from ledare.layout.rows.placed import free as _free
from ledare.layout.taps.taps import Furthest
from ledare.layout.tech import Tech, TechError


@dataclass(frozen=True, repr=False)
class Resistors(_Statement):
    """A row of the schematic's PDK resistors, as the item `resistors`
    writes it, and where it was written (`source`, as a row of
    transistors' is, which its refusals stand after): ``left``, the whole
    row or the left half of a mirrored one, and ``right``, a mirrored
    row's right half, as many as ``left`` (None if the row isn't
    mirrored), each resistor named once; ``flipped``, the resistors
    drawn with terminal b at the top rather than a; and ``turned``, those
    turned a quarter, each by name and its turn, 90 or 270, counterclockwise
    about its strips, so that it lies across, its ends at its left and its
    right, a mirrored row's pair both or neither. They are drawn as
    matched resistors are (`passives.resistors`): of one size, side by
    side at the descriptor's strip space, upright, each multiplier a
    strip, merging each marker where its layer's minimum space requires
    it, with a substrate tap below them whose "m1" rail is their body
    terminal. The resistors at a mirrored row's mirrored places are mirror
    images, of as many strips each; which way round each is turned, the
    schematic's nets decide, which `Layout.place_rows` checks against its
    pairs. A row that isn't one is a RowsError."""

    left: tuple[str, ...]
    right: tuple[str, ...] | None
    name: str
    flipped: tuple[str, ...] = ()
    turned: tuple[tuple[str, int], ...] = ()

    def __post_init__(self) -> None:
        super().__post_init__()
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


def resistors(
    names: str,
    *,
    name: str,
    flipped: Collection[str] = (),
    turned: Mapping[str, int] | None = None,
) -> Resistors:
    """A row of the schematic's resistors for `Layout.place_rows`, as an
    item among its rows: ``names``, left to right, separated by spaces,
    with ``|``, the axis, between the halves of a mirrored row, which name
    as many each, the resistors at mirrored places mirror images; each
    resistor named once. ``flipped`` names those drawn with terminal b at
    the top, and ``turned`` those turned a quarter, by name, 90 or 270,
    lying across: resistors("R1 | R2", name="loads"), resistors("R0 R1 R2",
    name="chain", flipped=("R1",)), resistors("R1 R2", name="across",
    turned={"R1": 90, "R2": 270}). A row string that isn't one, a name
    twice, a flipped or turned name that isn't the row's, a turn other than
    a quarter, and a mirrored pair turned unalike, are a RowsError, after
    this call's line."""
    source = _caller()
    left, right = crate.resistors(names, name, flipped, source)
    return Resistors(
        tuple(left),
        None if right is None else tuple(right),
        name,
        tuple(flipped),
        tuple((turned or {}).items()),
        source=source,
    )


@dataclass(frozen=True, repr=False)
class Capacitors(_Statement):
    """A row of one of the schematic's MIM capacitors, as the item
    `capacitors` writes it, and where it was written (`source`):
    ``names``, the capacitor, one; ``contacts``, the side ("left" or
    "right") of its top plates on which its bottom plate's cuts stand,
    terminal b, as drawn before it is turned; and ``turned``, the
    capacitor's turn, by name, 90, 180 or 270, counterclockwise, its
    drawing turned, the side of its cuts with it. It is drawn as
    `Layout.capacitor` draws one
    (`passives.capacitor`): each multiplier a top plate, side by side, on
    one bottom plate, both terminals on the metal above the bottom plate,
    a over the top plates and b over the cuts. A row that isn't one is a RowsError."""

    names: tuple[str, ...]
    name: str
    contacts: Literal["left", "right"]
    turned: tuple[tuple[str, int], ...] = ()

    def __post_init__(self) -> None:
        super().__post_init__()
        crate.check_capacitors(self)

    def images(self) -> dict[str, str]:
        """None: a row of one capacitor has no axis."""
        return {}

    def __repr__(self) -> str:
        return crate.capacitors_code(self)


def capacitors(
    names: str,
    *,
    name: str,
    contacts: Literal["left", "right"],
    turned: Mapping[str, int] | None = None,
) -> Capacitors:
    """A row of one of the schematic's MIM capacitors for
    `Layout.place_rows`, as an item among its rows: ``names``, the
    capacitor; ``contacts``, the side of its top plates on which its bottom
    plate's cuts, terminal b, stand, "left" or "right", which a row states
    as a row of transistors states ``sd``; ``turned``, its turn by name,
    the cuts' side turning with it: capacitors("CC", name="cc",
    contacts="left"), capacitors("CC", name="cc", contacts="left",
    turned={"CC": 90}). A row of no capacitor or of several, an axis,
    contacts that are neither side, and a turn of another capacitor or of
    none of 90, 180 and 270, are a RowsError, after this call's line."""
    source = _caller()
    words = crate.capacitors(names, name, contacts, source)
    return Capacitors(
        tuple(words),
        name,
        contacts,
        tuple((turned or {}).items()),
        source=source,
    )


@dataclass(frozen=True, repr=False)
class CapacitorUnits(_Statement):
    """A row of capacitor units, as the item `capacitor_units` writes it,
    and where it was written (`source`): ``places``, left to right, at
    each a capacitor of the schematic, of which it draws one unit, or "-",
    an empty place; ``legs``, the side that each unit's leg leaves it
    from, "down" or "up", towards a channel; and ``turned``, its
    capacitors turned, by name, 90, 180 or 270, counterclockwise, every
    unit of one about its own centre, its leg on the row's side whatever
    the turn. Each unit is drawn as `Layout.capacitor_unit` draws one
    (`passives.capacitor_unit`), a top plate on a bottom plate of its own,
    with a leg of the bottom plate's metal centred under it, as wide as a
    via's pad of one cut and as long as the PDK's decks take the bottom
    plate to reach; the places at one pitch, the row centred on the axis by
    them. Its terminals are each unit's pad over its top plate, a, and its
    leg's foot, b, ``<row>.<capacitor>.<a or b>.<k>``, k counting the
    capacitor's units in the row from the left. A row that isn't one is a
    RowsError."""

    places: tuple[str, ...]
    name: str
    legs: Literal["down", "up"]
    turned: tuple[tuple[str, int], ...] = ()

    def __post_init__(self) -> None:
        super().__post_init__()
        crate.check_capacitor_units(self)

    @property
    def names(self) -> tuple[str, ...]:
        """Its capacitors, each once, in the order of their first places."""
        return tuple(dict.fromkeys(p for p in self.places if p != "-"))

    def images(self) -> dict[str, str]:
        """None: a row of units has no axis."""
        return {}

    def __repr__(self) -> str:
        return crate.capacitor_units_code(self)


def capacitor_units(
    pattern: str,
    *,
    name: str,
    legs: Literal["down", "up"],
    turned: Mapping[str, int] | None = None,
) -> CapacitorUnits:
    """A row of capacitor units for `Layout.place_rows`, as an item among
    its rows: ``pattern``, its places left to right, separated by spaces, a
    capacitor of the schematic at each, of which it draws one unit, or "-"
    at an empty place, which keeps its pitch; ``legs``, the side that the
    units' legs leave from, "down" or "up", which a row states as a row of
    transistors states ``sd``; ``turned``, its capacitors' turns by name,
    every unit of one turned about its centre, its leg on the row's side:
    capacitor_units("C1 C2 C1 C2", name="units", legs="down"),
    capacitor_units("C1 - C1", name="upper", legs="up", turned={"C1":
    90}). A pattern with an axis or a mark, or no capacitor, legs on
    neither side, and a turn of a capacitor that it doesn't name, of one
    twice or of none of 90, 180 and 270, are a RowsError, after this call's
    line. A capacitor's units stand in rows of units alone, as many as its
    multiplier together, which `Layout.place_rows` checks."""
    source = _caller()
    places = crate.capacitor_units(pattern, name, legs, source)
    return CapacitorUnits(
        tuple(places),
        name,
        legs,
        tuple((turned or {}).items()),
        source=source,
    )


@dataclass(frozen=True, repr=False)
class Diodes(_Statement):
    """A row of one of the schematic's PDK diodes, as a stick diagram's and
    a script's `diodes` writes it (declarations.proto's `Diodes`), and
    where it was written (`source`): ``names``, the diode, one. It is
    drawn as `Layout.diode` draws one (`passives.diode`): its diffusion,
    its middle on the axis, its terminal on "m1" over its contacts, at
    least a via's pad either way, and below it a tap of the other implant,
    in a ring of it where the PDK's descriptor says so, whose "m1" rail is
    the row's ``rail``, the diode's terminal in the substrate or the
    n-well, a of an N+ diode and c of a P+ one. Python's layouts declare
    none (decisions/routing.md, "A row of a diode is drawn as
    `Layout.diode` draws one, ..."). A row that isn't one is a
    RowsError."""

    names: tuple[str, ...]
    name: str

    def __post_init__(self) -> None:
        super().__post_init__()
        crate.check_diodes(self)

    def images(self) -> dict[str, str]:
        """None: a row of one diode has no axis."""
        return {}

    def __repr__(self) -> str:
        return crate.diodes_code(self)


@dataclass(frozen=True, repr=False)
class Instances(_Statement):
    """A row of cells (Stick's `cells`): the schematic's instances, each
    placed as the cell that its block's own layout drew, which the rows'
    placement is given as data (`PlaceRequest.cells`, by its module), as
    the item `instances` writes it, and where it was written (`source`):
    ``left``, the whole row or the left half of a mirrored one, and
    ``right``, a mirrored row's right half, as many as ``left`` (None if the
    row isn't mirrored), each instance named once; ``mirrored``, the
    instances mirrored left to right, about their cells' own y axes,
    before they are turned; and ``turned``, each instance turned
    counterclockwise, by its name, by 90, 180 or 270 degrees, in the order
    given. The rows' placement places the cells side by side, as near as
    the rules between their shapes allow, centred on the axis, but a lone
    cell whose module declares pairs with its own axis, its x = 0, on it,
    unless it is turned a quarter; a mirrored row's halves mirror images
    about the axis, each two cells at mirrored places one cell, one of them
    mirrored and each turned the other's way. `Layout` places each cell as
    an instance of its cell where the placement puts it. A row that isn't
    one is a RowsError."""

    left: tuple[str, ...]
    right: tuple[str, ...] | None
    name: str
    mirrored: tuple[str, ...] = ()
    turned: tuple[tuple[str, int], ...] = ()

    def __post_init__(self) -> None:
        super().__post_init__()
        names = " ".join(self.names)
        mirrored, turned = self.mirrored, self.turned
        if isinstance(mirrored, str) or not all(isinstance(n, str) for n in mirrored):
            raise _mirrored_wrong(self.source, names, self.name, mirrored)
        if not all(
            isinstance(t, tuple)
            and len(t) == 2
            and isinstance(t[0], str)
            and isinstance(t[1], int)
            and not isinstance(t[1], bool)
            for t in turned
        ):
            raise RowsError(
                located(
                    self.source,
                    f"instances({names!r}, name={self.name!r}): turned is "
                    f"{turned!r}; it gives instances their turns in degrees, as "
                    "turned=(('X1', 90),)",
                )
            )
        crate.check_instances(self)

    @property
    def names(self) -> tuple[str, ...]:
        """The instances, left to right."""
        return self.left + (self.right or ())

    def __repr__(self) -> str:
        return crate.instances_code(self)


def _mirrored_wrong(
    source: Source, names: str, name: str, mirrored: object
) -> RowsError:
    """The error of a row of cells whose ``mirrored`` names no instances:
    a str, as if it were one, or anything but strs."""
    example = (mirrored,) if isinstance(mirrored, str) else ("X1",)
    return RowsError(
        located(
            source,
            f"instances({names!r}, name={name!r}): mirrored is {mirrored!r}; it "
            f"names instances, as mirrored={example!r}",
        )
    )


def instances(
    names: str,
    *,
    name: str,
    mirrored: Collection[str] = (),
    turned: Mapping[str, int] | None = None,
) -> Instances:
    """A row of cells for the rows' placement, as an item among its rows
    (Stick's `cells`): ``names``, the schematic's instances, left to right,
    separated by spaces, with ``|``, the axis, between the halves of a
    mirrored row; ``mirrored``, those mirrored left to right; and
    ``turned``, each turned counterclockwise after it is mirrored, by name,
    by 90, 180 or 270 degrees, so that a cell flipped top to bottom is
    mirrored and turned by 180: instances("X1 X2", name="stages"),
    instances("X1 X2", name="pair", mirrored=("X1",), turned={"X2": 180}).
    A row string that isn't one, a name twice, a mirrored or turned
    instance that isn't the row's, and a turn of none of the three, are a
    RowsError, after this call's line."""
    source = _caller()
    left, right = crate.instances(names, name, source)
    if isinstance(mirrored, str):
        raise _mirrored_wrong(source, names, name, mirrored)
    return Instances(
        tuple(left),
        None if right is None else tuple(right),
        name,
        tuple(mirrored),
        tuple((turned or {}).items()),
        source=source,
    )


# A native row's declaration: transistors, taps, resistors, a capacitor,
# capacitor units, a diode or cells.
Native = (
    Transistors | Taps | Resistors | Capacitors | CapacitorUnits | Diodes | Instances
)

# A passive row's declaration, which native placement draws as one drawing
# (`passives.Drawing`) and stacks among the rows.
PassiveRow = Resistors | Capacitors | CapacitorUnits | Diodes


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
    An ``upright`` contact is a rail that runs bottom to top, a cell's rail
    pin after a quarter turn, as its cell's transform says. ``no_cuts`` are
    the cuts that no via of the routing may draw on a cell's pin's metal or
    on metal of its layer joined to it, each with why (placed.proto's
    `Contact.no_cuts`); none of any other contact. ``scope`` is, of a
    cell's pin, the drawing of the cell's that drew it, its path in the
    cell (cell.proto's `Pin.scope`), "" for the cell's own, which a layout
    that passes the pin on composes with the cell's instance
    (`Layout.pass_pin`); "" of any other contact.
    """

    name: str
    shape: Shape
    region: Rect
    kind: Literal["gate", "sd", "rail", "terminal"]
    up: bool | None
    matched: bool = False
    upright: bool = False
    no_cuts: tuple[tuple[str, str], ...] = ()
    scope: str = ""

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


@dataclass
class MosRow:
    """A row of transistors as planned (rows/planning.rs's `plan`), which
    the placement's result carries, a placed row keeps (`NativeRow.plan`)
    and a cell records for sign-off to draw again (`redrawing.row`).

    Rows are bottom up: row 0 is the last row declared. A transistor row
    holds its groups left to right, each some fingers of one device
    (`mos.Group`), turned to share diffusion with its neighbours; a
    mirrored row holds its left half's groups, and its right half's as the
    left half's images, in the same order and turned the same way, which
    the rows draw and mirror (rows/building.rs's `build_mos`). Its `up` is
    which way its declaration turns it (`Transistors.sd`): sources and
    drains up (True) or down. Its `dummies` are its declaration's
    (`Transistors.dummies`): dummy fingers at each of its outer ends, their
    gates on the row's bulk (`bulk`). Its `marks` are its declaration's
    between its groups (a mirrored row's left half's, which its right
    half's mirror).

    Its data is in both languages, the crate's marked struct's too
    (decisions/layout_library.md, "A value type's data may be in both
    languages, ...").
    """

    # Where the row was declared, for errors: "ota_layout.py:27", or a
    # test's picture's "line 4".
    source: Source
    # The groups of the row, or of its left half if it is symmetric.
    groups: list[mos.Group]
    symmetric: bool
    # For a symmetric row, the groups of its right half before mirroring:
    # the left half's images, turned the same way.
    images: list[mos.Group] = field(default_factory=list)
    # Sources and drains up (True) or down.
    up: bool = True
    # Dummy fingers at each outer end (see mos.rs's `mos_row`).
    dummies: int = 0
    # A tap butted against each outer end, whose region is on the bulk
    # (see mos.rs's `mos_row`).
    butted: bool = False
    # The marks between the groups (mos.rs's `MARKS`), one fewer than the
    # groups, or none, which is no mark anywhere; a mirrored row's right
    # half's are the same, between its images.
    marks: tuple[str, ...] = ()

    @property
    def bulk(self) -> str:
        """The bulk net of the row's transistors."""
        return self.groups[0].mosfet.b


@dataclass(frozen=True)
class NativePlacement:
    """A cell that a row of cells places, as `Layout` places it
    it in the layout's cell (`Instance`): its instance's ``name``, its
    ``cell``, its module's name, and its ``transform``, where the rows
    stand, mirrored about the x axis, then turned counterclockwise, then
    moved (cell.proto's `Placement`), so that a cell mirrored left to right
    is ``mirror`` with a turn of 180."""

    name: str
    cell: str
    transform: Transform


@dataclass(frozen=True)
class NativeRow:
    """One placed declaration, with contacts ordered physically left to right.

    ``active`` is a transistor row's diffusion, a tap row's tap, a
    passive row's conductors and cuts, its bound (``obstacle``), and the
    box of a row of cells' cells.
    ``nets`` are the row's own: its devices' terminals and bulks, its
    tap's net, or its instances' connections', whose metal may cross a row
    kept clear (`Cleared`).
    ``offset`` is how far up the row was moved from its own coordinates,
    which every shape, contact and bound of the row moves with. A passive
    row's contacts are its devices' terminals a and b (``terminal``); a
    resistor row's ``rail`` is its tap's, their body terminal, a diode
    row's is its tap's, the diode's terminal in the substrate or the well,
    its other terminal its one contact, and a capacitor row has none. A row of cells' contacts are its cells' pins,
    ``<row>.<instance>.<port>`` (``.<k>`` after it where a port has
    several), each a ``rail`` where it spans its cell from edge to edge and
    else a ``terminal``; it has no ``rail`` of its own, and its
    ``placements`` are its cells, left to right, where the rows stand,
    which the drawing step places. ``frame`` names the frame that the row is in,
    where several stand side by side (`Layout.place_frames`), else "".
    ``clearance`` is a passive row's drawing's clearance
    (`passives.Drawing.clearance`), which other rows' shapes keep from its
    envelope, in its frame and in the frames beside it, a capacitor's those
    on its bottom plate's layer alone (rows/stacking.rs's `drawings_clear`,
    rows/facing.rs's `held_layer`); 0 for other rows.
    ``metal`` names the row's boxes of one net's
    "m1" among NativeRows.objects, and a row of cells' cells' shapes on the
    layers that they leave open, each with its net. ``plan`` is a
    transistor row's as planned, which the rows' crate draws
    (rows/building.rs's `build_mos`), and which a cell records for the
    source's distance to its taps' check to draw again
    (`redrawing.row`); None for other rows.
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
    plan: MosRow | None = field(default=None, compare=False)
    placements: tuple[NativePlacement, ...] = ()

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
        """Terminal ``terminal`` ("a" or "b", and of a row of capacitor
        units "a.<k>" or "b.<k>", of its kth unit from the left) of passive
        device ``device`` of a passive row; None if the row has none
        such."""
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
    """A frame as `Layout.place_frames` placed it beside the others: its name, its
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
    M1 bounding boxes for explicitly authored spatial orders, and a row of
    cells' cells' shapes on the layers that they leave open. ``object_layers``
    gives a row's active region the row's own layers (its diffusion, poly,
    contacts and metal), a row of cells' bound the layers that a cell of it
    doesn't leave open, and a cell's shape its layer, which an order keeps
    other shapes from by their layers' rules; the other objects stand for
    every layer, but those of ``no_layers``, a row of cells' bound where
    every cell leaves every layer open, which stand for none. A cell's metal
    on a layer that it leaves open has its own space in ``object_spaces``,
    the wide-metal rule's at its width where that asks more.

    What moves with each row, for a lowering that asks how far apart the
    rows would have to be (see docs/lowering.md, "When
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
    resistor's strips (its multiplier), ``plates`` each capacitor's top
    plates (its multiplier, the units that rows of units draw of it,
    together) and ``diodes`` each diode drawn, once. ``object_spaces`` gives a capacitor row's, or a row of
    units', bound the space that other shapes on its bottom plate's layer
    keep from
    it, its drawing's clearance (the capacitor rules' ``space_nm``), which
    is no rule between layers: an order keeps it as it keeps the rules'
    (see `lowered.lower`). It also gives the no-straddle layers zero
    space: their projections allow abutment, and the proof checks that
    their shapes are disjoint from, or enclose, every top plate.

    Where several frames stand side by side (`Layout.place_frames`), ``frames``
    are they, left to right, and ``rows`` theirs, frame by frame, each
    frame's from the top down; ``stated`` are each frame's gaps in turn,
    between its rows (``adjacent`` gives each gap's rows), ``frame_gaps``
    the gaps between the frames as the layout stated them, left to right,
    pinned (nm) or at least a value (``AtLeast``), and ``frames_free``
    says which of them a lowering may widen; ``align`` is where they are
    aligned, and ``aligned`` each frame's row that the alignment holds.
    Where one frame is placed (`Layout.place_rows`), ``frames`` and ``frame_gaps`` are
    empty and ``align`` None. ``least`` is, for each gap that ``stated``
    counts, in their order, how far above the lower row's offset the upper
    row's stands at least, as placement places them with no gap stated: the rules between the rows' own shapes and the wells' spaces; or as placed, where a row of cells keeps the rules from a row beyond its neighbour (rows/stacking.rs's `least_apart`), which a lowering's discovery reads
    (decisions/routing.md, "The lowering's input, the IR and the
    statements, ..."). ``edges`` gives each implant's, well's and guard
    ring's tap's bottom and top, which no row owns, by the row that sets it
    and how far above the row's offset it stands (stacking.rs's `edged`,
    native.rs's ring edges), which `facing` reads, and a guard ring's
    conductor piece's, which a row owns and whose top stands at the next
    row's bottom, which `facing` reads by its owner and a lowering's model
    by its edges (native.rs's `placed_rings`). ``placed`` is the result's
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
    # The objects that stand for no layer, their `object_layers` empty: a
    # row of cells' bound where every cell leaves every layer open, from
    # which an order keeps nothing.
    no_layers: frozenset[str] = frozenset()
    # A row of cells' bound's spaces between a layer that its cells draw and
    # a layer of the routing, (layer, other, nm), where the seam asks more
    # than the rules between them (placed.proto's `Object.crosses`).
    object_crosses: Mapping[str, tuple[tuple[str, str, int], ...]] = MappingProxyType(
        {}
    )
    # A row of cells' bound's cells, left to right, each (instance, box,
    # the layers that it doesn't leave open), over which the lowering holds
    # the routing's metal off those layers where the PDK fills them, but on
    # the row's pins; of a subcell, the blocks that it places instead
    # (placed.proto's `Object.cells`).
    object_cells: Mapping[str, tuple[tuple[str, Rect, tuple[str, ...]], ...]] = (
        MappingProxyType({})
    )
    # The matched groups of the blocks that the rows of cells place, at any
    # depth, inside subcells too, that a lowering holds, sorted by name, and
    # the channels that the rows of cells' cells draw, by the cell that
    # holds them, sorted by it (placed.proto's `Rows.matched_groups` and
    # `Rows.placed_channels`).
    matched_groups: tuple[MatchedGroup, ...] = ()
    placed_channels: tuple[PlacedChannels, ...] = ()
    # Each diode that a row of a diode drew, once.
    diodes: Mapping[str, int] = MappingProxyType({})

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

    def contact(self, name: str) -> NativeContact:
        """The contact named ``name``, of a row's contacts or its rail: a
        contact's name is unique among the rows', as ``pins`` keys it."""
        for row in self.rows:
            rail = () if row.rail is None else (row.rail,)
            for contact in (*row.contacts, *rail):
                if contact.name == name:
                    return contact
        raise RowsError(f"no row of this placement has contact {name!r}")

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


# The placement's own copy of each PDK's rules in Rust, by the rules in Rust
# of `Tech` (`Tech._core`), which its copies share (`Tech.with_least_rows`),
# kept as long as those: no Rust value crosses between the extensions.
_RULES: weakref.WeakKeyDictionary[object, _placement.Rules] = (
    weakref.WeakKeyDictionary()
)


def rules(tech: Tech) -> _placement.Rules:
    """`tech`'s rules in Rust, as the placement's stages read them, with
    the errors that they raise: `TechError`, `mos.MosError` and
    `RowsError`."""
    found = _RULES.get(tech._core)
    if found is None:
        found = _placement.Rules(
            tech.pdk.descriptor.SerializeToString(),
            TechError,
            mos.MosError,
            RowsError,
        )
        _RULES[tech._core] = found
    return found


def tap_width(tech: Tech, declaration: Taps) -> int:
    """The least width that a tap row of `declaration` is drawn at across
    its length, 0 for what its contacts need: its own (`Taps.width`), and,
    of a ring around a ring, at least the PDK's width for a second ring
    (`LayoutRules.second_ring`, GF180MCU's IO.2 and IO.4), which its
    columns take too (rows/native.rs's `tap_width`)."""
    return rules(tech).tap_width(declaration.width, bool(declaration.around))


# Python's classes of the declarations, of which the extension writes a
# request's.
_REQUESTS = _placement.Requests(
    Taps,
    Transistors,
    Resistors,
    Capacitors,
    CapacitorUnits,
    Diodes,
    Instances,
    Frame,
    AtLeast,
)


def declared(
    *,
    rows: Sequence[object] | None = None,
    frames: Sequence[object] | None = None,
    gaps: Sequence[object] = (),
    align: object = None,
    rail_widths: Mapping[str, object] | None = None,
    at: Sequence[Sequence[int]] | None = None,
    apart: Sequence[int] | None = None,
) -> placement_pb2.PlaceRequest:
    """A request of what no derivation gives: ``rows`` as `place_rows`
    places them, with ``gaps`` between them, or else ``frames`` side by
    side as `Layout.place_frames` places them, with ``gaps`` between them
    and aligned as ``align`` says, each declaration as given; the legacy
    ``rail_widths``; and, placed again at the gaps that a lowering found,
    ``at``, each frame's gaps between its rows, ``rows``' one frame's too,
    and ``apart``, the gaps between the frames (`Again`). The rest is a
    layout's, which the rows' inputs' crate derives (rows/inputs.py), or a
    test's (`request`)."""
    found = placement_pb2.PlaceRequest.FromString(
        _REQUESTS.request(rows, frames, list(gaps), align, rail_widths or {})
    )
    if at is not None:
        found.again.at.SetInParent()
        for frame_gaps in at:
            found.again.at.frames.add(nm=list(frame_gaps))
    if apart is not None:
        found.again.apart.SetInParent()
        found.again.apart.nm.extend(apart)
    return found


def declarations(rows: Sequence[object]) -> declarations_pb2.Declarations:
    """``rows`` as one frame of no name, as their message, each
    declaration as given, which no placement requests: as the rows' pairs'
    check reads them (rows/inputs.py's `check_pairs`)."""
    return placement_pb2.PlaceRequest.FromString(
        _REQUESTS.request(rows, None, [], None, {})
    ).declarations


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
    cells: Sequence[cell_pb2.Library] = (),
    modules: Sequence[circuit_pb2.Module] = (),
    meets: Sequence[declarations_pb2.Meet] = (),
    fill_groups: Sequence[declarations_pb2.FillGroup] = (),
) -> placement_pb2.PlaceRequest:
    """The request that places the declarations of `declared` with the
    inputs that a test gives (rows/testing.py): ``circuit`` the module whose
    devices they draw and whose instances rows of cells place, ``tech``'s
    rules with the rows' figures that it keeps at the least, the devices of
    ``matched``, the groups of ``current`` and the nets of ``single``, each
    sorted, as the rows' inputs' crate writes a layout's of its module and
    statements (rows/inputs.py's `place`); the children's ``cells`` and
    ``modules``, as given (`PlaceRequest.cells`, `modules`); and the meets
    between rows of cells, ``meets``, which only a stick diagram states, as
    their messages (`Declarations.meets`), as the groups of their instances
    whose fill exclusions merge, ``fill_groups`` (`Declarations.fill_groups`)."""
    found = declared(
        rows=rows,
        frames=frames,
        gaps=gaps,
        align=align,
        rail_widths=rail_widths,
        at=at,
        apart=apart,
    )
    found.rules.CopyFrom(tech.pdk.descriptor)
    found.least_rows.extend(sorted(tech.least_rows))
    found.circuit.CopyFrom(circuit)
    found.matched.extend(sorted(matched))
    for members in current:
        found.current.add(members=sorted(members))
    found.single.extend(sorted(single))
    found.cells.extend(cells)
    found.modules.extend(modules)
    found.declarations.meets.extend(meets)
    found.declarations.fill_groups.extend(fill_groups)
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
    `place_rows`'s, or ``frames``', `Layout.place_frames`'s, as given, of which
    the rows keep theirs; ``mosfets`` the schematic's, of which their plans
    keep the groups' devices'; ``rail_widths`` the legacy mapping as given.
    Where they can't be placed, the error that the result names: the rows'
    problems as `DeclarationError` renders them with their rows, a
    `RowsError`, or Python's own."""
    result = placement_pb2.PlaceResult.FromString(
        _placement.place(found.SerializeToString())
    )
    if result.HasField("problems"):
        raise _error(result.problems, found.declarations)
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
    problems: placement_pb2.Problems, declarations: declarations_pb2.Declarations
) -> Exception:
    """The error of ``problems``: the rows' problems of a frame's rows, of
    ``declarations``, the rows placed, as `DeclarationError.invalid_native`
    says them, or the failure's error with its words (none for an
    assertion or a `StopIteration` of none)."""
    if problems.problems:
        return DeclarationError.invalid_native(problems, declarations)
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
            c.upright,
            tuple((n.cut, n.why) for n in c.no_cuts),
            c.scope,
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
            plan = MosRow(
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
                Furthest(t.distance, t.x, t.y, t.tolerance), t.limit, tuple(t.taps)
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
                tuple(
                    NativePlacement(
                        p.name, p.cell, Transform(p.x, p.y, p.rotation, p.mirror)
                    )
                    for p in extra.placements
                ),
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
        MappingProxyType({o.name: tuple(o.layers) for o in objects if o.layers}),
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
        no_layers=frozenset(o.name for o in objects if o.no_layers),
        object_crosses=MappingProxyType(
            {
                o.name: tuple((c.layer, c.other, c.nm) for c in o.crosses)
                for o in objects
                if o.crosses
            }
        ),
        object_cells=MappingProxyType(
            {
                o.name: tuple(
                    (c.instance, _rect(c.rect), tuple(c.layers)) for c in o.cells
                )
                for o in objects
                if o.cells
            }
        ),
        matched_groups=tuple(
            MatchedGroup(
                g.group,
                tuple(g.members),
                g.no_unrelated_conductors,
                g.equal_metal_coverage,
                tuple(
                    MatchedMember(
                        m.member,
                        tuple(m.nets),
                        m.instance,
                        m.row,
                        tuple(_rect(c) for c in m.channels),
                    )
                    for m in g.held
                ),
            )
            for g in rows.matched_groups
        ),
        placed_channels=tuple(
            PlacedChannels(c.instance, c.row, tuple(_rect(r) for r in c.channels))
            for c in rows.placed_channels
        ),
        diodes=MappingProxyType({c.name: c.count for c in found.diodes}),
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
