"""Independent local stacks, own body regions and deterministic composition.

Local routing incorporates declared bounded exits before packing. Ordered
corridors connect adjacent children. Plans without connection declarations
export shared nets for explicit wiring with Layout's metal operations.
"""

from __future__ import annotations

from collections import Counter
from collections.abc import Collection, Mapping, Sequence
from dataclasses import dataclass, replace

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout.cell import Pin, Shape
from ic.ledare.layout.geometry import Rect, Transform
from ic.ledare.layout.rows import accessing, attaching, connecting, drawing, generating
from ic.ledare.layout.rows.dimensions import dimensions
from ic.ledare.layout.rows.plan import (
    Beside,
    BodyRegion,
    CellRow,
    Edge,
    Part,
    PassiveStack,
    Plan,
    RowsError,
    Seg,
    Stack,
    TapCoverage,
    Taps,
    Transistors,
    leaves,
    stacks,
)
from ic.ledare.layout.spacing import clearance
from ic.ledare.layout.tech import Tech


def occurrences(placement: Stack | Beside) -> dict[str, int]:
    """Module-wide occurrence counts, including both halves of mirrored rows."""
    return dict(
        Counter(
            n
            for s in stacks(placement)
            for r in s.cell_rows()
            if isinstance(r, Transistors)
            for n in r.left + (r.right or ())
        )
    )


def nets(stack: Stack, devices: Mapping[str, circuit_pb2.Mosfet]) -> frozenset[str]:
    found = {r.net for r in stack.cell_rows() if isinstance(r, Taps)}
    for r in stack.cell_rows():
        if isinstance(r, Transistors):
            for name in r.left + (r.right or ()):
                if name not in devices:
                    raise RowsError(
                        f"{stack.name}: {name} is not a MOSFET of the schematic"
                    )
                m = devices[name]
                found.update((m.d, m.g, m.s, m.b))
    return frozenset(found)


def local_ports(
    placement: Beside,
    devices: Mapping[str, circuit_pb2.Mosfet],
    ports: Sequence[str],
    *,
    declared: bool = False,
) -> dict[object, tuple[str, ...]]:
    """Root ports and nets shared with another frame, in deterministic order."""
    leaves = stacks(placement)
    each = {s._identity: nets(s, devices) for s in leaves}
    count = Counter(n for ns in each.values() for n in ns)
    exported = set(ports) | (
        {n for n, count in count.items() if count > 1} if not declared else set()
    )
    order = [*ports, *sorted(exported - set(ports))]
    return {
        s._identity: tuple(n for n in order if n in each[s._identity]) for s in leaves
    }


def _default_bodies(
    placement: Beside, devices: Mapping[str, circuit_pb2.Mosfet]
) -> tuple[tuple[BodyRegion, ...], tuple[TapCoverage, ...]]:
    regions: list[BodyRegion] = []
    coverage: list[TapCoverage] = []
    for stack in stacks(placement):
        rows = stack.cell_rows()
        bulks = {
            devices[n].b: devices[n].polarity
            for r in rows
            if isinstance(r, Transistors)
            for n in r.left
        }
        kinds = [
            bulks[r.net] == circuit_pb2.PMOS
            if isinstance(r, Taps)
            else devices[r.left[0]].polarity == circuit_pb2.PMOS
            for r in rows
        ]
        substrate: list[CellRow] = []
        wells: list[list[CellRow]] = []
        for i, (r, well) in enumerate(zip(rows, kinds, strict=True)):
            if not well:
                substrate.append(r)
            else:
                if i == 0 or not kinds[i - 1]:
                    wells.append([])
                wells[-1].append(r)
        for members in [substrate, *wells]:
            if not members:
                continue
            first = members[0]
            bulk = first.net if isinstance(first, Taps) else devices[first.left[0]].b
            regions.append(
                BodyRegion(
                    kind="substrate" if members is substrate else "well",
                    bulk=bulk,
                    members=tuple(members),
                    source=None,
                )
            )
        for i, r in enumerate(rows):
            if not isinstance(r, Transistors):
                continue
            served = tuple(
                t
                for j, t in enumerate(rows)
                if isinstance(t, Taps)
                and t.net == devices[r.left[0]].b
                and kinds[j] == kinds[i]
                and all(k == kinds[i] for k in kinds[min(i, j) : max(i, j) + 1])
            )
            if not served:
                raise RowsError(f"{stack.name}: row {i} has no local tap")
            coverage.append(TapCoverage(r, served))
    return tuple(regions), tuple(coverage)


