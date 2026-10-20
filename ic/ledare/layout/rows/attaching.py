"""Intrinsic passive assemblies with declared joins and bounded side accesses.

Device drawings, terminal pads and via footprints precede placement. The only
local connection technique is a straight vertical join of adjacent devices;
side accesses join the enclosing composition's existing m2/m3 corridors.
"""

from __future__ import annotations

from collections.abc import Mapping, Sequence
from dataclasses import dataclass, replace

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import passives, primitives
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect, Transform
from ic.ledare.layout.rows.accessing import Landing
from ic.ledare.layout.rows.dimensions import dimensions
from ic.ledare.layout.rows.plan import (
    Access,
    Passive,
    PassiveStack,
    PassiveTerminal,
    RowsError,
)
from ic.ledare.layout.spacing import clearance
from ic.ledare.layout.tech import Tech


@dataclass(frozen=True)
class PlacedDevice:
    device: Passive
    intrinsic: passives.Drawing
    transform: Transform

    def terminal(self, pin: str) -> Shape:
        return next(
            t.shape for t in self.intrinsic.terminals if t.name == pin
        ).transformed(self.transform)


@dataclass(frozen=True)
class Drawing:
    stack: PassiveStack
    devices: tuple[PlacedDevice, ...]
    shapes: tuple[Shape, ...]
    # Required conductors/cuts for declared joins/accesses, not intrinsic shapes.
    wires: tuple[Shape, ...]
    accesses: tuple[Landing, ...]

    @property
    def bbox(self) -> Rect:
        return Rect.bounding(s.rect for s in self.shapes)


@dataclass(frozen=True)
class PlacedPassives:
    local: Drawing
    transform: Transform = Transform()

    @property
    def stack(self) -> PassiveStack:
        return self.local.stack

    @property
    def bbox(self) -> Rect:
        return self.transform.rect(self.local.bbox)

    def moved(self, dx: int, dy: int) -> PlacedPassives:
        return replace(
            self, transform=Transform(self.transform.x + dx, self.transform.y + dy)
        )


def intrinsic(
    tech: Tech, device: Passive, schematic: Mapping[str, circuit_pb2.Device]
) -> passives.Drawing:
    found = schematic.get(device.name)
    kind = "pdk_" + device.kind
    if found is None or found.WhichOneof("kind") != kind:
        raise RowsError(f"{device.name} is not a schematic {device.kind}")
    try:
        if device.kind == "resistor":
            return passives.resistors(
                tech,
                [(device.name, found.pdk_resistor)],
                (device.name,) if device.flipped else (),
            )
        return passives.capacitor(
            tech, device.name, found.pdk_capacitor, device.contacts
        )
    except passives.PassivesError as error:
        raise RowsError(str(error)) from error


def nets(
    stack: PassiveStack, schematic: Mapping[str, circuit_pb2.Device]
) -> frozenset[str]:
    result: set[str] = set()
    for d in stack.devices:
        found = schematic.get(d.name)
        if found is None or found.WhichOneof("kind") != "pdk_" + d.kind:
            raise RowsError(f"{d.name} is not a schematic {d.kind}")
        if d.kind == "resistor":
            p = found.pdk_resistor
            result.update((p.a, p.b, p.body))
        else:
            c = found.pdk_capacitor
            result.update((c.a, c.b))
    return frozenset(result)


def _via(tech: Tech, terminal: Shape, target: str) -> list[Shape]:
    if terminal.layer == target:
        return []
    bottom, top = sorted((terminal.layer, target), key=tech.conductors.index)
    return primitives.via(
        tech,
        bottom,
        top,
        tech.snap_down(terminal.rect.cx),
        tech.snap_down(terminal.rect.cy),
        terminal.net,
        horizontal={m: True for m in tech.conductors},
        landed=(terminal.layer, target),
    )


