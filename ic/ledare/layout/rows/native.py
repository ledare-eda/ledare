"""Native row placement for authored routing: the rows placed, none of them routed.

The rows are rows of transistors (`row`), of taps (`tap`), of resistors
(`resistors`) and of a capacitor (`capacitors`), from the top down. A
resistor row and a capacitor row are passive rows: one drawing, of
matched resistors (`passives.resistors`) or of a MIM capacitor
(`passives.capacitor`), centred on the axis, which stacks among the other
rows by the rules between their shapes and its drawing's clearance
(`stacking.native_offsets`); its terminals, and a resistor row's tap's
rail, are named contacts as a row's are.

Rows so placed are one frame (`place`). Several frames (`frame`) stand
side by side (`place_frames`), each placed as one is, aligned at their top
rows' tops, their bottom rows' bottoms or the middles of a named row's
rail in each, each as near the frames before it as the rules between
their shapes allow, but at least the gap stated from the one before:
pinned, or at least a value, which a lowering widens.
"""

from __future__ import annotations

import hashlib
import math
import re
from bisect import bisect_left
from collections import Counter
from collections.abc import Collection, Mapping, Sequence
from dataclasses import dataclass, field, replace
from itertools import pairwise
from types import MappingProxyType
from typing import Literal

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import mos, passives, primitives
from ic.ledare.layout.cell import CellError, Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.native_ports import vertical_window
from ic.ledare.layout.rows import (
    building,
    checking,
    mirroring,
    planning,
    rings,
    stacking,
)
from ic.ledare.layout.rows.declarations import (
    CellRow,
    DeclarationError,
    RowsError,
    Taps,
    Transistors,
    located,
)
from ic.ledare.layout.rows.planning import Row as PlannedRow
from ic.ledare.layout.rows.taps import (
    Held,
    Hold,
    Limits,
    check_distances,
    drawing,
    limits,
)
from ic.ledare.layout.spacing import (
    Obstacle,
    layer_space,
    obstacles_of,
    plate_obstacles,
)
from ic.ledare.layout.taps.taps import Furthest
from ic.ledare.layout.tech import Tech, TechError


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
        if isinstance(self.flipped, str):
            raise RowsError(
                f"{self!r}: flipped is {self.flipped!r}; it names resistors, as "
                f"flipped=({self.flipped!r},)"
            )
        if not self.names:
            raise RowsError(f"{self!r}: it names no resistors; a row names one or more")
        if self.right is not None and len(self.left) != len(self.right):
            raise RowsError(
                f"{self!r}: it names {len(self.left)} left of the axis and "
                f"{len(self.right)} right of it; a mirrored row names as many on "
                "each side, each the mirror image of the one at the mirrored place"
            )
        twice = sorted({n for n in self.names if self.names.count(n) > 1})
        if twice:
            raise RowsError(
                f"{self!r}: names {', '.join(twice)} more than once; a resistor row "
                "draws each resistor once, each multiplier a strip of its own"
            )
        others = sorted(set(self.flipped) - set(self.names))
        if others:
            raise RowsError(
                f"{self!r}: flips {', '.join(others)}, which it doesn't name"
            )

    @property
    def names(self) -> tuple[str, ...]:
        """The resistors, left to right."""
        return self.left + (self.right or ())

    def images(self) -> dict[str, str]:
        """Each resistor of a mirrored row and its mirror image."""
        if self.right is None:
            return {}
        found: dict[str, str] = {}
        for a, b in zip(self.left, reversed(self.right), strict=False):
            found[a], found[b] = b, a
        return found

    def __repr__(self) -> str:
        text = " ".join(self.left)
        if self.right is not None:
            text += " | " + " ".join(self.right)
        flipped = f", flipped={self.flipped!r}" if self.flipped else ""
        return f"resistors({text!r}, name={self.name!r}{flipped})"


def resistors(names: str, *, name: str, flipped: Collection[str] = ()) -> Resistors:
    """A row of the schematic's resistors for `Layout.place_rows`, as an
    item among its rows: ``names``, left to right, separated by spaces,
    with ``|``, the axis, between the halves of a mirrored row, which name
    as many each, the resistors at mirrored places mirror images; each
    resistor named once. ``flipped`` names those drawn with terminal b at
    the top: resistors("R1 | R2", name="loads"), resistors("R0 R1 R2",
    name="chain", flipped=("R1",)). A row string that isn't one, a name
    twice, and a flipped name that isn't the row's, are a RowsError."""
    call = f"resistors({names!r}, name={name!r})"
    if isinstance(flipped, str):
        raise RowsError(
            f"{call}: flipped is {flipped!r}; it names resistors, as "
            f"flipped=({flipped!r},)"
        )
    words = names.split()
    if any("|" in w and w != "|" for w in words):
        raise RowsError(f'{call}: "|", the axis, stands apart from the names')
    axes = words.count("|")
    if axes > 1:
        raise RowsError(f'{call}: it has {axes} axes; a row has at most one "|"')
    left = tuple(words[: words.index("|")]) if axes else tuple(words)
    right = tuple(words[words.index("|") + 1 :]) if axes else None
    return Resistors(left, right, name, tuple(flipped))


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
        if not self.names:
            raise RowsError(f"{self!r}: it names no capacitor; a row names one")
        if len(self.names) > 1:
            raise RowsError(
                f"{self!r}: it names {len(self.names)} capacitors; a row draws "
                "one capacitor, as Layout.capacitor does: put each in a row of "
                "its own"
            )
        if self.contacts not in ("left", "right"):
            raise RowsError(
                f"{self!r}: contacts is {self.contacts!r}; its bottom plate's cuts "
                'stand "left" or "right" of its top plates'
            )

    def images(self) -> dict[str, str]:
        """None: a row of one capacitor has no axis."""
        return {}

    def __repr__(self) -> str:
        return (
            f"capacitors({' '.join(self.names)!r}, name={self.name!r}, "
            f"contacts={self.contacts!r})"
        )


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
    call = f"capacitors({names!r}, name={name!r}, contacts={contacts!r})"
    words = names.split()
    if any("|" in w for w in words):
        raise RowsError(f'{call}: a row draws one capacitor, so it has no axis, "|"')
    if contacts not in ("left", "right"):
        raise RowsError(
            f"{call}: contacts is {contacts!r}; its bottom plate's cuts stand "
            '"left" or "right" of its top plates'
        )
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
    envelope; 0 for other rows. ``plan`` is a transistor row's as planned,
    which `building.build_mos` draws, and which a cell records for the
    source's distance to its taps' check to draw again; None for other
    rows.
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
    # Not compared: a plan is mutable, and the row is its placement.
    plan: planning.MosRow | None = field(default=None, compare=False)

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
class AtLeast:
    """A gap between two rows' envelopes of at least ``nm``, which a
    lowering whose constraints need more room widens to the least that they
    need, the rows' order and x kept (``at_least``, ``auto``); a gap given
    as a number of nm is pinned."""

    nm: int

    def __post_init__(self) -> None:
        nm = self.nm
        if not isinstance(nm, int) or isinstance(nm, bool) or nm < 0:
            raise RowsError(
                f"at_least({nm!r}): a gap is nonnegative integer nanometres"
            )

    def __repr__(self) -> str:
        return "auto" if self.nm == 0 else f"at_least({self.nm})"


def at_least(nm: int) -> AtLeast:
    """A gap of at least ``nm``, nonnegative integer nanometres, which the
    lowering widens as far as the routing needs (see ``AtLeast``)."""
    return AtLeast(nm)


# A gap as narrow as the rules between the rows let it be, which the
# lowering widens as far as the routing needs.
auto = AtLeast(0)

# A gap as Layout.place_rows takes it: pinned, in nm, or at least that.
Gap = int | AtLeast

# Where frames side by side are aligned (Layout.place_frames): their top
# rows' tops level, their bottom rows' bottoms, or the middles of the rails
# of the rows named, one in each frame, left to right.
Align = Literal["top", "bottom"] | tuple[str, ...]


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
        if not isinstance(self.name, str) or not re.fullmatch(
            r"[A-Za-z_]\w*", self.name
        ):
            raise RowsError(
                f"frame({self.name!r}): a frame's name is a letter or _, then "
                "letters, digits or _"
            )
        if not self.rows:
            raise RowsError(f"frame({self.name!r}): a frame holds one row or more")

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
class Reach:
    """The one rule between rows that keeps them together: row ``upper``'s
    offset is at most ``most`` nm above row ``lower``'s, so that a
    transistor row stays within the PDK's latch-up distance of the tap rows
    that hold it there (`taps.holds`): the row and the tap row that holds it
    alone, or the two tap rows that hold it together."""

    lower: str
    upper: str
    most: int
    reason: str


@dataclass(frozen=True)
class Apart:
    """Row ``upper``'s offset at least ``least`` nm above row ``lower``'s: a
    space between n-type diffusion and an n-well that a step of a row's
    latch-up limit needs (`StepReach`), as the reason says."""

    lower: str
    upper: str
    least: int
    reason: str


@dataclass(frozen=True)
class StepReach:
    """A step of a row's latch-up limit as the solve takes it (`Stepped`):
    the limit (nm), its reach (`Reach`), and the spaces from an n-well that
    it needs, each a difference of rows' offsets (`Apart`)."""

    limit: int
    reach: Reach
    apart: tuple[Apart, ...]


@dataclass(frozen=True)
class Stepped:
    """Transistor row ``row``, whose latch-up limit steps as the rows move
    apart: its steps, from the least limit up, one of which the solve takes
    (decisions/rows.md, "As a lowering spreads the rows, ...")."""

    row: str
    steps: tuple[StepReach, ...]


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


