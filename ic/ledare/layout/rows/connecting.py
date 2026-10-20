"""Finite corridor trees: declarations first, ordered lanes, then fixed geometry."""

from __future__ import annotations

from collections.abc import Mapping, Sequence
from dataclasses import dataclass, replace

from ic.ledare.layout import primitives
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.rows.accessing import Landing
from ic.ledare.layout.rows.dimensions import dimensions
from ic.ledare.layout.rows.plan import (
    Beside,
    Corridor,
    Lane,
    PassiveStack,
    Plan,
    Route,
    RowsError,
    Stack,
    corridor,
    leaves,
)
from ic.ledare.layout.tech import Tech


def _joins(
    node: Stack | PassiveStack | Beside,
) -> list[tuple[Beside, Stack | PassiveStack | Beside, Stack | PassiveStack | Beside]]:
    if not isinstance(node, Beside):
        return []
    return [(node, a, b) for a, b in zip(node.children, node.children[1:])] + [
        join for child in node.children for join in _joins(child)
    ]


def _faces(
    r: Route, left: Stack | PassiveStack | Beside, right: Stack | PassiveStack | Beside
) -> bool:
    a, b = leaves(left)[-1], leaves(right)[0]
    owners = {e.within._identity for e in r.endpoints}
    return owners == {a._identity, b._identity}


def complete(plan: Plan[Beside]) -> Plan[Beside]:
    """Fill absent corridor/lane choices once; anchors and exit sides are authored."""
    if not plan.accesses and not plan.routes and not plan.corridors:
        return plan
    corridors = list(plan.corridors)
    routes = list(plan.routes)
    groups: dict[tuple[object, object], list[int]] = {}
    joins = _joins(plan.placement)
    for i, r in enumerate(routes):
        if r.corridor is not None:
            continue
        found = [(p, a, b) for p, a, b in joins if _faces(r, a, b)]
        if len(found) != 1:
            raise RowsError(
                f"route {r.name}: endpoints must face one adjacent-child gap; declare an explicit path for an interior stack"
            )
        _, a, b = found[0]
        groups.setdefault((a._identity, b._identity), []).append(i)
    for (a_id, b_id), indexes in groups.items():
        p, a, b = next(
            (p, a, b)
            for p, a, b in joins
            if a._identity is a_id and b._identity is b_id
        )
        existing = next(
            (c for c in corridors if c.between[0] is a and c.between[1] is b), None
        )
        if existing is None:
            k = len(corridors)
            while any(c.name == f"gap_{k}" for c in corridors):
                k += 1
            existing = corridor(
                f"gap_{k}",
                within=p,
                between=(a, b),
                lanes=tuple(routes[i].name for i in indexes),
            )
            corridors.append(existing)
        for i in indexes:
            routes[i] = replace(routes[i], corridor=existing)
    used = {r.lane._identity for r in routes if r.lane is not None}
    for i, r in enumerate(routes):
        assert r.corridor is not None
        if r.lane is None:
            available = [l for l in r.corridor.lanes if l._identity not in used]
            lane = next(
                (l for l in available if l.name == r.name), next(iter(available), None)
            )
            if lane is None:
                raise RowsError(
                    f"route {r.name}: corridor {r.corridor.name} has no unused lane"
                )
            used.add(lane._identity)
            routes[i] = replace(r, lane=lane)
    return replace(plan, corridors=tuple(corridors), routes=tuple(routes))


