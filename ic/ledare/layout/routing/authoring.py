"""Named Python handles and retained routing transformations.

Object identity is used only to validate references within a builder. Explicit
names identify the inspectable graph and determine all lowering inputs.
"""

from __future__ import annotations

import keyword
from collections.abc import Iterable, Mapping, Sequence
from dataclasses import dataclass, replace
from typing import Literal, TypeVar, cast

from ic.ledare.layout.layout import LayoutError
from ic.ledare.layout.routing import graph as core
from ic.ledare.layout.routing.orders import SpatialOrder
from ic.ledare.layout.routing.transforms import (
    Transform,
    transformed,
    transformed_side,
)
from ic.ledare.layout.techniques import (
    given_layers,
    same_metal_problem,
    spacing_problem,
    width_problem,
)

Layer = Literal["m1", "m2", "m3", "m4", "m5", "m6"]
# The side that a native contact's escape leaves it on.
EscapeSide = Literal["up", "down"]
OrderDirection = Literal["left_to_right", "bottom_to_top", "top_to_bottom"]
Leg = core.Leg


@dataclass(frozen=True, eq=False)
class Named:
    name: str


@dataclass(frozen=True, eq=False)
class Point(Named):
    pass


@dataclass(frozen=True, eq=False)
class Terminal(Point):
    source: str
    native_area: bool | Literal["auto"] = False


@dataclass(frozen=True, eq=False)
class Junction(Point):
    layer: Layer
    # The end of one wire at nothing, which only its counterparts hold (see
    # core.Junction).
    reaching: bool = False


@dataclass(frozen=True, eq=False)
class Via(Point):
    bottom: Layer
    top: Layer
    at: Point | None = None
    # A landing on a collector's track (Design.land): anywhere along it,
    # its pad on the track's layer the track's metal.
    on: Collector | None = None


@dataclass(frozen=True, eq=False)
class Boundary(Point):
    """A wire's end at the cell's edge on ``side``: the lowering ends the
    wire's metal where the cell's bounding box ends, beyond everything
    else drawn before lowering, or as far as the wire's minimum area
    needs."""

    layer: Layer
    side: core.Side


@dataclass(frozen=True, eq=False)
class Obstacle(Named):
    """A named fixed object supplied by the native-geometry adapter."""


@dataclass(frozen=True, eq=False)
class Wire(Named):
    start: Point
    end: Point
    layer: Layer
    direction: core.Direction
    # Across the wire, in nm; 0 for its layer's least width.
    width: int = 0
    # Whether it continues the tap row's rail at its start (Design.wire).
    continues: bool = False


@dataclass(frozen=True, eq=False)
class Path(Named):
    start: Point
    end: Point
    layer: Layer
    legs: tuple[Leg, ...]
    segments: tuple[Wire, ...]
    free_end: bool = False

    def segment(self, leg: Leg) -> Wire:
        for definition, wire in zip(self.legs, self.segments, strict=True):
            if definition is leg:
                return wire
        raise LayoutError(f"{self.name}: leg {leg.name} is not part of this path")


@dataclass(frozen=True, eq=False)
class Group(Named):
    members: tuple[Path | Wire | Via | Group, ...]