def bodies(
    plan: Plan[Beside], devices: Mapping[str, circuit_pb2.Mosfet], *, complete: bool
) -> Plan[Beside]:
    """Complete absent body choices; validate authored membership unchanged.

    This slice constructs separate local rectangles. A region spanning stacks,
    or splitting a contiguous local well, requires a later well construction.
    """
    natural, defaults = _default_bodies(plan.placement, devices)
    if complete:
        plan = replace(
            plan, regions=plan.regions or natural, coverage=plan.coverage or defaults
        )
    expected = {
        frozenset(r._identity for r in region.members): region for region in natural
    }
    seen: set[object] = set()
    for region in plan.regions:
        members = frozenset(r._identity for r in region.members)
        match = expected.get(members)
        if len(members) != len(region.members) or seen & members:
            raise RowsError("body regions have duplicate or overlapping membership")
        seen.update(members)
        if match is None or match.kind != region.kind or match.bulk != region.bulk:
            raise RowsError(
                "body region must match one local substrate region or contiguous well; shared wells are not implemented"
            )
    if seen != set().union(*expected):
        raise RowsError("body regions must cover every row and tap exactly once")
    bulks = {r.bulk for r in plan.regions if r.kind == "substrate"}
    if len(bulks) > 1:
        raise RowsError(
            "local substrate regions are not isolated: conflicting bulk nets "
            + ", ".join(sorted(bulks))
        )
    allowed = {c.row._identity: {t._identity for t in c.taps} for c in defaults}
    covered: set[object] = set()
    for service in plan.coverage:
        token = service.row._identity
        taps = {t._identity for t in service.taps}
        if (
            token in covered
            or len(taps) != len(service.taps)
            or not taps
            or not taps <= allowed.get(token, set())
        ):
            raise RowsError(
                "tap coverage must serve each row once, from its own region without crossing a well boundary"
            )
        covered.add(token)
    if covered != set(allowed):
        raise RowsError("tap coverage must serve every transistor row")
    return plan


def complete(
    tech: Tech,
    plan: Plan[Beside],
    devices: Mapping[str, circuit_pb2.Mosfet],
    ports: Sequence[str],
    passive_devices: Mapping[str, circuit_pb2.Device] | None = None,
    edges: Mapping[str, Edge] | None = None,
    *,
    sensitive: Collection[str] = (),
    aggressors: Collection[str] = (),
) -> Plan[Beside]:
    passive_devices = passive_devices or {}
    _passive_ports(plan, devices, passive_devices, ports)
    plan = connecting.complete(plan)
    connecting.validate(
        plan,
        {
            s._identity: nets(s, devices)
            if isinstance(s, Stack)
            else attaching.nets(s, passive_devices)
            for s in leaves(plan.placement)
        },
    )
    counts = occurrences(plan.placement)
    for name, count in counts.items():
        if name not in devices:
            raise RowsError(f"{name} is not a MOSFET of the schematic")
        total = devices[name].fingers * devices[name].multiplier
        if total % count:
            raise RowsError(
                f"{name} has {total} fingers, which can't be split evenly between its {count} places in the module"
            )
    exported = local_ports(plan.placement, devices, ports, declared=bool(plan.routes))

    def visit(node: Stack | PassiveStack | Beside) -> Stack | PassiveStack | Beside:
        if isinstance(node, PassiveStack):
            attaching.draw(
                tech,
                node,
                passive_devices,
                tuple(a for a in plan.accesses if a.within is node),
            )
            return node
        if isinstance(node, Stack):
            local = Plan(
                placement=node, _ids=plan._ids, _next_id=plan._next_id, source=None
            )
            result = generating.complete(
                tech,
                local,
                devices,
                exported[node._identity],
                counts,
                accesses=tuple(a for a in plan.accesses if a.within is node),
                edges=edges,
                sensitive=sensitive,
                aggressors=aggressors,
            ).placement
            return result
        return replace(node, children=tuple(visit(c) for c in node.children))

    placement = visit(plan.placement)
    assert isinstance(placement, Beside)
    return bodies(plan.with_placement(placement), devices, complete=True)


