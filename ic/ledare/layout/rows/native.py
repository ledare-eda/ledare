"""Native row placement for authored routing, without generating a routing plan."""

from __future__ import annotations

import re
from collections import Counter
from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from types import MappingProxyType
from typing import Literal

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import mos
from ic.ledare.layout.cell import CellError, Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.native_ports import vertical_window
from ic.ledare.layout.rows import building, mirroring, planning, stacking, validating
from ic.ledare.layout.rows.plan import PlanError, RowsError, Stack, Taps, Transistors
from ic.ledare.layout.rows.taps import check_distances
from ic.ledare.layout.tech import Tech, TechError


@dataclass(frozen=True)
class NativeContact:
    """A named landing on actual M1, with its supporting metal rectangle.

    ``shape`` is a fixed-x window for a transistor contact, the whole rail
    for a tap. ``kind`` distinguishes gates, source/drain contacts and rails;
    ``up`` is the native escape direction (None for a horizontal tap rail).
    """

    name: str
    shape: Shape
    region: Rect
    kind: Literal["gate", "sd", "rail"]
    up: bool | None

    @property
    def obstacle(self) -> str:
        """The name of this contact's supporting rectangle in NativeRows.objects."""
        return "native." + self.name


@dataclass(frozen=True)
class NativeRow:
    """One placed declaration, with contacts ordered physically left to right.

    ``nets`` are the row's own: its devices' terminals and bulks, or its
    tap's net, whose metal may cross a row kept clear (`Cleared`).
    """

    declaration: Transistors | Taps
    active: Rect
    envelope: Rect
    contacts: tuple[NativeContact, ...]
    rail: NativeContact | None
    nets: frozenset[str] = frozenset()

    @property
    def obstacle(self) -> str:
        """The name of this row's active-region bound in NativeRows.objects."""
        return "row." + self.declaration.name

    def sources(self, net: str, *, kind: Literal["gate", "sd"]) -> tuple[str, ...]:
        """Binding names for a routing bundle, in physical left-to-right order."""
        return tuple(
            c.name for c in self.contacts if c.shape.net == net and c.kind == kind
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
    """

    rows: tuple[NativeRow, ...]
    shapes: tuple[Shape, ...]
    fingers: Mapping[str, int]
    dummies: tuple[circuit_pb2.Mosfet, ...]
    pins: Mapping[str, Shape]
    objects: Mapping[str, Rect]
    description: str
    object_layers: Mapping[str, tuple[str, ...]]

    def row(self, declaration: Transistors | Taps) -> NativeRow:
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
    rows: Sequence[Transistors | Taps],
    devices: Mapping[str, circuit_pb2.Mosfet],
    *,
    gaps: Sequence[int] = (),
) -> NativeRows:
    """Place a flat named picture top down, with minimum adjacent gaps in nm.

    Orientations must be stated. Omitted gaps mean zero extra space; PDK
    clearances still apply. Tap rails span the native diffusion width, and the
    lowest row keeps its primitive origin. A route cannot move these rows.
    """
    try:
        return _place(tech, rows, devices, gaps=gaps)
    except (TechError, mos.MosError) as error:
        raise RowsError(str(error)) from error


def _place(
    tech: Tech,
    rows: Sequence[Transistors | Taps],
    devices: Mapping[str, circuit_pb2.Mosfet],
    *,
    gaps: Sequence[int],
) -> NativeRows:
    """Validate and construct native geometry before Layout emits any shapes."""
    names: set[str] = set()
    for row in rows:
        if not isinstance(row, (Transistors, Taps)):
            raise RowsError(
                "place_rows accepts only named row(...) and tap(...) declarations"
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
    problems = validating.native_problems(rows, devices, ())
    if problems:
        raise PlanError.invalid(Stack(name="native", rows=tuple(rows)), problems)
    if gaps and len(gaps) != len(rows) - 1:
        raise RowsError(
            "place_rows needs one gap per adjacent row pair, from top to bottom"
        )
    if any(not isinstance(g, int) or isinstance(g, bool) or g < 0 for g in gaps):
        raise RowsError("place_rows gaps must be nonnegative integer nanometres")
    actual_gaps = tuple(gaps) if gaps else (0,) * (len(rows) - 1)
    device_image, net_image = mirroring.mirror_map(rows, devices)
    planned = planning.plan(rows, devices, net_image, device_image)
    built = building.facing(planned, building.upright(tech, planned))
    # The taps span the transistor rows, not the 1 um placeholders that
    # building.upright makes for them from x = 0, which would reach further
    # right than left of a mirrored row narrower than that.
    rows_only = [r for r in built if r.rail is None] or built
    left = min(r.active.x0 for r in rows_only)
    right = max(r.active.x1 for r in rows_only)
    built = [
        mos.tap_row(tech, r.kind, r.net, tech.snap_down(left), tech.snap_up(right))
        if r.rail is not None
        else r
        for r in built
    ]
    offsets = stacking.native_offsets(tech, built, tuple(reversed(actual_gaps)))
    placed = [building.shifted(r, 0, dy) for r, dy in zip(built, offsets, strict=True)]
    check_distances(tech, planned, placed)
    pins: dict[str, Shape] = {}
    objects: dict[str, Rect] = {}
    object_layers: dict[str, tuple[str, ...]] = {}
    native: list[NativeRow] = []
    for declaration, drawn in zip(rows, reversed(placed), strict=True):
        name = declaration.name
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
        rail = None
        if drawn.rail is not None:
            key = name + ".rail"
            rail = NativeContact(
                key, Shape("m1", drawn.rail, drawn.net), drawn.rail, "rail", None
            )
            pins[key] = rail.shape
            objects[rail.obstacle] = drawn.rail
        objects["row." + name] = drawn.active
        # The row's own layers, which its shapes conduct on or join: not its
        # wells and implants, which no routing layer keeps a space from.
        object_layers["row." + name] = tuple(
            sorted(
                {
                    s.layer
                    for s in drawn.shapes
                    if tech.is_conductor(s.layer) or tech.is_cut(s.layer)
                }
            )
        )
        for net in sorted({s.net for s in drawn.shapes if s.layer == "m1" and s.net}):
            objects[f"metal.{name}.{net}"] = Rect.bounding(
                s.rect for s in drawn.shapes if s.layer == "m1" and s.net == net
            )
        extent = Rect.bounding(s.rect for s in drawn.shapes)
        native.append(
            NativeRow(
                declaration,
                drawn.active,
                Rect(extent.x0, drawn.bottom, extent.x1, drawn.top),
                tuple(sorted(contacts, key=lambda c: (c.shape.rect.cx, c.name))),
                rail,
                frozenset(own_nets((declaration,), devices)),
            )
        )
    shapes = tuple(s for r in placed for s in r.shapes) + tuple(
        stacking.implants_and_wells(tech, placed)
    )
    fingers: Counter[str] = Counter()
    for drawn in placed:
        fingers.update(drawn.fingers)
    description = (
        "Native rows (top to bottom):\n"
        + "\n".join(
            f"{r.declaration!r}: active y = {r.active.y0 / 1000:g} to {r.active.y1 / 1000:g} um"
            for r in native
        )
        + f"\nminimum gaps (nm): {actual_gaps}"
    )
    return NativeRows(
        tuple(native),
        shapes,
        MappingProxyType(dict(fingers)),
        building.gathered([d for r in placed for d in r.dummies]),
        MappingProxyType(pins),
        MappingProxyType(objects),
        description,
        MappingProxyType(object_layers),
    )