# A shape's bottom and top as frames side by side read them (`_edges`):
# each the row that sets it, by name, and how far above the row's offset it
# stands.
_Edges = tuple[tuple[str, int], tuple[str, int]]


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
    (see `lowering.lower`). It also gives the no-straddle layers zero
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
    (`stacking.least_apart`), which a lowering's discovery reads
    (decisions/authored_routing.md, "The lowering's input, the IR and the
    statements, ..."). ``edges`` gives each implant's, well's and guard
    ring's tap's bottom and top, which no row owns, by the row that sets it
    and how far above the row's offset it stands (`stacking.edged`,
    `_ring_edges`), which `facing` reads.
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
    edges: Mapping[Shape, _Edges] = MappingProxyType({})
    stepped: tuple[Stepped, ...] = ()

    @property
    def matched(self) -> frozenset[str]:
        """The pins whose metal is a matched device's strap, head or
        terminal (`NativeContact.matched`)."""
        return frozenset(c.name for r in self.rows for c in r.contacts if c.matched)

    @property
    def free(self) -> tuple[bool, ...]:
        """Which gaps, top to bottom, a lowering may widen."""
        return tuple(isinstance(g, AtLeast) for g in self.stated)

    @property
    def frames_free(self) -> tuple[bool, ...]:
        """Which gaps between the frames, left to right, a lowering may
        widen."""
        return tuple(isinstance(g, AtLeast) for g in self.frame_gaps)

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
        own: dict[str, list[int]] = {}
        for i, r in enumerate(self.rows):
            own.setdefault(r.frame, []).append(i)
        named = self.align if isinstance(self.align, tuple) else ()
        return tuple(
            own[f.name][0]
            if self.align == "top"
            else own[f.name][-1]
            if self.align == "bottom"
            else next(
                i for i in own[f.name] if self.rows[i].declaration.name == named[k]
            )
            for k, f in enumerate(self.frames)
        )

    @property
    def adjacent(self) -> tuple[tuple[int, int], ...]:
        """The rows of each gap of ``stated``, the one above and the one
        below it, by their index in ``rows``: each two neighbours of one
        frame, top to bottom, frame by frame."""
        return tuple(
            (i, i + 1)
            for i, (upper, lower) in enumerate(pairwise(self.rows))
            if upper.frame == lower.frame
        )

    def row(self, declaration: Native) -> NativeRow:
        """Resolve the actual declaration object; an equal copy is not owned here."""
        for row in self.rows:
            if row.declaration is declaration:
                return row
        raise RowsError(f"row {declaration.name!r} does not belong to this placement")

    @property
    def bbox(self) -> Rect:
        return Rect.bounding(s.rect for s in self.shapes)


def own_nets(
    rows: Sequence[Transistors | Taps], devices: Mapping[str, circuit_pb2.Mosfet]
) -> set[str]:
    """The nets of `rows`, whose metal may cross them where they are kept
    clear (`Cleared`): their devices' terminals and bulks (of `devices`),
    and their tap rows' nets."""
    nets = {row.net for row in rows if isinstance(row, Taps)}
    for row in rows:
        if isinstance(row, Transistors):
            for name in row.left + (row.right or ()):
                if name in devices:
                    m = devices[name]
                    nets |= {m.d, m.g, m.s, m.b}
    return nets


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
    draws ``resistors``, the schematic's, by name (`_resistor_row`), and a
    capacitor row ``capacitors`` (`_capacitor_row`). The transistors of
    ``matched``, the schematic's matched ones, have their cuts enclosed as
    the PDK asks for a matched transistor's (`mos.Group.matched`), and the
    rows that hold the members of ``current``, the schematic's matched
    groups that ask for the same current direction, are turned for it where
    turning them can (`planning.plan`). A gate's head holds two cuts at
    least, but on the nets of ``single``, those that the block states keep
    single cuts (`Layout.single_cuts`), one (`mos.mos_row`)."""
    try:
        return _place(
            tech,
            rows,
            devices,
            resistors,
            capacitors,
            gaps=gaps,
            stated=stated,
            rail_widths=rail_widths or {},
            matched=matched,
            current=current,
            single=single,
        )
    except (TechError, mos.MosError) as error:
        raise RowsError(str(error)) from error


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
    overlapping (`_clearance`), but at least the gap stated from the one
    before, envelope to envelope.
    ``gaps`` gives one between each two neighbouring frames, as `place`
    takes a gap between rows: ``auto``, ``at_least(n)``, which a lowering
    may widen, or a number of nm, pinned; omitted, every one is ``auto``.
    Where a lowering places the frames again (`Layout._widened`), ``at`` are
    each frame's gaps between its rows, and ``apart`` the gaps between the
    frames where its solve put them, the pinned too: each frame then stands
    there, refused where that breaks the gap stated before it or the rules
    between their shapes (`_checked_apart`). ``rail_widths``, by tap rows'
    names, unique across the frames as all rows' names are, ``matched`` and
    ``current`` are as `place` takes them, each frame's rows turned for
    ``current`` by what they hold, apart from the others'."""
    try:
        return _place_frames(
            tech,
            frames,
            devices,
            resistors,
            capacitors,
            gaps=gaps,
            align=align,
            rail_widths=rail_widths or {},
            at=at,
            apart=apart,
            matched=matched,
            current=current,
            single=single,
        )
    except (TechError, mos.MosError) as error:
        raise RowsError(str(error)) from error


# The implants that no rule spaces but that mustn't overlap: frames side by
# side keep them apart, as one frame's rows meet them halfway. Placed from
# envelope to envelope, which leave the rows' implants out, two frames'
# implants of two kinds could overlap where nothing else keeps them apart
# (on gf180mcuD an NMOS row's n+ reaches 0.23 um past its diffusion, a
# p-tap's p+ 0.16 um past its tap, which keep 0.28 um; on sky130A 0.125
# and 0.125 um against 0.27, none). It is defensive: in the frames tried,
# frame_cases' and an NMOS row facing another frame's p-tap, an implant of
# the same kind, or a well, faces within its rule's reach wherever one of
# the other kind does, and keeps them further apart (on gf180mcuD two NMOS
# rows' n+, 0.4 um apart, keep their diffusion 0.86 um apart), so that none
# of their placements is set by it.
_IMPLANTS = ("nplus", "pplus")


def _place_frames(
    tech: Tech,
    frames: Sequence[Frame],
    devices: Mapping[str, circuit_pb2.Mosfet],
    resistors: Mapping[str, circuit_pb2.PdkResistor],
    capacitors: Mapping[str, circuit_pb2.PdkCapacitor],
    *,
    gaps: Sequence[Gap],
    align: str | tuple[str, ...],
    rail_widths: Mapping[str, int],
    at: Sequence[Sequence[int]] | None,
    apart: Sequence[int] | None,
    matched: Collection[str] = (),
    current: Sequence[Collection[str]] = (),
    single: Collection[str] = (),
) -> NativeRows:
    """Validate and place frames side by side (see `place_frames`)."""
    if any(not isinstance(f, Frame) for f in frames):
        raise RowsError("place_frames accepts only frame(...) declarations")
    if len(frames) < 2:
        raise RowsError(
            "place_frames places two frames or more side by side; one frame's "
            "rows are place_rows's"
        )
    names = [f.name for f in frames]
    twice = sorted({n for n in names if names.count(n) > 1})
    if twice:
        raise RowsError(f"place_frames repeats frame name {twice[0]!r}")
    _unique_rows(frames)
    # Omitted, every gap is auto: as near as the rules let the frames be,
    # and as far apart as the routing needs.
    stated: tuple[Gap, ...] = tuple(gaps) if gaps else (auto,) * (len(frames) - 1)
    if len(stated) != len(frames) - 1:
        raise RowsError(
            "place_frames needs one gap between each two neighbouring frames, left "
            f"to right: {len(frames) - 1} for {len(frames)} frames, not {len(gaps)}"
        )
    for (a, b), gap in zip(pairwise(names), stated, strict=True):
        if isinstance(gap, AtLeast):
            continue
        if not isinstance(gap, int) or isinstance(gap, bool) or gap < 0:
            raise RowsError(
                f"place_frames: the gap between frames {a!r} and {b!r} is {gap!r}; "
                "a gap between frames is a nonnegative whole number of nm, pinned, "
                "or at least one (auto, at_least(n))"
            )
    named = _named(frames, align)
    taps = {r.name: f.name for f in frames for r in f.rows if isinstance(r, Taps)}
    for name in sorted(rail_widths):
        if name not in taps:
            raise RowsError(
                f"place_frames rail_widths names {name!r}, which is no tap row's name "
                f"({', '.join(sorted(taps)) or 'there are none'})"
            )
    if at is not None and len(at) != len(frames):
        raise RowsError("place_frames is placed again with one frame's gaps each")
    if apart is not None and len(apart) != len(stated):
        raise RowsError(
            "place_frames is placed again with one gap between each two frames"
        )
    placed: list[NativeRows] = []
    for k, f in enumerate(frames):
        placed.append(
            _place(
                tech,
                f.rows,
                devices,
                resistors,
                capacitors,
                gaps=at[k] if at is not None else f.gaps,
                stated=(
                    (f.gaps or (auto,) * (len(f.rows) - 1)) if at is not None else None
                ),
                rail_widths={n: w for n, w in rail_widths.items() if taps[n] == f.name},
                what=f"frame {f.name!r}",
                frame=f.name,
                index=k,
                matched=matched,
                current=current,
                single=single,
            )
        )
    least = tuple(g.nm if isinstance(g, AtLeast) else g for g in stated)
    first = placed[0]
    moved = [first]
    offsets = [0]
    middles = _rail_middles(tech, frames, placed, named, align)
    for k in range(1, len(placed)):
        native = placed[k]
        if middles:
            dy = (middles[0] - middles[k]) // 2
        elif align == "bottom":
            dy = first.rows[-1].envelope.y0 - native.rows[-1].envelope.y0
        else:
            dy = first.rows[0].envelope.y1 - native.rows[0].envelope.y1
        # The least gap from the frame before, envelope to envelope, and as
        # much more as the rules between the shapes of every frame before and
        # this one's ask, at the heights where they stand; or, placed again,
        # where a lowering's solve put it.
        start = _envelope(moved[-1].rows).x1 - _envelope(native.rows).x0
        if apart is not None:
            dx = start + apart[k - 1]
            between = f"frames {names[k - 1]!r} and {names[k]!r}"
            _checked_apart(
                tech, moved, _shifted(native, dx, dy), stated[k - 1], between
            )
        else:
            trial = _shifted(native, start + least[k - 1], dy)
            dx = tech.snap_up(start + least[k - 1] + _clearance(tech, moved, trial))
        moved.append(_shifted(native, dx, dy))
        offsets.append(dx)
    aligned: Align = named if named else "top" if align == "top" else "bottom"
    return _merged(frames, moved, offsets, stated, aligned, rail_widths)


def _checked_apart(
    tech: Tech, before: Sequence[NativeRows], native: NativeRows, gap: Gap, what: str
) -> None:
    """Refuse the frame ``native``, placed again where a lowering's solve
    put it, where its gap from the frame before it breaks the gap stated
    between them (``gap``) or the rules between its shapes and those of the
    frames ``before`` it (`_clearance`): one that the layout lets widen is
    at least its stated least and the required gap, and a pinned one the
    larger of the stated gap and the required gap (decisions/
    authored_routing.md, "Frames side by side are placed in the one solve,
    ...")."""
    apart = _envelope(native.rows).x0 - _envelope(before[-1].rows).x1
    stated = gap.nm if isinstance(gap, AtLeast) else gap
    at_stated = _shifted(native, stated - apart, 0)
    required = tech.snap_up(stated + _clearance(tech, before, at_stated))
    if apart < required or (not isinstance(gap, AtLeast) and apart != required):
        asks = "at least" if isinstance(gap, AtLeast) else "exactly"
        raise RowsError(
            f"{what} placed again {apart} nm apart, where the gap stated between "
            f"them, {gap}, and the rules between their shapes ask {asks} "
            f"{required} nm"
        )