def _passive_ports(
    plan: Plan[Beside],
    devices: Mapping[str, circuit_pb2.Mosfet],
    passive_devices: Mapping[str, circuit_pb2.Device],
    ports: Sequence[str],
) -> None:
    """This slice uses row columns for root pins; passive-only ports are explicit errors."""
    frames = stacks(plan.placement)
    if not frames:
        raise RowsError("a row composition needs at least one transistor stack")
    row_nets = set().union(*(nets(s, devices) for s in frames))
    named: set[str] = set()
    substrates = {d.b for d in devices.values() if d.polarity == circuit_pb2.NMOS}
    for s in leaves(plan.placement):
        if not isinstance(s, PassiveStack):
            continue
        for d in s.devices:
            if d.name in named:
                raise RowsError(f"{d.name} occurs in more than one passive stack")
            named.add(d.name)
        unsupported = attaching.nets(s, passive_devices) & set(ports) - row_nets
        substrates.update(
            passive_devices[d.name].pdk_resistor.body
            for d in s.devices
            if d.kind == "resistor"
        )
        if unsupported:
            raise RowsError(
                "passive-only root pins are not implemented: "
                + ", ".join(sorted(unsupported))
            )
    if len(substrates) > 1:
        raise RowsError(
            "passive resistor bodies and NMOS bodies share one substrate: conflicting bulk nets "
            + ", ".join(sorted(substrates))
        )


@dataclass(frozen=True)
class PlacedStack:
    """One local drawing and its translation into module coordinates."""

    local: drawing.DrawnRows
    transform: Transform = Transform()

    @property
    def stack(self) -> Stack:
        return self.local.plan.placement

    @property
    def bbox(self) -> Rect:
        return self.transform.rect(self.local.bbox)

    @property
    def pins(self) -> tuple[Pin, ...]:
        return tuple(p.transformed(self.transform) for p in self.local.pins)

    def column(self, net: str, part: Part = "") -> tuple[int, ...]:
        return tuple(x + self.transform.x for x in self.local.column(net, part))

    def moved(self, dx: int, dy: int) -> PlacedStack:
        return replace(
            self, transform=Transform(self.transform.x + dx, self.transform.y + dy)
        )


@dataclass(frozen=True)
class DrawnComposition:
    plan: Plan[Beside]
    stacks: tuple[PlacedStack, ...]
    bbox: Rect
    shapes: tuple[Shape, ...]
    pins: tuple[Pin, ...]
    fingers: Mapping[str, int]
    dummies: tuple[circuit_pb2.Mosfet, ...]
    description: str
    corridors: tuple[connecting.PlacedCorridor, ...] = ()
    passives: tuple[attaching.PlacedPassives, ...] = ()

    @property
    def frames(self) -> tuple[PlacedStack | attaching.PlacedPassives, ...]:
        return (*self.stacks, *self.passives)

    @property
    def accesses(self) -> tuple[accessing.Landing, ...]:
        return tuple(
            a.moved(f.transform.x, f.transform.y)
            for f in self.frames
            for a in f.local.accesses
        )

    def stack(self, stack: Stack) -> PlacedStack:
        """Select by a current stack reference from this completed plan."""
        for frame in self.stacks:
            if frame.stack is stack:
                return frame
        raise RowsError("stack reference does not belong to this drawn plan")

    def frame(
        self, reference: Stack | PassiveStack
    ) -> PlacedStack | attaching.PlacedPassives:
        for f in self.frames:
            if f.stack is reference:
                return f
        raise RowsError("frame reference does not belong to this drawn plan")