def draw(
    tech: Tech,
    stack: PassiveStack,
    schematic: Mapping[str, circuit_pb2.Device],
    accesses: Sequence[Access],
) -> Drawing:
    drawings = [intrinsic(tech, d, schematic) for d in stack.devices]
    indices = {d._identity: i for i, d in enumerate(stack.devices)}

    def terminal(t: PassiveTerminal) -> Shape:
        return next(
            p.shape
            for p in drawings[indices[t.device._identity]].terminals
            if p.name == t.pin
        )

    # Align intrinsic terminal centres before measuring access/via footprints.
    xs = [0]
    joins = {indices[a.device._identity]: (a, b) for a, b in stack.joins}
    pads: list[list[Shape]] = [[] for _ in drawings]
    for i, (upper, lower) in enumerate(zip(drawings, drawings[1:])):
        pair = joins.get(i)
        if pair is None:
            dx = tech.snap_down(upper.bbox.cx) - tech.snap_down(lower.bbox.cx)
        else:
            a, b = (terminal(t) for t in pair)
            if a.net != b.net:
                raise RowsError(
                    f"{stack.name}: straight join terminals are on different nets"
                )
            metal = max((a.layer, b.layer), key=tech.conductors.index)
            pads[i] += _via(tech, a, metal)
            pads[i + 1] += _via(tech, b, metal)
            dx = tech.snap_down(a.rect.cx) - tech.snap_down(b.rect.cx)
        xs.append(xs[-1] + dx)

    def shifted(shapes: Sequence[Shape], dx: int, dy: int = 0) -> list[Shape]:
        return [s.transformed(Transform(dx, dy)) for s in shapes]

    bounds = Rect.bounding(
        s.rect
        for i, d in enumerate(drawings)
        for s in shifted(d.shapes + pads[i], xs[i])
    )
    exits: list[list[Landing]] = [[] for _ in drawings]
    wires = [list(p) for p in pads]
    d = dimensions(tech)
    for access in accesses:
        anchor = access.anchor
        if not isinstance(anchor, PassiveTerminal) or access.within is not stack:
            raise RowsError("passive access belongs to a foreign frame")
        i = indices[anchor.device._identity]
        start = terminal(anchor)
        if start.net != access.net:
            raise RowsError(
                f"access {stack.name}.{access.name}: {anchor.device.name}.{anchor.pin} is on {start.net}, expected {access.net}"
            )
        y = tech.snap_down(start.rect.cy)
        # Single-cut stacks are measured outside every passive plate/marker.
        prototype = _via(
            tech,
            Shape(
                start.layer,
                Rect.centered(0, 0, tech.grid * 2, tech.grid * 2),
                start.net,
            ),
            "m2",
        )
        radius = max(
            [
                d.min_track // 2,
                *(max(abs(s.rect.x0), abs(s.rect.x1)) for s in prototype),
            ]
        )
        space = max(
            *(drawing.clearance for drawing in drawings),
            *(tech.space(m) for m in tech.conductors if m in (start.layer, "m2", "m3")),
        )
        x = (
            tech.snap_down(bounds.x0 - space - radius)
            if access.exit == "left"
            else tech.snap_up(bounds.x1 + space + radius)
        ) - xs[i]
        at = Shape(
            start.layer, Rect.centered(x, y, tech.grid * 2, tech.grid * 2), start.net
        )
        via = _via(tech, at, "m2")
        width = max(
            d.min_track,
            d.via1_m2.width,
            d.via2_m2.width,
            *(s.rect.width for s in via if s.layer == "m2"),
        )
        height = max([d.track, *(s.rect.height for s in via if s.layer == "m2")])
        landing = Rect.centered(
            x, y, tech.snap_up(-(-width // 2)) * 2, tech.snap_up(-(-height // 2)) * 2
        )
        arm = primitives.at_least(
            tech,
            start.layer,
            Rect.centered(
                tech.snap_down(start.rect.cx),
                y,
                tech.width(start.layer),
                tech.width(start.layer),
            ).union(
                Rect.centered(x, y, tech.width(start.layer), tech.width(start.layer))
            ),
        )
        wires[i] += [
            Shape(start.layer, arm, start.net),
            *via,
            Shape("m2", landing, start.net),
        ]
        exits[i].append(Landing(access, landing, start.rect, None, None))

    # Include terminal via pads and access arms in vertical packing. This is
    # one ordered pass; a routing conflict is reported, never retried by search.
    local = [drawing.shapes + wires[i] for i, drawing in enumerate(drawings)]
    ys = [0] * len(drawings)
    ys[-1] = -Rect.bounding(s.rect for s in local[-1]).y0
    rotate = Transform(rotation=270)
    for i in range(len(drawings) - 2, -1, -1):
        upper = shifted(local[i], xs[i])
        lower = shifted(local[i + 1], xs[i + 1], ys[i + 1])
        below, above = (
            Rect.bounding(s.rect for s in lower),
            Rect.bounding(s.rect for s in upper),
        )
        gap = max(drawings[i].clearance, drawings[i + 1].clearance)
        ys[i] = tech.snap_up(
            max(
                below.y1 + gap - above.y0,
                clearance(
                    tech,
                    [s.transformed(rotate) for s in lower],
                    [s.transformed(rotate) for s in upper],
                ),
            )
        )
    placed = tuple(
        PlacedDevice(p, drawing, Transform(x, y))
        for p, drawing, x, y in zip(stack.devices, drawings, xs, ys, strict=True)
    )
    shapes = [s for i, group in enumerate(local) for s in shifted(group, xs[i], ys[i])]
    required = [
        s for i, group in enumerate(wires) for s in shifted(group, xs[i], ys[i])
    ]
    for i, pair in joins.items():
        a = placed[i].terminal(pair[0].pin)
        b = placed[i + 1].terminal(pair[1].pin)
        metal = max((a.layer, b.layer), key=tech.conductors.index)
        x = tech.snap_down(a.rect.cx)
        if x != tech.snap_down(b.rect.cx):
            raise RowsError(f"{stack.name}: straight join terminals are not aligned")
        width = tech.width(metal)
        box = Rect.centered(x, tech.snap_down(a.rect.cy), width, width).union(
            Rect.centered(x, tech.snap_down(b.rect.cy), width, width)
        )
        wire = Shape(
            metal, primitives.at_least(tech, metal, box, horizontal=False), a.net
        )
        required.append(wire)
        shapes.append(wire)
    return Drawing(
        stack,
        placed,
        tuple(shapes),
        tuple(required),
        tuple(a.moved(xs[i], ys[i]) for i, group in enumerate(exits) for a in group),
    )