def _named(frames: Sequence[Frame], align: object) -> tuple[str, ...]:
    """The rows that ``align`` names, one of each frame, left to right, or
    none where it is "top" or "bottom"; else a RowsError that says what
    ``align`` takes."""
    if align in ("top", "bottom"):
        return ()
    takes = (
        'frames are aligned at their top rows\' tops, "top", at their bottom '
        'rows\' bottoms, "bottom", or at the rails of named rows, one in each '
        'frame, left to right (align=("ground", "rz"))'
    )
    if not isinstance(align, tuple) or not all(isinstance(n, str) for n in align):
        raise RowsError(f"place_frames align={align!r}: {takes}")
    if len(align) != len(frames):
        raise RowsError(
            f"place_frames align={align!r} names {len(align)} rows for "
            f"{len(frames)} frames: {takes}"
        )
    for name, f in zip(align, frames, strict=True):
        rows = [getattr(r, "name", None) for r in f.rows]
        if name not in rows:
            raise RowsError(
                f"place_frames align={align!r}: frame {f.name!r} has no row "
                f"{name!r} (its rows are {', '.join(str(r) for r in rows)}): {takes}"
            )
    return align


def _rail_width(tech: Tech, stated: int, matched: bool, least: int) -> int:
    """How tall a tap's rail is drawn: as `stated`, else `least`, the least
    that holds its contacts and a via's pad, but where it is on a `matched`
    group's net no less than holds as many rows of a first via's cuts at the
    PDK's figure for a matched device's cuts (`Tech.matched_enclosure`) as
    of another via's at the layers' own enclosure
    (`primitives.array_inset`): 0.50 um for the least on gf180mcuD and
    1.02 um for a stated 0.9 um, and a height that holds them already as it
    is, an even number of grid steps."""
    if not matched:
        return stated
    via1 = tech.cut_between("m1", tech.conductors[tech.conductors.index("m1") + 1])
    layers = ["m1", via1.above]
    figures = {layer: tech.matched_enclosure(layer, via1.name) for layer in layers}
    own = primitives.array_inset(tech, via1.name, layers)
    held = primitives.array_inset(tech, via1.name, layers, figures)
    if held <= own:
        return stated
    height = stated or least
    pitch = via1.size_nm + via1.space_nm
    rows = max(1, (height - 2 * own + via1.space_nm) // pitch)
    if (height - 2 * held + via1.space_nm) // pitch >= rows:
        return stated
    need = rows * via1.size_nm + (rows - 1) * via1.space_nm + 2 * held
    step = 2 * tech.grid
    return -(-need // step) * step


def _tap_row(
    tech: Tech,
    placeholder: mos.Row,
    declaration: Taps,
    x0: int,
    x1: int,
    rail_widths: Mapping[str, int],
    matched: bool,
) -> mos.Row:
    """The tap row of `declaration` from x0 to x1, in place of the
    `placeholder` that `building.upright` drew for it: as many rows of
    contacts as it states, and its rail as tall as it states, or the
    legacy `rail_widths` does, else the least that holds its contacts and
    a via's pad, but on a `matched` group's net as tall as `_rail_width`
    asks. A tap of a width (`tap_width`) is at least that tall, with as
    many rows of contacts as fit in it."""
    rows = declaration.contact_rows
    height = tap_width(tech, declaration)
    if height:
        rows = max(rows, mos.contact_rows_within(tech, height))
    least = mos.tap_row(
        tech,
        placeholder.kind,
        placeholder.net,
        x0,
        x1,
        contact_rows=rows,
        height=height,
    )
    assert least.rail is not None
    stated = (
        declaration.rail_width
        if declaration.rail_width is not None
        else rail_widths.get(declaration.name, 0)
    )
    width = _rail_width(tech, stated, matched, least.rail.height)
    if not width:
        return least
    return mos.tap_row(
        tech,
        placeholder.kind,
        placeholder.net,
        x0,
        x1,
        width,
        contact_rows=rows,
        height=height,
    )


def _holes(tech: Tech, planned: Sequence[PlannedRow]) -> None:
    """A RowsError for a ring of an n-well's taps around a ring of the
    substrate's on a PDK whose deck allows no hole in an n-well but over a
    deep n-well (`LayoutRules.nwell_hole_rule`, SKY130's nwell.6): its
    n-well is an annulus, whose hole the deck refuses."""
    rule = tech.rules.nwell_hole_rule
    if not rule:
        return
    for row in planned:
        if isinstance(row, planning.TapRow) and row.around and row.kind == "ntap":
            raise RowsError(
                located(
                    row.source,
                    f"ring {row.ring!r}, of an n-well's taps on {row.net}, "
                    f"surrounds ring {row.around!r} of the substrate's, which "
                    f"needs an n-well with a hole in it, and {tech.name}'s deck "
                    f"allows a hole in an n-well only over a deep n-well "
                    f"({rule}): leave the second ring out on {tech.name}",
                )
            )


def tap_width(tech: Tech, declaration: Taps) -> int:
    """The least width that a tap row of `declaration` is drawn at across
    its length, 0 for what its contacts need: its own (`Taps.width`), and,
    of a ring around a ring, at least the PDK's width for a second ring
    (`LayoutRules.second_ring`, GF180MCU's IO.2 and IO.4), which its
    columns take too."""
    width = declaration.width or 0
    if declaration.around and tech.rules.HasField("second_ring"):
        width = max(width, tech.rules.second_ring.width_nm)
    return width


def _rail_middles(
    tech: Tech,
    frames: Sequence[Frame],
    placed: Sequence[NativeRows],
    named: Sequence[str],
    align: object,
) -> list[int]:
    """Twice the middle of each frame's named row's rail across y, as
    placed alone, left to right; none where the frames align at their top
    or bottom rows. A RowsError where a named row has no rail, or where two
    middles can't stand level on the grid, their rails' heights differing
    by an odd number of grid steps."""
    middles: list[int] = []
    heights: list[str] = []
    for name, f, native in zip(named, frames, placed, strict=False):
        (row,) = [r for r in native.rows if r.declaration.name == name]
        if row.rail is None:
            raise RowsError(
                f"place_frames align={align!r}: row {name!r} of frame {f.name!r} "
                "has no rail; frames align at named rows' rails, a tap row's or "
                "a resistor row's tap's"
            )
        rail = row.rail.shape.rect
        middles.append(rail.y0 + rail.y1)
        heights.append(f"{name}'s {rail.height} nm")
    if any((m - middles[0]) % (2 * tech.grid) for m in middles):
        raise RowsError(
            f"place_frames align={align!r}: the rails' middles can't stand level "
            f"on the {tech.grid} nm grid, the rails being {', '.join(heights)} "
            "tall: make a tap row's a grid step taller or shorter (rail_width)"
        )
    return middles


def _envelope(rows: Sequence[NativeRow]) -> Rect:
    """The box of ``rows``' envelopes."""
    return Rect.bounding(r.envelope for r in rows)


def _clearance(tech: Tech, left: Sequence[NativeRows], right: NativeRows) -> int:
    """How far the frame ``right`` must move right to keep the rules from
    the frames ``left`` of it (`facing`): shapes nearer each other across y
    than their space keep it across x; a MIM capacitor's top plate's
    projection is kept from metal of its layer that overlaps it, but where
    the metal encloses it whole."""
    need = 0
    for f in facing(tech, left, right):
        if f.plate:
            plate, metal = (f.left, f.right) if f.plate == "left" else (f.right, f.left)
            if not plate.overlaps(metal) or metal.contains(plate):
                continue
        elif not f.faces():
            continue
        need = max(need, f.need)
    return need


@dataclass(frozen=True)
class Facing:
    """Two shapes of frames side by side that placement keeps apart
    (`facing`): ``left``, of an earlier frame, and ``right``, of a later
    one, as they stand, each between its edges, an implant's halfway edge
    at the farther row's reach; the ``space`` that they keep, across y, within
    which they face each other, and across x, the later right of the
    earlier; each one's bottom and top as the frames' rows move apart, by
    the row that each moves with and how far above the row's offset it
    stands (``left_edges``, ``right_edges``, `_edges`); and, for a MIM
    capacitor's top plate's projection against metal of its layer, which
    of the two the projection is (``plate``), which the metal keeps by
    enclosing it whole too."""

    left: Rect
    right: Rect
    space: int
    left_edges: tuple[tuple[str, int], tuple[str, int]]
    right_edges: tuple[tuple[str, int], tuple[str, int]]
    plate: Literal["", "left", "right"] = ""

    @property
    def need(self) -> int:
        """How far right of the left shape the right one's frame stands it
        where they keep apart across: from where they stand, the distance
        that it moves the right one right."""
        return self.left.x1 + self.space - self.right.x0

    def faces(self) -> bool:
        """Whether the two face each other across y where they stand,
        nearer than their space."""
        a, b, space = self.left, self.right, self.space
        return b.y0 < a.y1 + space and a.y0 < b.y1 + space


def facing(
    tech: Tech, left: Sequence[NativeRows], right: NativeRows, nearer: int = 0
) -> list[Facing]:
    """Every two shapes, one of a frame of ``left`` and one of ``right``,
    which stands right of them, that placement keeps apart, whose need
    across (`Facing.need`) exceeds ``nearer``: by the rules' space between
    their layers (`spacing.obstacles_of`), implants and wells among them,
    and a MIM capacitor's top plate's projection kept from metal of its
    layer; by a passive row's drawing's clearance, which the other frames'
    shapes keep from its envelope, as rows above and below it keep it
    (`stacking`), the descriptors giving no rules between its markers and
    other layers; and by n+ and p+ implants not overlapping, which no rule
    spaces. Only shapes within reach of each other across are paired: a
    shape left of the other by more than the largest space between their
    layers, less ``nearer``, can't face it across."""
    found: list[Facing] = []
    right_sides = _sides(tech, right)
    for frame in left:
        found += _facing_sides(tech, _sides(tech, frame), right_sides, nearer)
        found += _facing_passives(frame, right, nearer)
    return found


@dataclass(frozen=True)
class _Side:
    """A frame's shapes as `facing` reads them: each obstacle, and each of
    its implants, with its edges (`_edges`) and its rectangle between them
    where the rows stand (`_read`)."""

    obstacles: tuple[tuple[Obstacle, _Edges, Rect], ...]
    implants: tuple[tuple[Shape, _Edges, Rect], ...]


def _sides(tech: Tech, native: NativeRows) -> _Side:
    """``native``'s shapes, a frame's, as `facing` reads them, a top
    plate's projection between the plate's edges."""
    offsets = {r.declaration.name: r.offset for r in native.rows}

    def read(o: Obstacle) -> tuple[_Edges, Rect]:
        shape = _projected(tech, native, o) if o.plate else o.shape
        return _read(native, offsets, shape)

    return _Side(
        tuple((o, *read(o)) for o in obstacles_of(tech, list(native.shapes))),
        tuple(
            (s, *_read(native, offsets, s))
            for s in native.shapes
            if s.layer in _IMPLANTS
        ),
    )


def _projected(tech: Tech, native: NativeRows, plate: Obstacle) -> Shape:
    """The top plate of ``native``'s whose projection onto a no-straddle
    layer ``plate`` is (`plate_obstacles`)."""
    return next(
        s
        for s in native.shapes
        if s.rect == plate.shape.rect
        and s.net == plate.shape.net
        and any(
            s.layer == rules.plate and plate.shape.layer in rules.no_straddle
            for rules in tech.rules.capacitors
        )
    )


def _read(
    native: NativeRows, offsets: Mapping[str, int], shape: Shape
) -> tuple[_Edges, Rect]:
    """``shape``'s edges (`_edges`), and its rectangle between them where
    the rows stand at their ``offsets``, by name: the one that the rules
    between frames read, an implant's halfway edge at the farther row's
    reach."""
    edges = _edges(native, shape)
    (low, bottom), (high, top) = edges
    r = shape.rect
    return edges, Rect(
        r.x0, offsets.get(low, 0) + bottom, r.x1, offsets.get(high, 0) + top
    )


def _edges(native: NativeRows, shape: Shape) -> _Edges:
    """``shape``'s bottom and top, of a frame's (``native``), as the frame's
    rows move apart: each the row that sets it and how far above the row's
    offset it stands (decisions/authored_routing.md, "Frames side by side
    are placed in the one solve, ..."). A shape that a row owns moves with
    it; an implant, a well or a guard ring's tap has the edges that
    stacking and the rings give it (``NativeRows.edges``): the rows that
    its run ends at, the farther row's reach where it meets the other
    implant halfway, the row whose gate contacts cut it, and a ring's tap
    rows where its columns cut it or it is the ring's. A shape with
    neither is refused rather than read from where it stands."""
    r = shape.rect
    owner = native.owners.get(shape)
    if owner is not None:
        offset = next(
            row.offset for row in native.rows if row.declaration.name == owner
        )
        return (owner, r.y0 - offset), (owner, r.y1 - offset)
    known = native.edges.get(shape)
    if known is None:
        raise AssertionError(f"no row owns {shape} or sets its edges")
    return known


def _facing_sides(tech: Tech, left: _Side, right: _Side, nearer: int) -> list[Facing]:
    """The pairs of `facing` that the rules between their layers keep
    apart, and the implants'."""
    found: list[Facing] = []
    by_layer: dict[str, list[tuple[Obstacle, _Edges, Rect]]] = {}
    plates: list[tuple[Obstacle, _Edges, Rect]] = []
    for item in right.obstacles:
        o = item[0]
        (plates if o.plate else by_layer.setdefault(o.shape.layer, [])).append(item)
    for items in by_layer.values():
        items.sort(key=lambda item: item[2].x0)
    starts = {layer: [r.x0 for _, _, r in items] for layer, items in by_layer.items()}
    widest = {
        layer: max(o.space for o, _, _ in items) for layer, items in by_layer.items()
    }
    for o, rows, a in left.obstacles:
        if o.plate:
            for other, other_rows, b in right.obstacles:
                if (
                    not other.plate
                    and other.shape.layer == o.shape.layer
                    and a.x1 - b.x0 > nearer
                ):
                    found.append(Facing(a, b, 0, rows, other_rows, "left"))
            continue
        for layer, items in by_layer.items():
            between = layer_space(tech, o.shape.layer, layer)
            same = layer == o.shape.layer
            if not between and not same:
                continue
            most = max(between, o.space, widest[layer]) if same else between
            if not most:
                continue
            # Only those that start left of where the largest space reaches.
            for other, other_rows, b in items[
                : bisect_left(starts[layer], a.x1 + most - nearer)
            ]:
                space = max(between, o.space, other.space) if same else between
                if space and a.x1 + space - b.x0 > nearer:
                    found.append(Facing(a, b, space, rows, other_rows))
        for other, other_rows, b in plates:
            if other.shape.layer == o.shape.layer and a.x1 - b.x0 > nearer:
                found.append(Facing(a, b, 0, rows, other_rows, "right"))
    for s, rows, a in left.implants:
        for t, other_rows, b in right.implants:
            if t.layer != s.layer and a.x1 - b.x0 > nearer:
                found.append(Facing(a, b, 0, rows, other_rows))
    return found


def _envelope_edges(row: NativeRow) -> _Edges:
    """A row's envelope's bottom and top, which move with it."""
    name = row.declaration.name
    return (name, row.envelope.y0 - row.offset), (name, row.envelope.y1 - row.offset)


def _facing_passives(left: NativeRows, right: NativeRows, nearer: int) -> list[Facing]:
    """The pairs of `facing` that a passive row's drawing's clearance keeps
    apart, its envelope from the other frame's shapes, each where its edges
    put it (`_read`)."""
    found: list[Facing] = []
    ats = [{r.declaration.name: r.offset for r in n.rows} for n in (left, right)]
    for row in left.rows:
        for s in right.shapes if row.clearance else ():
            edges, b = _read(right, ats[1], s)
            if row.envelope.x1 + row.clearance - b.x0 > nearer:
                found.append(
                    Facing(row.envelope, b, row.clearance, _envelope_edges(row), edges)
                )
    for row in right.rows:
        for s in left.shapes if row.clearance else ():
            edges, a = _read(left, ats[0], s)
            if a.x1 + row.clearance - row.envelope.x0 > nearer:
                found.append(
                    Facing(a, row.envelope, row.clearance, edges, _envelope_edges(row))
                )
    return found


def _shifted(native: NativeRows, dx: int, dy: int) -> NativeRows:
    """``native``, every shape, contact, pin and bound moved by ``dx``
    across and ``dy`` up, each row's offset ``dy`` higher."""

    def shape(s: Shape) -> Shape:
        return Shape(s.layer, s.rect.moved(dx, dy), s.net)

    def contact(c: NativeContact) -> NativeContact:
        return replace(c, shape=shape(c.shape), region=c.region.moved(dx, dy))

    rows = tuple(
        replace(
            r,
            active=r.active.moved(dx, dy),
            envelope=r.envelope.moved(dx, dy),
            contacts=tuple(contact(c) for c in r.contacts),
            rail=None if r.rail is None else contact(r.rail),
            offset=r.offset + dy,
            tap_distance=r.tap_distance and r.tap_distance.moved(dx, dy),
        )
        for r in native.rows
    )
    return replace(
        native,
        rows=rows,
        shapes=tuple(shape(s) for s in native.shapes),
        pins=MappingProxyType({n: shape(s) for n, s in native.pins.items()}),
        objects=MappingProxyType(
            {n: rect.moved(dx, dy) for n, rect in native.objects.items()}
        ),
        owners=MappingProxyType({shape(s): r for s, r in native.owners.items()}),
        rings=tuple(ring.moved(dx, dy) for ring in native.rings),
        edges=MappingProxyType({shape(s): e for s, e in native.edges.items()}),
    )


def _merged(
    frames: Sequence[Frame],
    placed: Sequence[NativeRows],
    offsets: Sequence[int],
    gaps: tuple[Gap, ...],
    align: Align,
    rail_widths: Mapping[str, int],
) -> NativeRows:
    """The frames ``placed`` side by side, moved right by ``offsets``, as
    one placement."""
    rows = tuple(r for native in placed for r in native.rows)
    fingers: Counter[str] = Counter()
    for native in placed:
        fingers.update(native.fingers)

    def merged(attribute: str) -> MappingProxyType:
        found: dict[object, object] = {}
        for native in placed:
            found.update(getattr(native, attribute))
        return MappingProxyType(found)

    between = tuple(
        _envelope(b.rows).x0 - _envelope(a.rows).x1 for a, b in pairwise(placed)
    )
    where = f"their {align} rows' {align}s"
    if isinstance(align, tuple):
        where = f"the middles of rows {', '.join(align)}'s rails"
    lines = [
        f"Native frames, left to right, aligned at {where}; "
        f"gaps between them (nm): {between}, stated as {gaps}:"
    ]
    for f, native, dx in zip(frames, placed, offsets, strict=True):
        lines.append(f"frame {f.name!r}, its axis at x = {dx / 1000:g} um:")
        lines.append(_described(native.rows, native.stated, rail_widths, indent="  "))
    return NativeRows(
        rows,
        tuple(s for native in placed for s in native.shapes),
        MappingProxyType(dict(fingers)),
        building.gathered([d for native in placed for d in native.dummies]),
        merged("pins"),
        merged("objects"),
        "\n".join(lines),
        merged("object_layers"),
        merged("anchors"),
        merged("owners"),
        tuple(reach for native in placed for reach in native.reaches),
        tuple(g for native in placed for g in native.stated),
        MappingProxyType(dict(rail_widths)),
        merged("strips"),
        merged("plates"),
        merged("object_spaces"),
        tuple(
            NativeFrame(
                f.name,
                tuple(r.declaration.name for r in native.rows),
                dx,
                _envelope(native.rows),
                Rect.bounding(s.rect for s in native.shapes),
                native.shapes,
            )
            for f, native, dx in zip(frames, placed, offsets, strict=True)
        ),
        gaps,
        align,
        tuple(ring for native in placed for ring in native.rings),
        tuple(g for native in placed for g in native.least),
        merged("edges"),
        tuple(s for native in placed for s in native.stepped),
    )


def _described(
    rows: Sequence[NativeRow],
    stated: Sequence[Gap],
    rail_widths: Mapping[str, int],
    indent: str = "",
) -> str:
    """One frame's rows, top to bottom, where they are across the rows (and
    across the frames, where several stand side by side), and their gaps,
    as placed and as stated."""
    framed = any(r.frame for r in rows)
    lines = [
        f"{r.declaration!r}: active "
        + (
            f"x = {r.active.x0 / 1000:g} to {r.active.x1 / 1000:g} um, "
            if framed
            else ""
        )
        + f"y = {r.active.y0 / 1000:g} to {r.active.y1 / 1000:g} um"
        + (f"; {r.tap_distance.describe()}" if r.tap_distance is not None else "")
        for r in rows
    ]
    tail: list[str] = []
    if any(isinstance(g, AtLeast) for g in stated):
        placed = tuple(
            upper.envelope.y0 - lower.envelope.y1 for upper, lower in pairwise(rows)
        )
        tail.append(f"gaps (nm): {placed}, stated as ({', '.join(map(repr, stated))})")
    else:
        tail.append(f"minimum gaps (nm): {tuple(stated)}")
    widths = {
        n: w
        for n, w in rail_widths.items()
        if any(r.declaration.name == n for r in rows)
    }
    widths.update(
        (r.declaration.name, r.declaration.rail_width)
        for r in rows
        if isinstance(r.declaration, Taps) and r.declaration.rail_width is not None
    )
    if widths:
        tail.append(f"rail widths (nm): {dict(sorted(widths.items()))}")
    return "\n".join(indent + line for line in lines) + "".join(
        "\n" + indent + line for line in tail
    )


def _place(
    tech: Tech,
    rows: Sequence[Native],
    devices: Mapping[str, circuit_pb2.Mosfet],
    resistors: Mapping[str, circuit_pb2.PdkResistor],
    capacitors: Mapping[str, circuit_pb2.PdkCapacitor],
    *,
    gaps: Sequence[Gap],
    stated: Sequence[Gap] | None,
    rail_widths: Mapping[str, int],
    what: str = "place_rows",
    frame: str = "",
    index: int = 0,
    matched: Collection[str] = (),
    current: Sequence[Collection[str]] = (),
    single: Collection[str] = (),
) -> NativeRows:
    """Validate and construct native geometry before Layout emits any shapes:
    the rows of one frame, named ``frame``, the ``index``th of them, where
    several stand side by side (`place_frames`), else "", its messages
    saying ``what`` placed them."""
    names: set[str] = set()
    for row in rows:
        if not isinstance(row, (Transistors, Taps, Resistors, Capacitors)):
            raise RowsError(
                f"{what} accepts only named row(...), tap(...), "
                "resistors(...) and capacitors(...) declarations"
            )
        if not re.fullmatch(r"[A-Za-z0-9_]+", row.name):
            raise RowsError(
                f"{what} requires each row and tap to have a name of letters, digits or '_'"
            )
        if row.name in names:
            raise RowsError(f"{what} repeats row name {row.name!r}")
        names.add(row.name)
        if isinstance(row, Transistors) and row.sd is None:
            raise RowsError(f"row {row.name!r}: {what} requires sd='up' or sd='down'")
    # The rows of transistors and taps, which the rows' own rules check, and
    # the passive rows, which are drawn apart and stacked among them.
    cells = [row for row in rows if not isinstance(row, PassiveRow)]
    passive = [row for row in rows if isinstance(row, PassiveRow)]
    drawn_twice = sorted(
        {n for r in passive for n in r.names if sum(n in p.names for p in passive) > 1}
    )
    if drawn_twice:
        raise RowsError(
            f"{what} draws {', '.join(drawn_twice)} in two passive rows; a "
            "resistor or a capacitor is drawn once"
        )
    # The rows of transistors and taps, by index from the top, above which a
    # passive row stands between them and the one before: outside wells, it
    # ends a well's run, as it is drawn, so that the rows' rules about wells
    # and taps hold of the wells drawn (`checking`).
    breaks: set[int] = set()
    seen = 0
    for row in rows:
        if not isinstance(row, PassiveRow):
            seen += 1
        elif 0 < seen < len(cells):
            breaks.add(seen)
    if cells or not passive:
        problems = checking.native_problems(cells, devices, breaks=breaks)
        if problems:
            raise DeclarationError.invalid_native(rows, cells, problems, frame, index)
    # The same, bottom up, as the placed rows are: above the row below.
    rising = {len(cells) - k for k in breaks}
    if gaps and len(gaps) != len(rows) - 1:
        raise RowsError(
            f"{what} needs one gap per adjacent row pair, from top to bottom"
        )
    if any(
        not isinstance(g, AtLeast)
        and (not isinstance(g, int) or isinstance(g, bool) or g < 0)
        for g in gaps
    ):
        raise RowsError(
            f"{what} gaps must be nonnegative integer nanometres, or at_least "
            "them (auto, at_least(n))"
        )
    taps = {row.name for row in rows if isinstance(row, Taps)}
    for name, width in sorted(rail_widths.items()):
        if name not in taps:
            raise RowsError(
                f"{what} rail_widths names {name!r}, which is no tap row's name "
                f"({', '.join(sorted(taps)) or 'there are none'})"
            )
        if not isinstance(width, int) or isinstance(width, bool) or width <= 0:
            raise RowsError(
                f"{what} rail_widths gives {name!r} {width!r}: a rail's width is "
                "a whole number of nanometres"
            )
        declaration = next(r for r in rows if r.name == name)
        assert isinstance(declaration, Taps)
        if declaration.rail_width is not None:
            raise RowsError(
                f"{declaration!r}: rail_width is also given by {what}'s "
                "rail_widths; state a tap row's width once, on tap(...)"
            )
    # Omitted, every gap is auto: as near as the rules let the rows be, and
    # as far apart as the routing needs.
    given = tuple(gaps) if gaps else (auto,) * (len(rows) - 1)
    actual_gaps = tuple(g.nm if isinstance(g, AtLeast) else g for g in given)
    stated = tuple(stated) if stated is not None else given
    planned: list[PlannedRow] = []
    built_cells: list[mos.Row] = []
    plans: dict[str, planning.MosRow] = {}
    if cells:
        device_image, net_image = mirroring.mirror_map(cells, devices)
        planned = planning.plan(
            cells, devices, net_image, device_image, matched, current
        )
        _holes(tech, planned)
        built_cells = building.facing(planned, building.upright(tech, planned, single))
        plans = {
            declaration.name: plan
            for plan, declaration in zip(planned, reversed(cells), strict=True)
            if isinstance(plan, planning.MosRow)
        }
        # The taps span the transistor rows and their butted taps, not the 1 um
        # placeholders that building.upright makes for them from x = 0, which
        # would reach further right than left of a mirrored row narrower than
        # that.
        rows_only = [r for r in built_cells if r.rail is None] or built_cells
        left = min(r.extent.x0 for r in rows_only)
        right = max(r.extent.x1 for r in rows_only)
        # built is bottom up, the rows top down; a tap's rail as tall as its
        # declaration (or the legacy rail_widths input) states, and on the net
        # of a matched group's strap at least as tall as the pad of a first via
        # above it, where the PDK holds a matched device's cuts: its vias stand
        # on the device's metal, as the routing joins the strap to the rail.
        matched_nets = {t.net for r in built_cells for t in r.terminals if t.matched}
        built_cells = [
            _tap_row(
                tech,
                r,
                declaration,
                tech.snap_down(left),
                tech.snap_up(right),
                rail_widths,
                r.net in matched_nets,
            )
            if isinstance(declaration, Taps)
            else r
            for r, declaration in zip(built_cells, reversed(cells), strict=True)
        ]
        built_cells, columns = _ringed(
            tech, cells, built_cells, rail_widths, matched_nets
        )
    else:
        columns = {}
    drawings: dict[str, passives.Drawing] = {}
    # The space that other shapes on a capacitor's bottom plate's layer keep
    # from its row's bound, by the row's name and the layer.
    spaces: dict[str, dict[str, int]] = {}
    for r in passive:
        if isinstance(r, Resistors):
            drawings[r.name] = _resistor_row(tech, r, resistors, matched)
        else:
            drawings[r.name], bottom = _capacitor_row(tech, r, capacitors)
            spaces[r.name] = {bottom: drawings[r.name].clearance}
            spaces[r.name].update(
                {
                    o.shape.layer: 0
                    for o in plate_obstacles(tech, drawings[r.name].shapes)
                }
            )
    # Bottom up, as the rows are stacked: each row's drawing.
    mos_rows = iter(built_cells)
    built: list[mos.Row | passives.Drawing] = [
        drawings[r.name] if isinstance(r, PassiveRow) else next(mos_rows)
        for r in reversed(rows)
    ]
    offsets = stacking.native_offsets(tech, built, tuple(reversed(actual_gaps)))
    placed = [
        _moved(r, dy) if isinstance(r, passives.Drawing) else building.shifted(r, 0, dy)
        for r, dy in zip(built, offsets, strict=True)
    ]
    placed_cells = [r for r in placed if isinstance(r, mos.Row)]
    held = check_distances(tech, planned, placed_cells, drawing(tech, placed), rising)
    reaches, stepped = _least_limits(
        tech, planned, built, rising, [r.name for r in reversed(cells)], offsets, held
    )
    cell_names = [r.name for r in reversed(cells)]
    measured = {
        cell_names[h.row]: TapDistance(
            h.actual, h.limit, tuple(cell_names[j] for j in h.sides)
        )
        for h in held
    }
    pins: dict[str, Shape] = {}
    objects: dict[str, Rect] = {}
    object_layers: dict[str, tuple[str, ...]] = {}
    anchors: dict[str, str] = {}
    owners: dict[Shape, str] = {}
    native: list[NativeRow] = []
    for declaration, drawn, offset in zip(
        rows, reversed(placed), reversed(offsets), strict=True
    ):
        name = declaration.name
        if isinstance(drawn, passives.Drawing):
            assert isinstance(declaration, PassiveRow)
            native.append(
                _passive_row(
                    tech,
                    declaration,
                    drawn,
                    offset,
                    pins,
                    objects,
                    object_layers,
                    anchors,
                    owners,
                    frame,
                )
            )
            continue
        assert not isinstance(declaration, PassiveRow)
        owners.update(dict.fromkeys(drawn.shapes, name))
        contacts: list[NativeContact] = []
        for i, terminal in enumerate(
            sorted(drawn.terminals, key=lambda t: (t.side, t.net, t.strap.cx))
        ):
            key = f"{name}.{terminal.net}.{terminal.side}.{i}"
            try:
                window, support = vertical_window(
                    key, Shape("m1", terminal.strap, terminal.net), drawn.shapes, tech
                )
            except CellError as error:
                raise RowsError(str(error)) from error
            assert terminal.side in ("gate", "sd")
            contact = NativeContact(
                key,
                window,
                support,
                terminal.side,
                terminal.strap.cy > drawn.active.cy,
                terminal.matched,
            )
            contacts.append(contact)
            pins[key] = window
            objects["native." + key] = support
            anchors[key] = anchors["native." + key] = name
        rail = None
        if drawn.rail is not None:
            key = name + ".rail"
            rail = NativeContact(
                key, Shape("m1", drawn.rail, drawn.net), drawn.rail, "rail", None
            )
            pins[key] = rail.shape
            objects[rail.obstacle] = drawn.rail
            anchors[key] = anchors[rail.obstacle] = name
        objects["row." + name] = drawn.active
        anchors["row." + name] = name
        # The row's own layers, which its shapes conduct on or join: not its
        # wells and implants, which no routing layer keeps a space from.
        object_layers["row." + name] = _own_layers(tech, drawn.shapes)
        _metal(name, drawn.shapes, objects, anchors)
        extent = Rect.bounding(s.rect for s in drawn.shapes)
        native.append(
            NativeRow(
                declaration,
                drawn.active,
                Rect(extent.x0, drawn.bottom, extent.x1, drawn.top),
                tuple(sorted(contacts, key=lambda c: (c.shape.rect.cx, c.name))),
                rail,
                frozenset(own_nets((declaration,), devices)),
                offset,
                frame,
                tap_distance=measured.get(name),
                plan=plans.get(name),
            )
        )
    placed_rings = _rings(tech, cells, placed_cells, columns, owners)
    implants = stacking.edged(
        tech,
        placed,
        [_ring_columns(tech, r, columns, cells, placed_cells) for r in placed_rings],
        [
            _second(ring, placed_rings, cells, placed_cells)
            for ring in placed_rings
            if ring.around
        ],
    )
    shapes = (
        tuple(s for r in placed for s in r.shapes)
        + tuple(s for ring in placed_rings for s in ring.shapes)
        + tuple(s for s, _ in implants)
    )
    fingers: Counter[str] = Counter()
    for drawn in placed_cells:
        fingers.update(drawn.fingers)
    strips = {
        n: resistors[n].multiplier
        for r in passive
        if isinstance(r, Resistors)
        for n in r.names
    }
    plates = {
        n: capacitors[n].multiplier
        for r in passive
        if isinstance(r, Capacitors)
        for n in r.names
    }
    description = "Native rows (top to bottom):\n" + _described(
        native, stated, rail_widths
    )
    return NativeRows(
        tuple(native),
        shapes,
        MappingProxyType(dict(fingers)),
        building.gathered([d for r in placed_cells for d in r.dummies]),
        MappingProxyType(pins),
        MappingProxyType(objects),
        description,
        MappingProxyType(object_layers),
        MappingProxyType(anchors),
        MappingProxyType(owners),
        reaches,
        stated,
        MappingProxyType(dict(rail_widths)),
        MappingProxyType(strips),
        MappingProxyType(plates),
        MappingProxyType(
            {"row." + n: MappingProxyType(by) for n, by in spaces.items()}
        ),
        rings=tuple(placed_rings),
        least=tuple(reversed(stacking.least_apart(tech, built))),
        stepped=stepped,
        edges=_drawn_edges(
            [*implants, *_ring_edges(placed_rings, cells, placed_cells)],
            placed,
            rows,
            offsets,
        ),
    )


def _drawn_edges(
    implants: Sequence[tuple[Shape, tuple[stacking.Edge, stacking.Edge]]],
    placed: Sequence[stacking.Stacked],
    rows: Sequence[Native],
    offsets: Sequence[int],
) -> MappingProxyType[Shape, _Edges]:
    """Each of ``implants``' edges (`stacking.edged`), and a guard ring's
    taps' (`_ring_edges`), by the row that sets it, by name, and how far
    above the row's offset it stands, the rows ``placed`` bottom up at
    ``offsets``, ``rows`` their declarations top down."""
    at = {
        id(r): (d.name, dy)
        for r, d, dy in zip(placed, reversed(rows), offsets, strict=True)
    }

    def edge(e: stacking.Edge) -> tuple[str, int]:
        name, dy = at[id(e.row)]
        return name, e.y - dy

    return MappingProxyType({s: (edge(low), edge(high)) for s, (low, high) in implants})


def _ring_taps(cells: Sequence[CellRow]) -> dict[str, tuple[int, int]]:
    """Each guard ring's top and bottom tap rows, by its name, by their
    index in `cells`, from the top, as stated: a ring around a ring after
    the rest, as its columns stand beside that ring's."""
    at: dict[str, list[int]] = {}
    outer: set[str] = set()
    for k, row in enumerate(cells):
        if isinstance(row, Taps) and row.ring:
            at.setdefault(row.ring, []).append(k)
            if row.around:
                outer.add(row.ring)
    found = {name: (k[0], k[-1]) for name, k in at.items()}
    return dict(sorted(found.items(), key=lambda item: item[0] in outer))


def _ringed(
    tech: Tech,
    cells: Sequence[CellRow],
    built: Sequence[mos.Row],
    rail_widths: Mapping[str, int],
    matched: Collection[str],
) -> tuple[list[mos.Row], dict[str, rings.Columns]]:
    """`built` (bottom up, `cells` top down), with each guard ring's tap
    rows on its net, from its top to its bottom, spanning its columns, and
    where its columns stand, by its name: each tap row's diffusion from the
    left column's tap's outer edge to the right one's, and its conductors on
    to the columns' conductors' outer edges (`_closing`), so that the ring
    closes at its corners with no step in its diffusion or its metal,
    however far the block's other rows reach, which a ring's tap rows don't
    follow."""
    out = list(built)
    n = len(cells)
    columns: dict[str, rings.Columns] = {}
    for name, (top, bottom) in _ring_taps(cells).items():
        declaration = cells[top]
        assert isinstance(declaration, Taps)
        # The rows that the ring surrounds; around a ring, that ring's taps,
        # which span its columns, and its rows too.
        inner = [
            out[n - 1 - k]
            for k in range(top + 1, bottom)
            if isinstance(cells[k], Transistors)
            or (declaration.around and isinstance(cells[k], Taps))
        ]
        first = out[n - 1 - top]
        assert first.rail is not None
        found = rings.Columns.of(
            tech,
            inner,
            first.kind,
            declaration.net,
            first.contact_rows,
            first.rail.height,
            tap_width(tech, declaration),
        )
        columns[name] = found
        x0, x1 = found.left, found.right + found.width
        for k in range(top, bottom + 1):
            tap = cells[k]
            if isinstance(tap, Taps) and tap.net == declaration.net:
                i = n - 1 - k
                out[i] = _closing(
                    tech,
                    _tap_row(
                        tech, out[i], tap, x0, x1, rail_widths, out[i].net in matched
                    ),
                    found,
                )
    return out, columns


def _closing(tech: Tech, row: mos.Row, found: rings.Columns) -> mos.Row:
    """A ring's tap row `row`, which spans its columns' taps, with its
    conductors that run its length, its rails, on to the columns'
    conductors' outer edges, past their taps where a column's rail is wider
    than its tap (GF180MCU's holds a via's pad, 0.38 um on a tap 0.36 um
    wide), so that the ring's metal closes at its corners flush, as its
    diffusion does at the columns' taps' edges."""
    tap = row.active

    def reaching(rect: Rect) -> Rect:
        return Rect(
            min(rect.x0, found.outer_left),
            rect.y0,
            max(rect.x1, found.outer_right),
            rect.y1,
        )

    shapes = [
        Shape(s.layer, reaching(s.rect), s.net)
        if s.layer in tech.conductors
        and not tech.is_cut(s.layer)
        and s.rect.x0 <= tap.x0
        and tap.x1 <= s.rect.x1
        else s
        for s in row.shapes
    ]
    rail = None if row.rail is None else reaching(row.rail)
    return replace(row, shapes=shapes, rail=rail)


def _rings(
    tech: Tech,
    cells: Sequence[CellRow],
    placed: Sequence[mos.Row],
    columns: Mapping[str, rings.Columns],
    owners: dict[Shape, str],
) -> list[NativeRing]:
    """Each guard ring of `cells` (top down) as `placed` (bottom up) stand,
    its columns drawn between its net's tap rows from its bottom to its
    top: their conductors in a piece beside each of its rows, from that
    row's bottom to the next's, which moves with it (`owners`, by the
    row's name), as a lowering spreads the rows, their cuts with the piece
    that they stand on, and their tap, which no routing crosses on its
    layer, whole."""
    n = len(cells)
    out: list[NativeRing] = []
    for name, (top, bottom) in _ring_taps(cells).items():
        found = columns[name]
        net = found.net
        ring_top = cells[top]
        assert isinstance(ring_top, Taps)
        taps = [
            placed[n - 1 - k]
            for k, row in reversed(list(enumerate(cells)))
            if top <= k <= bottom and isinstance(row, Taps) and row.net == net
        ]
        # The ring's rows bottom up, by the bottom of each, which a piece
        # beside it starts from, the first from the column's own bottom.
        beside = [
            (cells[k].name, placed[n - 1 - k].bottom)
            for k in range(bottom, top - 1, -1)
        ]
        shapes = []
        for shape in found.drawn(tech, taps):
            r = shape.rect
            if shape.layer == "tap":
                shapes.append(shape)
                continue
            spans = list(
                zip(
                    [r.y0, *(b for _, b in beside[1:])],
                    [*(b for _, b in beside[1:]), r.y1],
                    strict=True,
                )
            )
            for (row_name, _), (low, high) in zip(beside, spans, strict=True):
                if tech.is_cut(shape.layer):
                    if low <= r.cy < high:
                        shapes.append(shape)
                        owners[shape] = row_name
                    continue
                lo, hi = max(low, r.y0), min(high, r.y1)
                if lo < hi:
                    piece = Shape(shape.layer, Rect(r.x0, lo, r.x1, hi), shape.net)
                    shapes.append(piece)
                    owners[piece] = row_name
        y0, y1 = taps[0].active.y0, taps[-1].active.y1
        out.append(
            NativeRing(
                name,
                net,
                found.kind,
                (cells[top].name, cells[bottom].name),
                tuple(cells[k].name for k in range(top + 1, bottom)),
                (
                    Rect(found.left, y0, found.left + found.width, y1),
                    Rect(found.right, y0, found.right + found.width, y1),
                ),
                tuple(shapes),
                around=ring_top.around,
            )
        )
    return out


def _second(
    ring: NativeRing,
    rings: Sequence[NativeRing],
    cells: Sequence[CellRow],
    placed: Sequence[mos.Row],
) -> stacking.Second:
    """A ring around a ring, as `stacking.implants_and_wells` draws its
    wells: its kind, its columns' taps, its bottom and top tap rows, and
    the columns' taps of the ring that it surrounds; of `cells` (top down)
    as `placed` (bottom up) stand."""
    inner = next(r for r in rings if r.name == ring.around)
    n = len(cells)
    at = {row.name: placed[n - 1 - k] for k, row in enumerate(cells)}
    return stacking.Second(
        ring.kind,
        ring.columns,
        _tap_rows(ring, cells, placed),
        Rect.bounding([*inner.columns, *(at[name].active for name in inner.taps)]),
    )


def _ring_columns(
    tech: Tech,
    ring: NativeRing,
    columns: Mapping[str, rings.Columns],
    cells: Sequence[CellRow],
    placed: Sequence[mos.Row],
) -> stacking.RingColumns:
    """``ring``'s columns as `stacking.edged` draws their implant, of
    `cells` (top down) as `placed` (bottom up) stand."""
    return stacking.RingColumns(
        ring.columns,
        stacking.implant_of(ring.kind),
        columns[ring.name].meeting(tech),
        _tap_rows(ring, cells, placed),
    )


def _ring_edges(
    placed_rings: Sequence[NativeRing],
    cells: Sequence[CellRow],
    placed: Sequence[mos.Row],
) -> list[tuple[Shape, tuple[stacking.Edge, stacking.Edge]]]:
    """Each guard ring's taps (`_rings`), which no row owns, with their
    bottom and top by the ring's bottom and top tap rows, which its
    columns span; of `cells` (top down) as `placed` (bottom up) stand."""
    out: list[tuple[Shape, tuple[stacking.Edge, stacking.Edge]]] = []
    for ring in placed_rings:
        low, high = _tap_rows(ring, cells, placed)
        out += [
            (s, (stacking.Edge(low, s.rect.y0), stacking.Edge(high, s.rect.y1)))
            for s in ring.shapes
            if s.layer == "tap"
        ]
    return out


def _tap_rows(
    ring: NativeRing, cells: Sequence[CellRow], placed: Sequence[mos.Row]
) -> tuple[mos.Row, mos.Row]:
    """``ring``'s bottom and top tap rows, of `cells` (top down) as
    `placed` (bottom up) stand."""
    n = len(cells)
    at = {row.name: placed[n - 1 - k] for k, row in enumerate(cells)}
    return at[ring.taps[1]], at[ring.taps[0]]


def _own_layers(tech: Tech, shapes: Sequence[Shape]) -> tuple[str, ...]:
    """The layers that ``shapes`` conduct on or join: not wells, implants
    or markers, which no routing layer keeps a space from."""
    return tuple(
        sorted(
            {
                s.layer
                for s in shapes
                if tech.is_conductor(s.layer) or tech.is_cut(s.layer)
            }
        )
    )


def _metal(
    name: str,
    shapes: Sequence[Shape],
    objects: dict[str, Rect],
    anchors: dict[str, str],
) -> None:
    """Row ``name``'s per-net "m1" bounding boxes, as objects."""
    for net in sorted({s.net for s in shapes if s.layer == "m1" and s.net}):
        objects[f"metal.{name}.{net}"] = Rect.bounding(
            s.rect for s in shapes if s.layer == "m1" and s.net == net
        )
        anchors[f"metal.{name}.{net}"] = name


def _moved(drawing: passives.Drawing, dy: int) -> passives.Drawing:
    """``drawing`` moved up by ``dy``."""
    return passives.Drawing(
        [Shape(s.layer, s.rect.moved(0, dy), s.net) for s in drawing.shapes],
        [
            replace(
                t, shape=Shape(t.shape.layer, t.shape.rect.moved(0, dy), t.shape.net)
            )
            for t in drawing.terminals
        ],
        drawing.turnable,
        drawing.clearance,
    )


def _resistor_row(
    tech: Tech,
    declaration: Resistors,
    resistors: Mapping[str, circuit_pb2.PdkResistor],
    matched: Collection[str] = (),
) -> passives.Drawing:
    """``declaration``'s resistors as matched resistors are drawn
    (`passives.resistors`), centred on the axis, x = 0: the middle of their
    strips. Each terminal's "m1" (a head's) is at least as large as a
    via's pad on it either way, as a tap's rail is, so that a via lands on
    it anywhere within it: the heads' own is narrower on both PDKs. A
    matched resistor's, where the PDK holds a matched device's cuts, holds
    two first vias side by side, each within it by the PDK's figure
    (`Tech.matched_enclosure`), as the lowering keeps a via at a matched
    terminal. A
    mirrored row's halves are mirror images about the axis, which is
    checked: its strips, heads, contacts and terminals."""
    unknown = [n for n in declaration.names if n not in resistors]
    if unknown:
        raise RowsError(
            f"{declaration!r}: {', '.join(unknown)} "
            f"{'is no resistor' if len(unknown) == 1 else 'are no resistors'} of "
            "the schematic"
        )
    for a, b in sorted(declaration.images().items()):
        if a < b and resistors[a].multiplier != resistors[b].multiplier:
            raise RowsError(
                f"{declaration!r}: {a} and {b} are mirror images, but {a} has "
                f"{resistors[a].multiplier} strips and {b} {resistors[b].multiplier}"
            )
    try:
        drawing = passives.resistors(
            tech,
            [(n, resistors[n]) for n in declaration.names],
            declaration.flipped,
            matched,
        )
    except passives.PassivesError as error:
        raise RowsError(f"{declaration!r}: {error}") from error
    first = resistors[declaration.names[0]]
    rules = next(r for r in tech.rules.resistors if r.cell == first.cell)
    # Each head at least a via's pad either way, and a matched resistor's
    # wide enough for two of its first vias side by side, a redundant pair,
    # each within it by the PDK's figure, which the lowering keeps them
    # within (`passives.matched_heads`).
    drawing = passives.matched_heads(tech, drawing, least=True)
    shapes = list(drawing.shapes)
    terminals = list(drawing.terminals)
    strips = Rect.bounding(s.rect for s in shapes if s.layer == rules.body)
    twice = strips.x0 + strips.x1
    if declaration.right is not None and twice % (2 * tech.grid):
        raise RowsError(
            f"{declaration!r}: its strips' middle, the axis, is off {tech.name}'s "
            f"{tech.grid} nm grid, so its halves can't be mirror images"
        )
    dx = -tech.snap_down(twice // 2)
    shapes = [Shape(s.layer, s.rect.moved(dx, 0), s.net) for s in shapes]
    terminals = [
        replace(t, shape=Shape(t.shape.layer, t.shape.rect.moved(dx, 0), t.shape.net))
        for t in terminals
    ]
    if declaration.right is not None:
        _check_mirrored(tech, declaration, rules.body, shapes, terminals, resistors)
    return passives.Drawing(shapes, terminals, drawing.turnable, drawing.clearance)


def _check_mirrored(
    tech: Tech,
    declaration: Resistors,
    body: str,
    shapes: Sequence[Shape],
    terminals: Sequence[passives.Terminal],
    resistors: Mapping[str, circuit_pb2.PdkResistor],
) -> None:
    """That a mirrored resistor row's strips, heads, their contacts and
    their terminals are mirror images about x = 0: the strips and the
    shapes on the resistors' terminals' nets above the tap's rail, not the
    tap, whose contacts may stand off their images by a grid step."""
    rail = next(t.shape.rect for t in terminals if t.name == "body")
    nets = {net for n in declaration.names for net in (resistors[n].a, resistors[n].b)}
    resistor = [
        s for s in shapes if (s.layer == body or s.net in nets) and s.rect.y0 > rail.y1
    ]
    drawn = {(s.layer, s.rect) for s in resistor}
    images = {
        (s.layer, Rect(-s.rect.x1, s.rect.y0, -s.rect.x0, s.rect.y1)) for s in resistor
    }
    if drawn != images:
        raise RowsError(
            f"{declaration!r}: on {tech.name}, its halves aren't mirror images "
            f"about the axis on the {tech.grid} nm grid"
        )


def _capacitor_row(
    tech: Tech,
    declaration: Capacitors,
    capacitors: Mapping[str, circuit_pb2.PdkCapacitor],
) -> tuple[passives.Drawing, str]:
    """``declaration``'s capacitor as `Layout.capacitor` draws one
    (`passives.capacitor`), its bottom plate's cuts on its ``contacts``
    side, centred on the axis, x = 0, by its top plates, where its
    capacitance is: the middle of their span, on the grid. Its terminals
    are its metal above the bottom plate as drawn, a over the top plates
    and b over the cuts. Returns it and its bottom plate's layer."""
    (device,) = declaration.names
    if device not in capacitors:
        raise RowsError(f"{declaration!r}: {device} is no capacitor of the schematic")
    found = capacitors[device]
    try:
        drawing = passives.capacitor(tech, device, found, declaration.contacts)
    except passives.PassivesError as error:
        raise RowsError(f"{declaration!r}: {error}") from error
    rules = next(c for c in tech.rules.capacitors if c.cell == found.cell)
    plates = Rect.bounding(s.rect for s in drawing.shapes if s.layer == rules.plate)
    dx = -tech.snap_down((plates.x0 + plates.x1) // 2)
    shapes = [Shape(s.layer, s.rect.moved(dx, 0), s.net) for s in drawing.shapes]
    terminals = [
        passives.Terminal(
            t.device,
            t.name,
            Shape(t.shape.layer, t.shape.rect.moved(dx, 0), t.shape.net),
        )
        for t in drawing.terminals
    ]
    drawn = passives.Drawing(shapes, terminals, drawing.turnable, drawing.clearance)
    return drawn, rules.bottom


def _passive_row(
    tech: Tech,
    declaration: PassiveRow,
    drawn: passives.Drawing,
    offset: int,
    pins: dict[str, Shape],
    objects: dict[str, Rect],
    object_layers: dict[str, tuple[str, ...]],
    anchors: dict[str, str],
    owners: dict[Shape, str],
    frame: str = "",
) -> NativeRow:
    """A placed passive row, its terminals and a resistor row's tap's rail
    named as a row's contacts are (``{row}.{device}.{a or b}``,
    ``{row}.rail``), its bound its conductors and cuts, with their layers,
    in ``frame``."""
    name = declaration.name
    owners.update(dict.fromkeys(drawn.shapes, name))
    contacts: list[NativeContact] = []
    rail: NativeContact | None = None
    for t in drawn.terminals:
        if t.name == "body":
            if rail is None:
                rail = NativeContact(
                    name + ".rail", t.shape, t.shape.rect, "rail", None
                )
            continue
        key = f"{name}.{t.device}.{t.name}"
        contacts.append(
            NativeContact(key, t.shape, t.shape.rect, "terminal", None, t.matched)
        )
    assert (rail is None) == isinstance(declaration, Capacitors)
    for c in (*contacts, *([rail] if rail is not None else [])):
        pins[c.name] = c.shape
        objects[c.obstacle] = c.region
        anchors[c.name] = anchors[c.obstacle] = name
    layers = _own_layers(tech, drawn.shapes)
    bound = Rect.bounding(s.rect for s in drawn.shapes if s.layer in layers)
    layers = tuple(
        sorted({*layers, *(o.shape.layer for o in plate_obstacles(tech, drawn.shapes))})
    )
    objects["row." + name] = bound
    anchors["row." + name] = name
    object_layers["row." + name] = layers
    _metal(name, drawn.shapes, objects, anchors)
    return NativeRow(
        declaration,
        bound,
        drawn.bbox,
        tuple(sorted(contacts, key=lambda c: (c.shape.rect.cx, c.name))),
        rail,
        frozenset({s.net for s in drawn.shapes if s.net}),
        offset,
        frame,
        drawn.clearance,
    )


def _unique_rows(frames: Sequence[Frame]) -> None:
    """Refuse a row's name or a passive device in two of ``frames``: each
    row's frame, by the row's name, which is unique across the frames, as a
    picture names the rows by them; and each passive device's."""
    owner: dict[str, str] = {}
    drawn: dict[str, str] = {}
    for f in frames:
        for r in f.rows:
            name = getattr(r, "name", None)
            if isinstance(name, str) and owner.setdefault(name, f.name) != f.name:
                raise RowsError(
                    f"place_frames places row {name!r} in frames {owner[name]!r} and "
                    f"{f.name!r}: a row's name is unique across the frames, as a "
                    "picture names the rows by them"
                )
            if isinstance(r, PassiveRow):
                for device in r.names:
                    if drawn.setdefault(device, f.name) != f.name:
                        raise RowsError(
                            f"place_frames draws {device} in frames "
                            f"{drawn[device]!r} and {f.name!r}; a resistor or a "
                            "capacitor is drawn once"
                        )


# The rows' latch-up reaches and their limits' steps, measured with every gap
# at its least (`_least_limits`), which placing the rows again reuses.
_Least = tuple[tuple[Reach, ...], tuple[Stepped, ...]]


# The rows' measures with every gap at its least (`_least_limits`), by a digest
# of what each reads (`_least_key`), the PDK's descriptor among it: so that the
# same rows placed again, as a lowering and its snapshots place them with
# copies of the layout's Tech, are measured once, and rows drawn otherwise, with
# other heads, wells, taps or rules, anew. The latest 256 are kept, more than a
# layout measures, the oldest dropped first.
_MEASURED: dict[str, _Least] = {}
_KEPT = 256


def _least_key(
    tech: Tech,
    planned: Sequence[planning.Row],
    built: Sequence[stacking.Stacked],
    rising: Collection[int],
    names: Sequence[str],
) -> str:
    """A digest of what `_least_limits` reads: ``tech``'s descriptor, each
    built row's geometry, as its representation gives it, the rows' figures
    that ``tech`` keeps at the PDK's least, each planned row's net or its
    bulk and its devices' class, the passive rows that end wells
    (``rising``) and the rows' names."""
    read = (
        [repr(r) for r in built],
        sorted(tech.least_rows),
        [
            (r.net,)
            if isinstance(r, planning.TapRow)
            else (r.bulk, r.groups[0].mosfet.device_class)
            for r in planned
        ],
        sorted(rising),
        list(names),
    )
    digest = hashlib.sha256(tech.pdk.descriptor.SerializeToString(deterministic=True))
    digest.update(repr(read).encode())
    return digest.hexdigest()


def _least_limits(
    tech: Tech,
    planned: Sequence[planning.Row],
    built: Sequence[stacking.Stacked],
    rising: Collection[int],
    names: Sequence[str],
    offsets: Sequence[int],
    held: Sequence[Held],
) -> _Least:
    """The latch-up reaches of the rows ``built`` (bottom up, ``names``
    theirs) and their limits' steps, measured with every gap at its least,
    as placement places them with no gap stated (decisions/rows.md, "As a
    lowering spreads the rows, ..."), `_least_measured`'s. Where the rows
    stand at their least already (``offsets``), the measures of ``held``,
    `check_distances`'s there, are lent; rows measured before, as
    `_least_key` reads them, aren't measured again (`_MEASURED`)."""
    key = _least_key(tech, planned, built, rising, names)
    if key not in _MEASURED:
        if len(_MEASURED) >= _KEPT:
            del _MEASURED[next(iter(_MEASURED))]
        _MEASURED[key] = _least_measured(
            tech, planned, built, rising, names, offsets, held
        )
    return _MEASURED[key]


def _least_measured(
    tech: Tech,
    planned: Sequence[planning.Row],
    built: Sequence[stacking.Stacked],
    rising: Collection[int],
    names: Sequence[str],
    offsets: Sequence[int],
    held: Sequence[Held],
) -> _Least:
    """`_least_limits`' measures, the rows ``built`` placed with every gap at
    its least: each row of one step that needs no space its reach; each of
    several steps, or of one that needs a space, its steps (`Stepped`,
    `_steps`) and, among the reaches, what every step holds (`_every_step`);
    one that no step holds, no step, which the solve can't hold."""
    least = stacking.native_offsets(tech, built, (0,) * (len(built) - 1))
    placed = [
        _moved(r, dy) if isinstance(r, passives.Drawing) else building.shifted(r, 0, dy)
        for r, dy in zip(built, least, strict=True)
    ]
    cells = [r for r in placed if isinstance(r, mos.Row)]
    at = [dy for r, dy in zip(placed, least, strict=True) if isinstance(r, mos.Row)]
    wells = [(s.rect, e) for s, e in stacking.wells(tech, placed)]
    lent = held if list(offsets) == least else ()
    reaches: list[Reach] = []
    stepped: list[Stepped] = []
    for row in limits(tech, planned, cells, drawing(tech, placed), rising, lent):
        steps = _steps(tech, row, cells, at, wells, names)
        if len(steps) == 1 and not steps[0].apart:
            reaches.append(steps[0].reach)
            continue
        if steps:
            reaches += _every_step(row, steps, at, names)
        stepped.append(Stepped(names[row.row], tuple(steps)))
    return tuple(reaches), tuple(stepped)


def _steps(
    tech: Tech,
    row: Limits,
    cells: Sequence[mos.Row],
    at: Sequence[int],
    wells: Sequence[tuple[Rect, tuple[stacking.Edge, stacking.Edge]]],
    names: Sequence[str],
) -> list[StepReach]:
    """``row``'s steps (`taps.limits`) as the solve takes them, the rows
    ``cells`` at their least (bottom up, at offsets ``at``): each its
    limit's reach and the spaces from an n-well that it needs (`_apart`),
    a step whose space the rows' order keeps out of reach left out."""
    found: list[StepReach] = []
    for step in row.steps:
        apart = _apart(row.row, step.needs, cells, at, wells, names)
        if apart is not None:
            (reach,) = _reaches(tech, [step.hold], at, names)
            found.append(StepReach(step.limit, reach, apart))
    return found


def _every_step(
    row: Limits, steps: Sequence[StepReach], at: Sequence[int], names: Sequence[str]
) -> list[Reach]:
    """What every one of transistor row ``row``'s ``steps`` holds: the rows
    that each step's reach spans, from the highest lower row to the lowest
    upper one, at most the largest of the steps' slacks further apart than
    at their least, which each step implies as no gap narrows below its
    least (decisions/rows.md, "As a lowering spreads the rows, ..."); none
    where they span no two rows in common."""
    index = {name: k for k, name in enumerate(names)}
    lower = max(index[s.reach.lower] for s in steps)
    upper = min(index[s.reach.upper] for s in steps)
    if lower >= upper:
        return []
    slack = max(
        s.reach.most - (at[index[s.reach.upper]] - at[index[s.reach.lower]])
        for s in steps
    )
    return [
        Reach(
            names[lower],
            names[upper],
            at[upper] - at[lower] + slack,
            f"row {names[row.row]} within its latch-up distance at every step "
            f"of it: {names[lower]} and {names[upper]} at most "
            f"{slack / 1000:g} um further apart than at their least",
        )
    ]


def _apart(
    i: int,
    needs: Sequence[tuple[int, int]],
    cells: Sequence[mos.Row],
    at: Sequence[int],
    wells: Sequence[tuple[Rect, tuple[stacking.Edge, stacking.Edge]]],
    names: Sequence[str],
) -> tuple[Apart, ...] | None:
    """What a step's ``needs`` ask of transistor row ``i``, the rows
    ``cells`` at their least: every piece of n-type diffusion within a
    need's reach of the row there, more than within it wherever the rows
    stand further apart, at least the need's space from every n-well
    nearer, a difference of the offsets of the rows that set the two's
    edges, exact as the rows' x is fixed; None where the rows' order keeps
    the two from moving apart (decisions/rows.md, "As a lowering spreads
    the rows, ...")."""
    index = {id(r): k for k, r in enumerate(cells)}
    found: list[Apart] = []
    for within, space in needs:
        window = cells[i].active.grown(within)
        for k, n in enumerate(cells):
            a = n.active
            if n.kind != "nmos" or a.distance(window) > 0:
                continue
            for w, (low, high) in wells:
                if a.distance(w) >= space:
                    continue
                dx = max(0, w.x0 - a.x1, a.x0 - w.x1)
                need = math.ceil(math.sqrt(space * space - dx * dx))
                lo, hi = index[id(low.row)], index[id(high.row)]
                why = (
                    f"row {names[i]} at {space / 1000:g} um of n-diffusion from "
                    f"an n-well: {names[k]}'s and the well"
                )
                if lo > k:
                    # The well above the piece, its bottom set by row lo.
                    least = (a.y1 - at[k]) + need - (low.y - at[lo])
                    found.append(Apart(names[k], names[lo], least, why))
                elif hi < k:
                    # The well below it, its top set by row hi.
                    least = (high.y - at[hi]) + need - (a.y0 - at[k])
                    found.append(Apart(names[hi], names[k], least, why))
                else:
                    return None
    return tuple(found)


def _reaches(
    tech: Tech,
    held: Sequence[Hold],
    offsets: Sequence[int],
    names: Sequence[str],
) -> tuple[Reach, ...]:
    """The latch-up distances between the rows, bottom up as ``offsets``
    and ``names`` are, the offsets with every gap at its least: for each
    transistor row, the rows that hold it within the PDK's latch-up distance
    for its devices as the gaps widen (`taps.holds`), which may move this
    much further apart, as the reason says."""
    found: list[Reach] = []
    for hold in held:
        taps = " and ".join(names[j] for j in hold.taps)
        rows = "tap row" if len(hold.taps) == 1 else "tap rows"
        lower, upper = names[hold.lower], names[hold.upper]
        found.append(
            Reach(
                lower,
                upper,
                offsets[hold.upper] - offsets[hold.lower] + hold.slack,
                f"row {names[hold.row]} within {tech.name}'s latch-up distance, "
                f"{hold.limit / 1000:g} um, of {rows} {taps}: {lower} and "
                f"{upper} at most {hold.slack / 1000:g} um further apart than "
                "at their least",
            )
        )
    return tuple(found)
