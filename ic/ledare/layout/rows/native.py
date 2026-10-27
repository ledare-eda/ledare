"""Native row placement for authored routing, without generating a routing plan.

The rows are rows of transistors (`row`), of taps (`tap`), of resistors
(`resistors`) and of a capacitor (`capacitors`), from the top down. A
resistor row and a capacitor row are passive rows: one drawing, of
matched resistors (`passives.resistors`) or of a MIM capacitor
(`passives.capacitor`), centred on the axis, which stacks among the other
rows by the rules between their shapes and its drawing's clearance
(`stacking.native_offsets`); its terminals, and a resistor row's tap's
rail, are named contacts as a row's are.
"""

from __future__ import annotations

import re
from collections import Counter
from collections.abc import Collection, Mapping, Sequence
from dataclasses import dataclass
from types import MappingProxyType
from typing import Literal

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import mos, passives
from ic.ledare.layout.cell import CellError, Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.native_ports import vertical_window
from ic.ledare.layout.rows import building, checking, mirroring, planning, stacking
from ic.ledare.layout.rows.plan import PlanError, RowsError, Stack, Taps, Transistors
from ic.ledare.layout.rows.planning import MosRow
from ic.ledare.layout.rows.planning import Row as PlannedRow
from ic.ledare.layout.rows.taps import check_distances, nearest
from ic.ledare.layout.tech import Tech, TechError