def validate(plan: Plan[Beside], local_nets: Mapping[object, frozenset[str]]) -> None:
    """Binding topology and complete connectivity demands across participating stacks."""
    if not plan.accesses and not plan.routes and not plan.corridors:
        return
    used: set[object] = set()
    lanes: set[object] = set()
    for r in plan.routes:
        c = r.corridor
        if c is None or r.lane is None:
            raise RowsError(
                f"route {r.name}: corridor/lane is incomplete; call layout.plan first"
            )
        if not _faces(r, *c.between):
            raise RowsError(
                f"route {r.name}: endpoint stack is hidden behind a child; declare a path through the child corridors"
            )
        left, right = leaves(c.between[0])[-1], leaves(c.between[1])[0]
        for a in r.endpoints:
            want = "right" if a.within is left else "left"
            if a.within is not left and a.within is not right:
                raise RowsError(f"route {r.name}: foreign endpoint {a.name}")
            if a.exit != want:
                raise RowsError(
                    f"route {r.name}: {a.within.name}.{a.name} exits {a.exit}, away from corridor {c.name}"
                )
            used.add(a._identity)
        if r.lane._identity in lanes:
            raise RowsError(f"route {r.name}: lane {r.lane.name} is already used")
        lanes.add(r.lane._identity)
    if used != {a._identity for a in plan.accesses}:
        raise RowsError("every declared access must belong to a route")
    joins = [(c.between[0]._identity, c.between[1]._identity) for c in plan.corridors]
    if len(set(joins)) != len(joins):
        raise RowsError("one corridor owns each adjacent-child gap")
    for net in sorted({n for ns in local_nets.values() for n in ns}):
        owners = {s for s, ns in local_nets.items() if net in ns}
        if len(owners) < 2:
            continue
        reached = {
            next(s._identity for s in leaves(plan.placement) if s._identity in owners)
        }
        for _ in range(len(owners)):
            for r in plan.routes:
                members = {a.within._identity for a in r.endpoints}
                if r.net == net and members & reached:
                    reached |= members
        if reached != owners:
            raise RowsError(
                f"shared net {net}: declared routes do not connect all its stacks"
            )


@dataclass(frozen=True)
class PlacedCorridor:
    corridor: Corridor
    xs: tuple[int, ...]

    def moved(self, dx: int) -> PlacedCorridor:
        return replace(self, xs=tuple(x + dx for x in self.xs))

    def x(self, lane: Lane) -> int:
        for own, x in zip(self.corridor.lanes, self.xs, strict=True):
            if lane is own:
                return x
        raise RowsError("lane is foreign or stale in the drawn corridor")


def lane_dimensions(tech: Tech) -> tuple[int, int]:
    d = dimensions(tech)
    pad = primitives.via_pad(tech, "m3", "via2", horizontal=False)
    width = max(d.column, pad.width)
    cut = tech.cut("via2")
    pitch = max(
        width + tech.space("m3"),
        d.via2_m2.width + tech.space("m2"),
        cut.size_nm + cut.space_nm,
    )
    return width, tech.snap_up(pitch)


def _edge_clearance(tech: Tech) -> int:
    width, _ = lane_dimensions(tech)
    d = dimensions(tech)
    cut = tech.cut("via2")
    return tech.snap_up(
        max(
            width // 2 + tech.space("m3"),
            d.via2_m2.width // 2 + tech.space("m2"),
            cut.size_nm // 2 + cut.space_nm,
        )
    )


def lane_positions(tech: Tech, c: Corridor, left: int) -> PlacedCorridor:
    _, pitch = lane_dimensions(tech)
    x = tech.snap_up(left + _edge_clearance(tech))
    return PlacedCorridor(c, tuple(x + i * pitch for i in range(len(c.lanes))))


def right_edge(tech: Tech, placed: PlacedCorridor) -> int:
    return placed.xs[-1] + _edge_clearance(tech)


def route_shapes(
    tech: Tech, r: Route, x: int, endpoints: Sequence[Landing]
) -> list[Shape]:
    """One declared m2-arm/m3-trunk tree. No path search or retry."""
    d = dimensions(tech)
    width, _ = lane_dimensions(tech)
    ys = [a.rect.cy for a in endpoints]
    trunk = Rect(
        x - width // 2, min(ys) - width // 2, x + width // 2, max(ys) + width // 2
    )
    trunk = primitives.at_least(tech, "m3", trunk, horizontal=False)
    result = [Shape("m3", trunk, r.net)]
    for a in endpoints:
        y = a.rect.cy
        result.append(
            Shape(
                "m2",
                Rect(
                    min(x - d.via2_m2.width // 2, a.rect.x0),
                    y - d.track // 2,
                    max(x + d.via2_m2.width // 2, a.rect.x1),
                    y + d.track // 2,
                ),
                r.net,
            )
        )
        result.extend(
            primitives.via(tech, "m2", "m3", x, y, r.net, landed=("m2", "m3"))
        )
    return result


def draw(
    tech: Tech,
    routes: Sequence[Route],
    corridors: Sequence[PlacedCorridor],
    landings: Sequence[Landing],
) -> list[Shape]:
    result: list[Shape] = []
    for r in routes:
        c = next(c for c in corridors if c.corridor is r.corridor)
        assert r.lane is not None
        points = [
            next(a for a in landings if a.access is endpoint)
            for endpoint in r.endpoints
        ]
        result.extend(route_shapes(tech, r, c.x(r.lane), points))
    return result