@dataclass(frozen=True)
class _Packed:
    frames: tuple[PlacedStack | attaching.PlacedPassives, ...]
    wires: tuple[Shape, ...] = ()
    corridors: tuple[connecting.PlacedCorridor, ...] = ()

    @property
    def bbox(self) -> Rect:
        return Rect.bounding(
            [*(f.bbox for f in self.frames), *(s.rect for s in self.wires)]
        )

    def moved(self, dx: int, dy: int) -> _Packed:
        return _Packed(
            tuple(f.moved(dx, dy) for f in self.frames),
            tuple(s.transformed(Transform(dx, dy)) for s in self.wires),
            tuple(c.moved(dx) for c in self.corridors),
        )


def draw(
    tech: Tech,
    plan: Plan[Beside],
    devices: Mapping[str, circuit_pb2.Mosfet],
    ports: Sequence[str],
    edges: Mapping[str, Edge],
    passive_devices: Mapping[str, circuit_pb2.Device] | None = None,
) -> DrawnComposition:
    passive_devices = passive_devices or {}
    _passive_ports(plan, devices, passive_devices, ports)
    connecting.validate(
        plan,
        {
            s._identity: nets(s, devices)
            if isinstance(s, Stack)
            else attaching.nets(s, passive_devices)
            for s in leaves(plan.placement)
        },
    )
    counts = occurrences(plan.placement)
    exported = local_ports(plan.placement, devices, ports, declared=bool(plan.routes))
    local: dict[object, drawing.DrawnRows] = {}
    for s in stacks(plan.placement):
        projection = Plan(
            placement=s, _ids=plan._ids, _next_id=plan._next_id, source=None
        )
        local[s._identity] = drawing.draw(
            tech,
            projection,
            devices,
            exported[s._identity],
            edges,
            counts,
            accesses=tuple(a for a in plan.accesses if a.within is s),
        )

    bodies(plan, devices, complete=False)
    routing = dimensions(tech)
    passive_drawings = {
        s._identity: attaching.draw(
            tech, s, passive_devices, tuple(a for a in plan.accesses if a.within is s)
        )
        for s in leaves(plan.placement)
        if isinstance(s, PassiveStack)
    }

    def column_rect(frame: PlacedStack, seg: Seg, x: int) -> Rect:
        """The actual local column footprint, including its via pads."""
        own = [
            s.rect
            for s in frame.local.shapes
            if s.layer == "m3" and s.net == seg.net and s.rect.x0 <= x < s.rect.x1
        ]
        if not own:
            raise RowsError(f"stack {frame.stack.name}: missing {seg} column")
        return frame.transform.rect(Rect.bounding(own))

    def flanks(frame: PlacedStack, seg: Seg, x: int, rect: Rect) -> list[Shape]:
        return [
            Shape(
                "m3",
                Rect(
                    s.x + frame.transform.x - routing.column // 2,
                    rect.y0,
                    s.x + frame.transform.x + routing.column // 2,
                    rect.y1,
                ),
                s.net,
            )
            for s in frame.local.shields
            if s.victim == seg and s.victim_x == x
        ]

    def shapes(
        frames: Sequence[PlacedStack | attaching.PlacedPassives], envelope: Rect
    ) -> list[Shape]:
        result = [s.transformed(f.transform) for f in frames for s in f.local.shapes]
        # Reserve exported columns AND their unpinned twins through the envelope
        # before packing, so reach extensions cannot invalidate the spacing.
        for f in frames:
            if not isinstance(f, PlacedStack):
                continue
            for seg in f.local.reach:
                for x in f.local.column(seg.net, seg.part):
                    r = column_rect(f, seg, x)
                    result.append(
                        Shape("m3", Rect(r.x0, envelope.y0, r.x1, envelope.y1), seg.net)
                    )
                    result.extend(
                        flanks(f, seg, x, Rect(r.x0, envelope.y0, r.x1, envelope.y1))
                    )
        return result

    def place(node: Stack | PassiveStack | Beside) -> _Packed:
        if isinstance(node, Stack):
            return _Packed((PlacedStack(local[node._identity]),))
        if isinstance(node, PassiveStack):
            return _Packed(
                (attaching.PlacedPassives(passive_drawings[node._identity]),)
            )
        children = [place(c) for c in node.children]
        first = children[0].bbox
        aligned: list[_Packed] = []
        for child in children:
            box = child.bbox
            dy = first.y0 - box.y0 if node.align == "bottom" else first.y1 - box.y1
            aligned.append(child.moved(0, dy))
        envelope = Rect.bounding(child.bbox for child in aligned)
        placed = aligned[0]
        for index, child in enumerate(aligned[1:], 1):
            box = child.bbox
            envelope = envelope.union(placed.bbox)
            dx = max(
                placed.bbox.x1 + node.min_gap - box.x0,
                clearance(
                    tech,
                    shapes(placed.frames, envelope) + list(placed.wires),
                    shapes(child.frames, envelope) + list(child.wires),
                ),
            )
            gap = next(
                (
                    c
                    for c in plan.corridors
                    if c.within is node and c.between[1] is node.children[index]
                ),
                None,
            )
            lanes = ()
            if gap is not None:
                lane = connecting.lane_positions(tech, gap, placed.bbox.x1)
                lanes = (lane,)
                dx = max(dx, connecting.right_edge(tech, lane) - box.x0)
            dx = tech.snap_up(dx)
            child = child.moved(dx, 0)
            frames = placed.frames + child.frames
            landings = tuple(
                a.moved(f.transform.x, f.transform.y)
                for f in frames
                for a in f.local.accesses
            )
            wires = (
                connecting.draw(
                    tech, [r for r in plan.routes if r.corridor is gap], lanes, landings
                )
                if gap
                else []
            )
            placed = _Packed(
                frames,
                placed.wires + child.wires + tuple(wires),
                placed.corridors + child.corridors + lanes,
            )
        return placed

    packed = place(plan.placement)
    frames, bbox = packed.frames, packed.bbox
    drawn = [s.transformed(f.transform) for f in frames for s in f.local.shapes] + list(
        packed.wires
    )
    pins: list[Pin] = []
    for f in frames:
        if not isinstance(f, PlacedStack):
            continue
        for seg, reach in f.local.reach.items():
            # Extend exported columns and their twins together. Only module
            # ports become root pins; inter-stack nets stay internal.
            for local_x in f.local.column(seg.net, seg.part):
                x = local_x + f.transform.x
                rect = column_rect(f, seg, local_x)
                rect = Rect(
                    rect.x0,
                    bbox.y0 if reach in ("full", "bottom") else rect.y0,
                    rect.x1,
                    bbox.y1 if reach in ("full", "top") else rect.y1,
                )
                drawn.append(Shape("m3", rect, seg.net))
                drawn.extend(flanks(f, seg, local_x, rect))
                if seg.net in ports and any(
                    p.net == seg.net and p.rect.x0 <= x < p.rect.x1 for p in f.pins
                ):
                    pins.append(Pin(seg.net, "m3", rect))
    fingers: Counter[str] = Counter()
    for f in frames:
        if isinstance(f, PlacedStack):
            fingers.update(f.local.fingers)
        else:
            for p in f.stack.devices:
                device = passive_devices[p.name]
                fingers[p.name] += (
                    device.pdk_resistor.multiplier
                    if p.kind == "resistor"
                    else device.pdk_capacitor.multiplier
                )
    return DrawnComposition(
        plan,
        tuple(f for f in frames if isinstance(f, PlacedStack)),
        bbox,
        tuple(drawn),
        tuple(pins),
        dict(fingers),
        drawing.gathered(
            [m for f in frames if isinstance(f, PlacedStack) for m in f.local.dummies]
        ),
        "\n\n".join(
            f"stack {f.stack.name}, axis x = {f.transform.x / 1000:g} um\n{f.local.description}"
            if isinstance(f, PlacedStack)
            else f"passive stack {f.stack.name}, origin = "
            f"({f.transform.x / 1000:g}, {f.transform.y / 1000:g}) um\n{f.stack.describe()}"
            for f in frames
        ),
        packed.corridors,
        tuple(f for f in frames if isinstance(f, attaching.PlacedPassives)),
    )