@dataclass(frozen=True, eq=False)
class Bundle(Named):
    """An explicitly ordered collection of named native terminals on one layer."""

    contacts: tuple[Terminal, ...]
    layer: Layer

    @property
    def first(self) -> Terminal:
        return self.contacts[0]

    @property
    def last(self) -> Terminal:
        return self.contacts[-1]

    @property
    def middle(self) -> Terminal:
        if len(self.contacts) % 2 != 1:
            raise LayoutError(
                f"{self.name}: no unique middle contact; select a contact or adjacent pair"
            )
        return self.contacts[len(self.contacts) // 2]

    @property
    def only(self) -> Terminal:
        if len(self.contacts) != 1:
            raise LayoutError(f"{self.name}: expected one contact")
        return self.contacts[0]


@dataclass(frozen=True, eq=False)
class Access(Group):
    """A selected straight native escape and its shared landing envelope."""

    terminal: Terminal
    landing: Via
    wire: Wire
    side: EscapeSide
    envelope: tuple[Via, ...] = ()


@dataclass(frozen=True, eq=False)
class Collector(Group):
    """Ordered native contacts gathered on one horizontal metal track. Each
    contact escapes to it on ``side``, or, where ``side`` gives one side per
    contact, on its own: a track between two rows collects contacts of both,
    those of the row above escaping down to it and those below up."""

    bundle: Bundle
    layer: Layer
    side: EscapeSide | tuple[EscapeSide, ...]
    selection: Terminal | tuple[Terminal, Terminal] | None
    spine_layer: Layer | None
    spine: Via
    taps: tuple[Via, ...]
    wires: tuple[Wire, ...]

    @property
    def accesses(self) -> tuple[Access, ...]:
        return tuple(m for m in self.members if isinstance(m, Access))

    @property
    def sides(self) -> tuple[EscapeSide, ...]:
        """The side that each contact's escape leaves it on, in the bundle's
        order."""
        if isinstance(self.side, tuple):
            return self.side
        return (self.side,) * len(self.bundle.contacts)


T = TypeVar("T", bound=Named)


@dataclass(frozen=True, eq=False)
class Derived(Named):
    source: Path | Group
    transform: Transform
    attach: tuple[tuple[Terminal, Terminal], ...]
    about: tuple[Terminal, Terminal]
    pairs: tuple[tuple[Named, Named], ...]
    # The axes on which the pairs reflect about a centre where they put it,
    # rather than about ``about``'s (`Design.transform`).
    free: tuple[Literal["x", "y"], ...] = ()

    def counterpart(self, item: T) -> T:
        for source, target in self.pairs:
            if source is item:
                return cast(T, target)
        raise LayoutError(f"{self.name}: {item.name} is not part of the source")


@dataclass(frozen=True, eq=False)
class Order(Named):
    direction: OrderDirection
    items: tuple[Point | Wire | Obstacle, ...]
    layers: tuple[str, ...] = ()


@dataclass(frozen=True, eq=False)
class Spacing(Named):
    """Nets ``a``'s shapes kept from nets ``b``'s, on each metal from m2 up,
    at least ``times`` that layer's least spacing apart (graph.Spacing)."""

    a: tuple[str, ...]
    b: tuple[str, ...]
    times: int


@dataclass(frozen=True, eq=False)
class Width(Named):
    """Nets' segments on each metal from m2 up, or on the metals ``layers``
    names, drawn ``nm`` wide (graph.Width)."""

    nets: tuple[str, ...]
    nm: int
    layers: tuple[str, ...] = ()


@dataclass(frozen=True, eq=False)
class SameMetal(Named):
    """The same metal over matched devices' gates, by ``coverage``
    (graph.SameMetal)."""

    members: tuple[str, ...]
    coverage: str


@dataclass(frozen=True, eq=False)
class Export(Named):
    """A module port's pin: a wire's drawn shape, or a native terminal's
    window; with ``run``, the shape of the whole straight run that the wire
    is in."""

    net: str
    at: Wire | Terminal
    run: bool = False


def contents(item: Named) -> tuple[Named, ...]:
    """Stable structural traversal, including shared endpoints only once."""
    found: dict[Named, None] = {}

    def visit(value: Named) -> None:
        if value in found:
            return
        found[value] = None
        if isinstance(value, (Wire, Path)):
            visit(value.start)
            visit(value.end)
            if isinstance(value, Path):
                for segment in value.segments:
                    visit(segment)
        elif isinstance(value, Via) and value.at is not None:
            visit(value.at)
        elif isinstance(value, Bundle):
            for terminal in value.contacts:
                visit(terminal)
        elif isinstance(value, Group):
            if isinstance(value, Collector):
                visit(value.bundle)
            if isinstance(value, Access):
                for via in value.envelope:
                    visit(via)
            for member in value.members:
                visit(member)
        elif isinstance(value, Derived):
            visit(value.source)
            for _, target in value.pairs:
                visit(target)

    visit(item)
    return tuple(found)


@dataclass(frozen=True)
class Routing:
    name: str
    definitions: tuple[Named, ...]

    def graph(self) -> core.Graph:
        objects = dict.fromkeys(n for d in self.definitions for n in contents(d))
        nodes: list[core.Node] = []
        wires: list[core.Segment] = []
        relations: list[core.Correspondence] = []
        orders: list[SpatialOrder] = []
        exports: list[core.Export] = []
        accesses: list[core.NativeAccess] = []
        spacings: list[core.Spacing] = []
        widths: list[core.Width] = []
        same_metals: list[core.SameMetal] = []
        for n in objects:
            if isinstance(n, Access):
                accesses.append(
                    core.NativeAccess(
                        n.name,
                        n.terminal.name,
                        n.landing.name,
                        n.side,
                        tuple(v.name for v in n.envelope),
                    )
                )
            if isinstance(n, Terminal):
                nodes.append(core.Pin(n.name, n.source, n.native_area))
            elif isinstance(n, Junction):
                nodes.append(core.Junction(n.name, n.layer, n.reaching))
            elif isinstance(n, Boundary):
                nodes.append(core.Boundary(n.name, n.layer, n.side))
            elif isinstance(n, Via):
                nodes.append(
                    core.Via(
                        n.name,
                        n.bottom,
                        n.top,
                        n.at.name if n.at else None,
                        (n.on.taps[0].name, n.on.taps[-1].name) if n.on else None,
                    )
                )
            elif isinstance(n, Wire):
                wires.append(
                    core.Segment(
                        n.name,
                        n.layer,
                        n.start.name,
                        n.end.name,
                        n.direction,
                        n.width,
                        n.continues,
                    )
                )
            elif isinstance(n, Derived):
                relations.append(
                    core.Correspondence(
                        n.name,
                        tuple(
                            (a.name, b.name) for a, b in n.pairs if isinstance(a, Point)
                        ),
                        (n.about[0].name, n.about[1].name),
                        n.transform,
                        n.free,
                    )
                )
            elif isinstance(n, Order):
                orders.append(
                    SpatialOrder(
                        n.direction,
                        tuple(i.name for i in n.items),
                        n.name,
                        tuple(n.layers),
                    )
                )
            elif isinstance(n, Export):
                exports.append(core.Export(n.net, n.at.name, n.run))
            elif isinstance(n, Spacing):
                spacings.append(core.Spacing(n.name, n.a, n.b, n.times))
            elif isinstance(n, Width):
                widths.append(core.Width(n.name, n.nets, n.nm, n.layers))
            elif isinstance(n, SameMetal):
                same_metals.append(core.SameMetal(n.name, n.members, n.coverage))
        return core.Graph(
            tuple(nodes),
            tuple(wires),
            tuple(orders),
            tuple(exports),
            tuple(relations),
            tuple(accesses),
            tuple(spacings),
            tuple(widths),
            tuple(same_metals),
        )

    def python(self) -> str:
        """Export named constructors and references, retaining transformations."""
        refs: dict[Named, str] = {}
        used = {"d", "Design", "Leg", "Routing"}
        lines = [f"    d = Design({self.name!r})"]
        for i, n in enumerate(self.definitions):
            variable = n.name.replace(".", "_")
            if (
                not variable.isidentifier()
                or keyword.iskeyword(variable)
                or variable in used
            ):
                variable = f"item_{i}"
                while variable in used:
                    variable += "_"
            used.add(variable)
            args = f"{n.name!r}"
            if isinstance(n, Bundle):
                call = f"bundle({args}, sources={tuple(t.source for t in n.contacts)!r}, layer={n.layer!r})"
                for j, terminal in enumerate(n.contacts):
                    refs[terminal] = f"{variable}.contacts[{j}]"
            elif isinstance(n, Collector):
                selection = (
                    f"({refs[n.selection[0]]}, {refs[n.selection[1]]})"
                    if isinstance(n.selection, tuple)
                    else refs[n.selection]
                    if n.selection is not None
                    else "None"
                )
                call = f"collect({args}, {refs[n.bundle]}, layer={n.layer!r}, side={n.side!r}, spine={selection}, spine_layer={n.spine_layer!r})"
                for j, member in enumerate(n.members):
                    refs[member] = f"{variable}.members[{j}]"
                for j, access in enumerate(n.accesses):
                    refs[access] = f"{variable}.accesses[{j}]"
                    refs[access.landing] = f"{variable}.accesses[{j}].landing"
                    refs[access.wire] = f"{variable}.accesses[{j}].wire"
                refs[n.spine] = f"{variable}.spine"
                for j, tap in enumerate(n.taps):
                    refs[tap] = f"{variable}.taps[{j}]"
                for j, wire in enumerate(n.wires):
                    refs[wire] = f"{variable}.wires[{j}]"
            elif isinstance(n, Access):
                call = f"access({args}, {refs[n.terminal]}, layer={n.landing.top!r}, side={n.side!r}, bottom={n.landing.bottom!r})"
                refs[n.landing] = f"{variable}.landing"
                refs[n.wire] = f"{variable}.wire"
            elif isinstance(n, Terminal):
                call = f"pin({args}, source={n.source!r})"
                if n.native_area:
                    call = call[:-1] + f", native_area={n.native_area!r})"
            elif isinstance(n, Junction):
                call = f"junction({args}, layer={n.layer!r})"
                if n.reaching:
                    call = call[:-1] + ", reaching=True)"
            elif isinstance(n, Boundary):
                call = f"boundary({args}, layer={n.layer!r}, side={n.side!r})"
            elif isinstance(n, Via) and n.on is not None:
                call = f"land({args}, {refs[n.on]}, top={n.top!r})"
            elif isinstance(n, Via):
                call = f"via({args}, bottom={n.bottom!r}, top={n.top!r}, at={refs[n.at] if n.at else 'None'})"
            elif isinstance(n, Obstacle):
                call = f"obstacle({args})"
            elif isinstance(n, Wire):
                call = f"wire({args}, {refs[n.start]}, {refs[n.end]}, layer={n.layer!r}, direction={n.direction!r})"
                if n.width:
                    call = call[:-1] + f", width={n.width!r})"
                if n.continues:
                    call = call[:-1] + ", continues=True)"
            elif isinstance(n, Path):
                end = "None" if n.free_end else refs[n.end]
                call = f"path({args}, {refs[n.start]}, {end}, layer={n.layer!r}, legs={n.legs!r})"
                for j, segment in enumerate(n.segments):
                    refs[segment] = f"{variable}.segments[{j}]"
                    if segment.end not in refs:
                        refs[segment.end] = f"{variable}.segments[{j}].end"
            elif isinstance(n, Group):
                call = f"group({args}, [{', '.join(refs[m] for m in n.members)}])"
            elif isinstance(n, Derived):
                mapping = ", ".join(f"{refs[a]}: {refs[b]}" for a, b in n.attach)
                free = f", free={list(n.free)!r}" if n.free else ""
                call = f"transform({args}, {refs[n.source]}, kind={n.transform!r}, attach={{{mapping}}}, about=({refs[n.about[0]]}, {refs[n.about[1]]}){free})"
                for source, target in n.pairs:
                    if target not in refs:
                        refs[target] = f"{variable}.counterpart({refs[source]})"
            elif isinstance(n, Order):
                layers = f", layers={list(n.layers)!r}" if n.layers else ""
                call = f"order({args}, {n.direction!r}, [{', '.join(refs[m] for m in n.items)}]{layers})"
            elif isinstance(n, Export):
                call = f"export({args}, {n.net!r}, {refs[n.at]})"
                if n.run:
                    call = call[:-1] + ", run=True)"
            elif isinstance(n, Spacing):
                call = f"spacing({args}, {n.a!r}, {n.b!r}, times={n.times!r})"
            elif isinstance(n, Width):
                call = f"width({args}, {n.nets!r}, {n.nm!r})"
            elif isinstance(n, SameMetal):
                call = f"same_metal({args}, {n.members!r}, coverage={n.coverage!r})"
            else:
                raise LayoutError(f"unsupported definition {n}")
            refs[n] = variable
            lines.append(f"    {variable} = d.{call}")
        return (
            "from ic.ledare.layout.routing.authoring import Design, Leg, Routing\n\n"
            "def build() -> Routing:\n" + "\n".join(lines) + "\n    return d.finish()\n"
        )


class Design:
    def __init__(self, name: str) -> None:
        if not name or name.startswith("$"):
            raise LayoutError("design needs a nonempty name without a $ prefix")
        self.name = name
        self._objects: dict[str, Named] = {}
        self._definitions: list[Named] = []

    def _require(self, *items: Named) -> None:
        for item in items:
            if self._objects.get(item.name) is not item:
                raise LayoutError(
                    f"{self.name}: foreign or stale reference {item.name}"
                )

    def _add(self, item: T) -> T:
        fresh = contents(item)
        local: dict[str, Named] = {}
        for n in fresh:
            existing = self._objects.get(n.name, local.get(n.name))
            if (
                not n.name
                or n.name.startswith("$")
                or (existing is not None and existing is not n)
            ):
                raise LayoutError(f"{self.name}: duplicate or invalid name {n.name!r}")
            local[n.name] = n
        self._objects.update(local)
        self._definitions.append(item)
        return item

    def pin(
        self, name: str, *, source: str, native_area: bool | Literal["auto"] = False
    ) -> Terminal:
        return self._add(Terminal(name, source, native_area))

    def bundle(self, name: str, *, sources: Sequence[str], layer: Layer) -> Bundle:
        if not sources or len(set(sources)) != len(sources):
            raise LayoutError(
                f"{name}: bundle needs nonempty distinct native sources in physical order"
            )
        contacts: list[Terminal] = []
        for source in sources:
            existing = self._objects.get(source)
            if existing is not None:
                if (
                    not isinstance(existing, Terminal)
                    or existing.source != source
                    or not existing.native_area
                ):
                    raise LayoutError(f"{name}: conflicting native source {source}")
                contacts.append(existing)
            else:
                contacts.append(Terminal(source, source, native_area="auto"))
        return self._add(Bundle(name, tuple(contacts), layer))

    def access(
        self,
        name: str,
        terminal: Terminal,
        *,
        layer: Layer,
        side: EscapeSide,
        bottom: Layer = "m1",
    ) -> Access:
        self._require(terminal)
        if side not in ("up", "down"):
            raise LayoutError(f"{name}: access side must be up or down")
        if layer <= bottom:
            raise LayoutError(f"{name}: access layer must be above its native layer")
        landing = Via(name + ".via", bottom, layer)
        wire = Wire(name + ".escape", terminal, landing, bottom, side)
        return self._add(Access(name, (landing, wire), terminal, landing, wire, side))

    def collect(
        self,
        name: str,
        bundle: Bundle,
        *,
        layer: Layer,
        side: EscapeSide | Sequence[EscapeSide],
        spine: Terminal | tuple[Terminal, Terminal] | None = None,
        spine_layer: Layer | None = None,
    ) -> Collector:
        """Gather ``bundle``'s contacts, in its order, on one track of
        ``layer``. Each contact's escape leaves it on ``side``, or on its own
        side where ``side`` gives one per contact: a track between two rows
        whose contacts face it from above and below."""
        self._require(bundle)
        if layer <= bundle.layer or (spine_layer is not None and spine_layer <= layer):
            raise LayoutError(
                f"{name}: collector layers must ascend native, collector, spine"
            )
        # A str is a sequence too: one side for every contact.
        one = isinstance(side, str)
        sides: tuple[EscapeSide, ...] = (
            (cast(EscapeSide, side),) * len(bundle.contacts)
            if isinstance(side, str)
            else tuple(side)
        )
        if (
            len(sides) != len(bundle.contacts)
            or any(s not in ("up", "down") for s in sides)
            or (spine is None) != (spine_layer is None)
        ):
            raise LayoutError(
                f"{name}: select a vertical side, or one for each contact, and "
                "provide spine and spine_layer together"
            )
        if isinstance(spine, tuple):
            self._require(*spine)
            if len(spine) != 2 or not any(
                pair == spine for pair in zip(bundle.contacts, bundle.contacts[1:])
            ):
                raise LayoutError(
                    f"{name}: spine gap needs two adjacent bundle contacts in order"
                )
        elif spine is not None:
            self._require(spine)
            if spine not in bundle.contacts:
                raise LayoutError(f"{name}: spine contact is outside the bundle")
        points: list[Via] = []
        taps: list[Via] = []
        members: list[Group | Via | Wire] = []
        selected: Via | None = None
        for i, pin in enumerate(bundle.contacts):
            if isinstance(spine, tuple) and pin is spine[1]:
                assert spine_layer is not None
                selected = Via(name + ".spine", layer, spine_layer)
                points.append(selected)
                members.append(selected)
            top = spine_layer if pin is spine else layer
            assert top is not None
            via = Via(f"{name}.via{i}", bundle.layer, top)
            wire = Wire(f"{name}.escape{i}", pin, via, bundle.layer, sides[i])
            access = Access(f"{name}.access{i}", (via, wire), pin, via, wire, sides[i])
            members.append(access)
            points.append(via)
            taps.append(via)
            if pin is spine:
                selected = via
        wires = tuple(
            Wire(f"{name}.bus{i}", a, b, layer, "right")
            for i, (a, b) in enumerate(zip(points, points[1:]))
        )
        members.extend(wires)
        members = [
            replace(m, envelope=tuple(points)) if isinstance(m, Access) else m
            for m in members
        ]
        return self._add(
            Collector(
                name,
                tuple(members),
                bundle,
                layer,
                sides[0] if one else sides,
                spine,
                spine_layer,
                selected or points[-1],
                tuple(taps),
                wires,
            )
        )

    def obstacle(self, name: str) -> Obstacle:
        return self._add(Obstacle(name))

    def junction(self, name: str, *, layer: Layer, reaching: bool = False) -> Junction:
        """A point on ``layer``; ``reaching``, the end of one wire at nothing,
        which only its counterparts under a correspondence hold, and which
        the lowering draws as near them as the other relations allow."""
        return self._add(Junction(name, layer, reaching))

    def boundary(self, name: str, *, layer: Layer, side: core.Side) -> Boundary:
        """A point at the cell's edge on ``side``, for one wire on ``layer``
        to end at, leaving the cell's other metal on the wire's side of it:
        a wire up to a "top" boundary reaches the cell's top edge."""
        if side not in ("top", "bottom", "left", "right"):
            raise LayoutError(
                f"{name}: a boundary's side is top, bottom, left or right"
            )
        return self._add(Boundary(name, layer, side))

    def via(
        self, name: str, *, bottom: Layer, top: Layer, at: Point | None = None
    ) -> Via:
        if at is not None:
            self._require(at)
        return self._add(Via(name, bottom, top, at))

    def land(self, name: str, collector: Collector, *, top: Layer) -> Via:
        """A via that lands a column on ``collector``'s track, from the
        track's layer up to ``top``: anywhere along the track, at or between
        its first and last contacts, where the column's other relations put
        it. Its pad on the track's layer is the track's metal, so it is
        ordered against none of the track's contacts, vias or escapes; unlike
        a spine, it takes no contact."""
        self._require(collector)
        if top <= collector.layer:
            raise LayoutError(
                f"{name}: a landing rises from {collector.name}'s track, on "
                f"{collector.layer}, to a layer above it, not {top}"
            )
        return self._add(Via(name, collector.layer, top, on=collector))

    def wire(
        self,
        name: str,
        start: Point,
        end: Point,
        *,
        layer: Layer,
        direction: core.Direction,
        width: int = 0,
        continues: bool = False,
    ) -> Wire:
        """A straight wire on ``layer`` from ``start`` to ``end``, running
        ``direction``, ``width`` nm across (by default its layer's least
        width; the lowering refuses one narrower than that).

        With ``continues``, the wire continues a tap row's rail, whose pin
        ``start`` is, beyond the rail's end, along it (left or right), as a
        picture takes a rail on to the cell's edge: the lowering puts
        ``start`` at the rail's end on the wire's side, in its middle, and
        draws the wire as tall as the rail (``width``, if given, must be
        that), and what else touches the rail joins the wire through the
        rail's metal, without a separation of its own. Where the cell abuts
        its neighbours, such a wire may reach the edge, as an exported one
        may. A wire may continue the rail on from the end of one that
        continues it, the same way and on the same layer, past a via there
        that lands on the continuation. The lowering refuses ``continues``
        from another terminal, in another direction or on another layer,
        and nothing else continues a rail, whatever its width."""
        self._require(start, end)
        if width < 0:
            raise LayoutError(f"{name}: a wire's width is positive, or 0 for the least")
        if continues and not isinstance(start, Terminal):
            before = [
                w
                for w in self._objects.values()
                if isinstance(w, Wire) and w.continues and w.end is start
            ]
            if not before:
                raise LayoutError(
                    f"{name}: a wire continues the terminal at its start, or a "
                    "wire that continues one and ends there"
                )
            if before[0].layer != layer:
                raise LayoutError(
                    f"{name}: continues on {layer} a wire that continues a rail "
                    f"on {before[0].layer}: a rail is continued on its own layer"
                )
        return self._add(Wire(name, start, end, layer, direction, width, continues))

    def path(
        self,
        name: str,
        start: Point,
        end: Point | None = None,
        *,
        layer: Layer,
        legs: Sequence[Leg],
    ) -> Path:
        self._require(start, *((end,) if end else ()))
        if (
            not legs
            or len({l.name for l in legs}) != len(legs)
            or any(not l.name for l in legs)
        ):
            raise LayoutError(f"{name}: needs nonempty uniquely named legs")
        finish = end if end is not None else Junction(name + ".end", layer)
        points = (
            start,
            *(Junction(name + ".after_" + l.name, layer) for l in legs[:-1]),
            finish,
        )
        wires = tuple(
            Wire(name + "." + l.name, points[i], points[i + 1], layer, l.direction)
            for i, l in enumerate(legs)
        )
        return self._add(
            Path(name, start, finish, layer, tuple(legs), wires, end is None)
        )

    def group(self, name: str, members: Sequence[Path | Wire | Via | Group]) -> Group:
        self._require(*members)
        if not members:
            raise LayoutError(f"{name}: empty group")
        return self._add(Group(name, tuple(members)))

    def transform(
        self,
        name: str,
        source: Path | Group,
        *,
        kind: Transform,
        attach: Mapping[Terminal, Terminal],
        about: tuple[Terminal, Terminal],
        free: Sequence[Literal["x", "y"]] = (),
    ) -> Derived:
        """The counterpart of ``source`` under ``kind``, each of its
        terminals attached to another (``attach``), its pairs reflected about
        the centre of ``about``'s two native pins; on an axis in ``free``,
        which ``kind`` must reflect, about a centre that the pairs put where
        they stand, the same for all of them, as a picture's declaration
        over channel lines does across them."""
        self._require(source, *attach, *attach.values(), *about)
        members = contents(source)
        terminals = {n for n in members if isinstance(n, Terminal)}
        if set(attach) != terminals or len(set(attach.values())) != len(attach):
            raise LayoutError(
                f"{name}: attachment map must cover every source terminal exactly once, with distinct targets"
            )
        transformed("right", kind)  # Validate even for a group without wires.
        reflects = {"mirror_x": ("x",), "mirror_y": ("y",), "half_turn": ("x", "y")}
        for axis in free:
            if axis not in reflects[kind]:
                raise LayoutError(
                    f"{name}: free {axis!r}: {kind} doesn't reflect {axis!r}, "
                    "so it has no centre on that axis"
                )
        if len(set(free)) != len(free):
            raise LayoutError(f"{name}: free names an axis twice")
        copies: dict[Named, Named] = {a: b for a, b in attach.items()}

        def copy(n: T) -> T:
            if n in copies:
                return cast(T, copies[n])
            label = name + "." + n.name
            target: Named
            if isinstance(n, Junction):
                target = Junction(label, n.layer, n.reaching)
            elif isinstance(n, Boundary):
                target = Boundary(label, n.layer, transformed_side(n.side, kind))
            elif isinstance(n, Via):
                if n.on is not None and n.on not in members:
                    raise LayoutError(
                        f"{name}: {n.name} lands on {n.on.name}, which the source "
                        "doesn't hold: transform a landing with its collector"
                    )
                target = Via(
                    label,
                    n.bottom,
                    n.top,
                    copy(n.at) if n.at else None,
                    copy(n.on) if n.on else None,
                )
            elif isinstance(n, Wire):
                target = Wire(
                    label,
                    copy(n.start),
                    copy(n.end),
                    n.layer,
                    transformed(n.direction, kind),
                    n.width,
                    n.continues,
                )
            elif isinstance(n, Path):
                target = Path(
                    label,
                    copy(n.start),
                    copy(n.end),
                    n.layer,
                    tuple(Leg(l.name, transformed(l.direction, kind)) for l in n.legs),
                    tuple(copy(s) for s in n.segments),
                    n.free_end,
                )
            elif isinstance(n, Bundle):
                target = Bundle(label, tuple(copy(t) for t in n.contacts), n.layer)
            elif isinstance(n, Access):
                target = Access(
                    label,
                    tuple(copy(m) for m in n.members),
                    copy(n.terminal),
                    copy(n.landing),
                    copy(n.wire),
                    cast(EscapeSide, transformed(n.side, kind)),
                    tuple(copy(v) for v in n.envelope),
                )
            elif isinstance(n, Collector):
                selected = (
                    tuple(copy(t) for t in n.selection)
                    if isinstance(n.selection, tuple)
                    else copy(n.selection)
                    if n.selection is not None
                    else None
                )
                side = (
                    cast(EscapeSide, transformed(n.side, kind))
                    if isinstance(n.side, str)
                    else tuple(cast(EscapeSide, transformed(s, kind)) for s in n.side)
                )
                target = Collector(
                    label,
                    tuple(copy(m) for m in n.members),
                    copy(n.bundle),
                    n.layer,
                    side,
                    cast(Terminal | tuple[Terminal, Terminal] | None, selected),
                    n.spine_layer,
                    copy(n.spine),
                    tuple(copy(t) for t in n.taps),
                    tuple(copy(w) for w in n.wires),
                )
            elif isinstance(n, Group):
                target = Group(label, tuple(copy(m) for m in n.members))
            else:
                raise LayoutError(f"{name}: unsupported transform member {n.name}")
            copies[n] = target
            return cast(T, target)

        copy(source)
        return self._add(
            Derived(
                name,
                source,
                kind,
                tuple(attach.items()),
                about,
                tuple((n, copies[n]) for n in members),
                tuple(free),
            )
        )

    def half_turn(
        self,
        name: str,
        source: Path,
        *,
        start: Terminal,
        end: Terminal | None = None,
        about: tuple[Terminal, Terminal] | None = None,
        free: Sequence[Literal["x", "y"]] = (),
    ) -> Derived:
        if not isinstance(source.start, Terminal) or (
            not source.free_end and not isinstance(source.end, Terminal)
        ):
            raise LayoutError(
                f"{name}: simple half_turn needs native path endpoints; use transform with explicit attachments"
            )
        if source.free_end != (end is None):
            raise LayoutError(
                f"{name}: provide end exactly when the source has an attached end"
            )
        mapping = {source.start: start}
        if isinstance(source.end, Terminal) and end is not None:
            mapping[source.end] = end
        return self.transform(
            name,
            source,
            kind="half_turn",
            attach=mapping,
            about=about or (source.start, start),
            free=free,
        )

    def order(
        self,
        name: str,
        direction: OrderDirection,
        items: Sequence[Point | Wire | Obstacle],
        *,
        layers: Sequence[str] = (),
    ) -> Order:
        """Order ``items`` along an axis; with ``layers``, separate only their
        shapes on those layers, including cut layers such as ``via1``."""
        self._require(*items)
        return self._add(Order(name, direction, tuple(items), tuple(layers)))

    def spacing(
        self,
        name: str,
        a: str | Sequence[str],
        b: str | Sequence[str],
        *,
        times: int,
    ) -> Spacing:
        """Keep the shapes of nets ``a`` (a net, or nets) from those of nets
        ``b``, on each metal from m2 up, at least ``times`` that layer's
        least spacing apart, edge to edge: every order between their items
        keeps it where they face on one layer, and the separation proof asks
        it of every pair of their shapes on one layer, so that a pair that no
        order relates raises ``Unproven``, for an order. ``times`` is a whole
        number of at least 2."""
        sides = tuple(
            (nets,) if isinstance(nets, str) else tuple(nets) for nets in (a, b)
        )
        wrong = spacing_problem(sides[0], sides[1], times)
        if wrong:
            raise LayoutError(f"{self.name}: spacing {name}: {wrong}")
        return self._add(Spacing(name, sides[0], sides[1], times))

    def width(
        self,
        name: str,
        nets: str | Sequence[str],
        nm: int,
        *,
        layers: str | Iterable[str] | None = None,
    ) -> Width:
        """Draw the segments of nets ``nets`` (a net, or nets) on each metal
        from m2 up, or on the metals ``layers`` names (a metal, or a
        collection of metals, from m2 up; an empty one is refused, as it would
        read as the default), ``nm`` wide, rather than at their layers' least
        width:
        the lowering draws them so, refusing a segment on a layer whose
        least width is more, or that its own ``width=`` sizes otherwise, a
        layer that isn't a metal from m2 up, and a width that sizes no
        segment; finish refuses a named layer on which a net has no metal,
        a wire or a via's pad, and a net with no wire on any named layer;
        the nets' segments on other metals keep their least. Where two such
        segments meet at a via, the via's cuts between their layers are
        arrays that fill them (see routing.md, "Wire widths")."""
        stated = (nets,) if isinstance(nets, str) else tuple(nets)
        given, wrong = given_layers(layers)
        on = tuple(sorted(set(given)))
        wrong = wrong or width_problem(stated, nm, on)
        if wrong:
            raise LayoutError(f"{self.name}: width {name}: {wrong}")
        return self._add(Width(name, stated, nm, on))

    def same_metal(
        self, name: str, members: Sequence[str], *, coverage: str
    ) -> SameMetal:
        """Keep the same metal over the gates of matched devices
        ``members``, a group of the module's that asks for it, by
        ``coverage``, on any conductor that the matching test reads: "none",
        no metal of any net over any member's gate, which the lowering
        holds by keeping every shape that it draws off the members' gates,
        each on a side of each gate that its solve chooses, as it chooses
        coordinates; "equal", the same share of each member's gate area
        under each conductor, which it holds by placing each column and
        track that crosses their rows, and keeping any other shape off
        them. Where nothing can hold, it raises ConstraintError with their
        conflict. finish checks the drawn cell, the rows' own metal and
        what is drawn after the routing too."""
        stated = tuple(members)
        wrong = same_metal_problem(stated, coverage)
        if wrong:
            raise LayoutError(f"{self.name}: same_metal {name}: {wrong}")
        return self._add(SameMetal(name, stated, coverage))

    def finish(self) -> Routing:
        return Routing(self.name, tuple(self._definitions))

    def export(
        self, name: str, net: str, at: Wire | Terminal, *, run: bool = False
    ) -> Export:
        """Make `at` the pin of port `net`: a wire, or a native terminal whose
        placed window already carries the net. With `run`, the pin is the
        whole straight run that the wire `at` is in, as the lowering draws
        it: a strap from the cell's bottom edge to its top through vias is
        then one pin rather than a wire between two vias."""
        self._require(at)
        if run and not isinstance(at, Wire):
            raise LayoutError(f"{name}: only a wire is in a straight run to export")
        return self._add(Export(name, net, at, run))