@dataclass(frozen=True)
class Resistors:
    """A row of the schematic's PDK resistors, as the item `resistors`
    writes it: ``left``, the whole row or the left half of a mirrored one,
    and ``right``, a mirrored row's right half, as many as ``left`` (None
    if the row isn't mirrored), each resistor named once; and ``flipped``,
    the resistors drawn with terminal b at the top rather than a. They are
    drawn as matched resistors are (`passives.resistors`): of one size,
    side by side, upright, each multiplier a strip, where their markers
    merge, with a substrate tap below them whose "m1" rail is their body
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
    which nothing escapes).
    """

    name: str
    shape: Shape
    region: Rect
    kind: Literal["gate", "sd", "rail", "terminal"]
    up: bool | None

    @property
    def obstacle(self) -> str:
        """The name of this contact's supporting rectangle in NativeRows.objects."""
        return "native." + self.name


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
    capacitor row has none.
    """

    declaration: Native
    active: Rect
    envelope: Rect
    contacts: tuple[NativeContact, ...]
    rail: NativeContact | None
    nets: frozenset[str] = frozenset()
    offset: int = 0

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


@dataclass(frozen=True)
class Reach:
    """The one rule between rows that keeps them together: row ``upper``'s
    offset is at most ``most`` nm above row ``lower``'s, so that a
    transistor row stays within the PDK's latch-up distance of the tap row
    that reaches it nearest as placed (`taps.nearest`), one of the two."""

    lower: str
    upper: str
    most: int
    reason: str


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
    rule between rows keeps them apart. ``stated`` are the gaps as the
    layout stated them, top to bottom, and ``free`` says which of them a
    lowering may widen (``AtLeast``); ``rail_widths``, how tall the layout
    stated tap rows' rails, by name, which the rows placed again keep.
    ``fingers`` are each transistor's fingers drawn, ``strips`` each
    resistor's strips (its multiplier) and ``plates`` each capacitor's top
    plates (its multiplier). ``object_spaces`` gives a capacitor row's
    bound the space that other shapes on its bottom plate's layer keep from
    it, its drawing's clearance (the capacitor rules' ``space_nm``), which
    is no rule between layers: an order keeps it as it keeps the rules'
    (see `lowering.lower`).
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

    @property
    def free(self) -> tuple[bool, ...]:
        """Which gaps, top to bottom, a lowering may widen."""
        return tuple(isinstance(g, AtLeast) for g in self.stated)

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
    clear: their devices' terminals and bulks (of `devices`), and their tap
    rows' nets, as a group's whose columns are clear are
    (`routing.keep_outs`)."""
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
) -> NativeRows:
    """Place a flat named picture top down, with minimum adjacent gaps in nm.

    Orientations must be stated. Omitted, every gap is ``auto``: as near as
    the PDK's clearances let the rows be. Tap rails span the native diffusion width, and the
    lowest row keeps its primitive origin; each is the least that holds a
    via's pad, or as tall as ``rail_widths`` states by the tap row's name. A
    gap given as a number is pinned:
    a route cannot move the rows apart there; one that is ``AtLeast`` a
    number, the lowering may widen. ``stated`` are the gaps as the layout
    stated them where the lowering places the rows again, wider, at ``gaps``.
    A resistor row draws ``resistors``, the schematic's, by name (see
    `_resistor_row`), and a capacitor row ``capacitors`` (see
    `_capacitor_row`).
    """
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
        )
    except (TechError, mos.MosError) as error:
        raise RowsError(str(error)) from error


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
) -> NativeRows:
    """Validate and construct native geometry before Layout emits any shapes."""
    names: set[str] = set()
    for row in rows:
        if not isinstance(row, (Transistors, Taps, Resistors, Capacitors)):
            raise RowsError(
                "place_rows accepts only named row(...), tap(...), "
                "resistors(...) and capacitors(...) declarations"
            )
        if not re.fullmatch(r"[A-Za-z0-9_]+", row.name):
            raise RowsError(
                "place_rows requires each row and tap to have a name of letters, digits or '_'"
            )
        if row.name in names:
            raise RowsError(f"place_rows repeats row name {row.name!r}")
        names.add(row.name)
        if isinstance(row, Transistors) and row.sd is None:
            raise RowsError(
                f"row {row.name!r}: place_rows requires sd='up' or sd='down'"
            )
    # The rows of transistors and taps, which the rows' own rules check, and
    # the passive rows, which are drawn apart and stacked among them.
    cells = [row for row in rows if not isinstance(row, PassiveRow)]
    passive = [row for row in rows if isinstance(row, PassiveRow)]
    drawn_twice = sorted(
        {n for r in passive for n in r.names if sum(n in p.names for p in passive) > 1}
    )
    if drawn_twice:
        raise RowsError(
            f"place_rows draws {', '.join(drawn_twice)} in two passive rows; a "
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
        problems = checking.native_problems(cells, devices, (), breaks=breaks)
        if problems:
            raise PlanError.invalid_native(
                rows, Stack(name="native", rows=tuple(cells)), problems
            )
    # The same, bottom up, as the placed rows are: above the row below.
    rising = {len(cells) - k for k in breaks}
    if gaps and len(gaps) != len(rows) - 1:
        raise RowsError(
            "place_rows needs one gap per adjacent row pair, from top to bottom"
        )
    if any(
        not isinstance(g, AtLeast)
        and (not isinstance(g, int) or isinstance(g, bool) or g < 0)
        for g in gaps
    ):
        raise RowsError(
            "place_rows gaps must be nonnegative integer nanometres, or at_least "
            "them (auto, at_least(n))"
        )
    taps = {row.name for row in rows if isinstance(row, Taps)}
    for name, width in sorted(rail_widths.items()):
        if name not in taps:
            raise RowsError(
                f"place_rows rail_widths names {name!r}, which is no tap row's name "
                f"({', '.join(sorted(taps)) or 'there are none'})"
            )
        if not isinstance(width, int) or isinstance(width, bool) or width <= 0:
            raise RowsError(
                f"place_rows rail_widths gives {name!r} {width!r}: a rail's width is "
                "a whole number of nanometres"
            )
    # Omitted, every gap is auto: as near as the rules let the rows be, and
    # as far apart as the routing needs.
    given = tuple(gaps) if gaps else (auto,) * (len(rows) - 1)
    actual_gaps = tuple(g.nm if isinstance(g, AtLeast) else g for g in given)
    stated = tuple(stated) if stated is not None else given
    planned: list[PlannedRow] = []
    built_cells: list[mos.Row] = []
    if cells:
        device_image, net_image = mirroring.mirror_map(cells, devices)
        planned = planning.plan(cells, devices, net_image, device_image)
        built_cells = building.facing(planned, building.upright(tech, planned))
        # The taps span the transistor rows, not the 1 um placeholders that
        # building.upright makes for them from x = 0, which would reach
        # further right than left of a mirrored row narrower than that.
        rows_only = [r for r in built_cells if r.rail is None] or built_cells
        left = min(r.active.x0 for r in rows_only)
        right = max(r.active.x1 for r in rows_only)
        # built is bottom up, the rows top down; a tap's rail as tall as
        # rail_widths states.
        built_cells = [
            mos.tap_row(
                tech,
                r.kind,
                r.net,
                tech.snap_down(left),
                tech.snap_up(right),
                rail_widths.get(declaration.name, 0),
            )
            if r.rail is not None
            else r
            for r, declaration in zip(built_cells, reversed(cells), strict=True)
        ]
    drawings: dict[str, passives.Drawing] = {}
    # The space that other shapes on a capacitor's bottom plate's layer keep
    # from its row's bound, by the row's name and the layer.
    spaces: dict[str, dict[str, int]] = {}
    for r in passive:
        if isinstance(r, Resistors):
            drawings[r.name] = _resistor_row(tech, r, resistors)
        else:
            drawings[r.name], bottom = _capacitor_row(tech, r, capacitors)
            spaces[r.name] = {bottom: drawings[r.name].clearance}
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
    cell_offsets = [
        dy for r, dy in zip(placed, offsets, strict=True) if isinstance(r, mos.Row)
    ]
    check_distances(tech, planned, placed_cells, rising)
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
                key, window, support, terminal.side, terminal.strap.cy > drawn.active.cy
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
            )
        )
    shapes = tuple(s for r in placed for s in r.shapes) + tuple(
        stacking.implants_and_wells(tech, placed)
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
    gaps_line = f"\nminimum gaps (nm): {actual_gaps}"
    if any(isinstance(g, AtLeast) for g in stated):
        placed_gaps = tuple(
            upper.envelope.y0 - lower.envelope.y1
            for upper, lower in zip(native, native[1:], strict=False)
        )
        gaps_line = (
            f"\ngaps (nm): {placed_gaps}, stated as ({', '.join(map(repr, stated))})"
        )
    description = (
        "Native rows (top to bottom):\n"
        + "\n".join(
            f"{r.declaration!r}: active y = {r.active.y0 / 1000:g} to {r.active.y1 / 1000:g} um"
            for r in native
        )
        + gaps_line
        + (
            f"\nrail widths (nm): {dict(sorted(rail_widths.items()))}"
            if rail_widths
            else ""
        )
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
        _reaches(
            tech,
            planned,
            placed_cells,
            cell_offsets,
            [r.name for r in reversed(cells)],
            rising,
        ),
        stated,
        MappingProxyType(dict(rail_widths)),
        MappingProxyType(strips),
        MappingProxyType(plates),
        MappingProxyType(
            {"row." + n: MappingProxyType(by) for n, by in spaces.items()}
        ),
    )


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
            passives.Terminal(
                t.device,
                t.name,
                Shape(t.shape.layer, t.shape.rect.moved(0, dy), t.shape.net),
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
) -> passives.Drawing:
    """``declaration``'s resistors as matched resistors are drawn
    (`passives.resistors`), centred on the axis, x = 0: the middle of their
    strips. Each terminal's "m1" (a head's) is at least as large as a
    via's pad on it either way, as a tap's rail is, so that a via lands on
    it anywhere within it: the heads' own is narrower on both PDKs. A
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
            tech, [(n, resistors[n]) for n in declaration.names], declaration.flipped
        )
    except passives.PassivesError as error:
        raise RowsError(f"{declaration!r}: {error}") from error
    first = resistors[declaration.names[0]]
    rules = next(r for r in tech.rules.resistors if r.cell == first.cell)
    via = tech.cut_between("m1", tech.conductors[tech.conductors.index("m1") + 1])
    pad = via.size_nm + 2 * tech.enclosure("m1", via.name).ends
    shapes = list(drawing.shapes)
    terminals: list[passives.Terminal] = []
    for t in drawing.terminals:
        if t.name == "body":
            terminals.append(t)
            continue
        rect = t.shape.rect
        grown = rect.grown(
            _half(tech, pad - rect.width), _half(tech, pad - rect.height)
        )
        shape = Shape(t.shape.layer, grown, t.shape.net)
        if grown != rect:
            shapes.append(shape)
        terminals.append(passives.Terminal(t.device, t.name, shape))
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
        passives.Terminal(
            t.device,
            t.name,
            Shape(t.shape.layer, t.shape.rect.moved(dx, 0), t.shape.net),
        )
        for t in terminals
    ]
    if declaration.right is not None:
        _check_mirrored(tech, declaration, rules.body, shapes, terminals, resistors)
    return passives.Drawing(shapes, terminals, drawing.turnable, drawing.clearance)


def _half(tech: Tech, amount: int) -> int:
    """Half of ``amount``, rounded up to the grid; 0 if it isn't positive."""
    if amount <= 0:
        return 0
    return -(-amount // (2 * tech.grid)) * tech.grid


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
) -> NativeRow:
    """A placed passive row, its terminals and a resistor row's tap's rail
    named as a row's contacts are (``{row}.{device}.{a or b}``,
    ``{row}.rail``), its bound its conductors and cuts, with their layers."""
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
        contacts.append(NativeContact(key, t.shape, t.shape.rect, "terminal", None))
    assert (rail is None) == isinstance(declaration, Capacitors)
    for c in (*contacts, *([rail] if rail is not None else [])):
        pins[c.name] = c.shape
        objects[c.obstacle] = c.region
        anchors[c.name] = anchors[c.obstacle] = name
    layers = _own_layers(tech, drawn.shapes)
    bound = Rect.bounding(s.rect for s in drawn.shapes if s.layer in layers)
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
    )


def _reaches(
    tech: Tech,
    planned: Sequence[PlannedRow],
    placed: Sequence[mos.Row],
    offsets: Sequence[int],
    names: Sequence[str],
    breaks: Collection[int] = (),
) -> tuple[Reach, ...]:
    """The latch-up distances between the rows, bottom up as ``planned``,
    ``placed`` and ``offsets`` are, by their ``names``: each transistor row
    and the tap row that reaches it nearest, a well ending at each of
    ``breaks`` (`taps.reaching`), which may move this much further apart
    before the tap is out of reach. None where the PDK has no latch-up
    distance."""
    limit = tech.rules.max_tap_distance_nm
    if not limit:
        return ()
    found: list[Reach] = []
    for i, row in enumerate(planned):
        if not isinstance(row, MosRow):
            continue
        tap = nearest(planned, placed, i, row.bulk, breaks)
        if tap is None:
            continue
        j, distance = tap
        lower, upper = sorted((i, j))
        found.append(
            Reach(
                names[lower],
                names[upper],
                offsets[upper] - offsets[lower] + limit - distance,
                f"row {names[i]} within {tech.name}'s latch-up distance, "
                f"{limit / 1000:g} um, of tap row {names[j]}",
            )
        )
    return tuple(found)
