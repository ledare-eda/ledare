"""Check declared exits and corridor trees against the actual finished cell."""

from collections import defaultdict
from collections.abc import Sequence

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import primitives
from ic.ledare.layout.cell import Cell, Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.rows import accessing, connecting, drawing, routing, validating
from ic.ledare.layout.rows.building import shifted
from ic.ledare.layout.rows.composition import DrawnComposition, occurrences
from ic.ledare.layout.rows.dimensions import dimensions
from ic.ledare.layout.rows.plan import Terminal, stacks
from ic.ledare.layout.spacing import obstacles_of
from ic.ledare.layout.tech import Tech


def covered(rect: Rect, actual: Sequence[Rect]) -> bool:
    """Exact coverage by a union, accepting fractured or coalesced conductors."""
    missing = [rect]
    for shape in actual:
        remains = []
        for r in missing:
            if not r.overlaps(shape):
                remains.append(r)
                continue
            x0, x1 = max(r.x0, shape.x0), min(r.x1, shape.x1)
            y0, y1 = max(r.y0, shape.y0), min(r.y1, shape.y1)
            if r.x0 < x0:
                remains.append(Rect(r.x0, r.y0, x0, r.y1))
            if x1 < r.x1:
                remains.append(Rect(x1, r.y0, r.x1, r.y1))
            if r.y0 < y0:
                remains.append(Rect(x0, r.y0, x1, y0))
            if y1 < r.y1:
                remains.append(Rect(x0, y1, x1, r.y1))
        missing = remains
        if not missing:
            return True
    return not missing


def check(
    tech: Tech,
    cell: Cell,
    drawn: DrawnComposition,
    module: circuit_pb2.Module,
    *,
    obstacle_shapes: Sequence[Shape] | None = None,
) -> list[str]:
    problems: list[str] = []
    actual: dict[tuple[str, str], list[Rect]] = defaultdict(list)
    for s in cell.shapes:
        actual[(s.layer, s.net)].append(s.rect)
    envelope = cell.bbox
    ports = {p.name for p in module.ports}
    for frame in drawn.stacks:
        for pin in frame.local.pins:
            # Without declared routes, local exports also include shared
            # internal nets. Only schematic ports require root pin geometry.
            if pin.net not in ports:
                continue
            reach = next(p.reach for p in frame.stack.ports if p.net == pin.net)
            local = frame.transform.rect(pin.rect)
            required = Rect(
                local.x0,
                envelope.y0 if reach in ("full", "bottom") else local.y0,
                local.x1,
                envelope.y1 if reach in ("full", "top") else local.y1,
            )
            if not covered(required, actual[(pin.layer, pin.net)]) or not covered(
                required,
                [
                    p.rect
                    for p in cell.pins
                    if p.net == pin.net and p.layer == pin.layer
                ],
            ):
                problems.append(
                    f"stack {frame.stack.name}: root pin {pin.net} does not reach the final cell envelope"
                )
    if not drawn.plan.routes:
        return problems
    d = dimensions(tech)
    expected: list[tuple[str, Shape]] = []
    landings = drawn.accesses
    if len(landings) != len(drawn.plan.accesses) or {
        id(a.access) for a in landings
    } != {id(a) for a in drawn.plan.accesses}:
        return ["access bindings must cover the current plan exactly once"]
    if len(drawn.corridors) != len(drawn.plan.corridors) or {
        id(c.corridor) for c in drawn.corridors
    } != {id(c) for c in drawn.plan.corridors}:
        return ["corridor bindings must cover the current plan exactly once"]
    # Resolve the declaration afresh, using the rows' attributed positions.
    # In particular neither a stored origin, mate, segment nor track-y map
    # can retarget a required exit to some other surviving same-net metal.
    devices = {
        m.name: m.mosfet
        for m in module.netlist.devices
        if m.WhichOneof("kind") == "mosfet"
    }
    declared: dict[object, accessing.Landing] = {}
    counts = occurrences(drawn.plan.placement)
    for frame in drawn.stacks:
        own = tuple(a for a in drawn.plan.accesses if a.within is frame.stack)
        valid = validating.checked(
            tech,
            frame.stack,
            devices,
            tuple(p.net for p in frame.stack.ports),
            places=counts,
            accesses=own,
        )
        routed = routing.routed(frame.stack, valid.built, valid.placed, valid.routing)
        shielding = routing.shield_columns(
            frame.stack.shields, valid.placed.mates, routed.columns, d.column_pitch
        )
        built = accessing.widened_taps(
            tech, valid.built, routed.columns, d, [s.x for s in shielding]
        )
        built = accessing.reserve_rails(tech, built, valid.accesses, d)
        placed = [
            shifted(r, 0, p.active.y0 - r.active.y0)
            for r, p in zip(built, reversed(frame.local.rows), strict=True)
        ]
        drawing.place_channels(tech, routed.channels, placed, d)
        for resolved in accessing.landings(valid.accesses, placed, routed.channels, d):
            declared[resolved.access._identity] = resolved.moved(
                frame.transform.x, frame.transform.y
            )
    for a in landings:
        label = f"access {a.access.within.name}.{a.access.name}"
        if a != declared[a.access._identity]:
            problems.append(
                f"{label}: landing binding differs from its declared terminal or rail, capacity or mate"
            )
            # Check the required geometry even if a damaged binding describes
            # an easier path that happens to exist elsewhere.
            a = declared[a.access._identity]
        frame = drawn.stack(a.access.within)
        local = next(p for p in frame.local.accesses if p.access is a.access)
        if a.rect.height != d.track or a.rect.width != max(
            d.min_track, d.via1_m2.width, d.via2_m2.width
        ):
            problems.append(f"{label}: landing has the wrong capacity")
        anchor = a.access.anchor
        row = anchor.row if isinstance(anchor, Terminal) else anchor
        index = next(i for i, r in enumerate(frame.stack.cell_rows()) if r is row)
        row_box = frame.transform.rect(frame.local.rows[index].active)
        if isinstance(anchor, Terminal):
            up = (anchor.pin == "g") == (anchor.row.sd == "down")
            channel = index if up else index + 1
            y = frame.local.tracks.get((channel, a.segment))
            if (
                local.channel != channel
                or y is None
                or a.rect.cy != y + frame.transform.y
            ):
                problems.append(
                    f"{label}: landing does not follow its declared terminal channel"
                )
            if a.origin.cy != a.rect.cy or a.origin.height != d.track:
                problems.append(
                    f"{label}: terminal-track origin differs from its landing level"
                )
            expected.append((label, Shape("m2", a.origin.union(a.rect), a.access.net)))
        else:
            if (
                a.channel is not None
                or not row_box.y0 <= a.rect.cy <= row_box.y1
                or a.origin.cy != a.rect.cy
            ):
                problems.append(f"{label}: rail exit does not follow its declared tap")
            width = max(a.origin.height, d.via1_m1.height)
            start = tech.snap_down(a.origin.cx)
            arm = Rect(
                min(start, a.rect.cx),
                a.rect.cy - width // 2,
                max(start, a.rect.cx),
                a.rect.cy - width // 2 + width,
            )
            expected.extend(
                (label, s)
                for s in (
                    Shape("m1", a.origin, a.access.net),
                    Shape("m1", arm, a.access.net),
                    *primitives.via(
                        tech,
                        "m1",
                        "m2",
                        a.rect.cx,
                        a.rect.cy,
                        a.access.net,
                        landed=("m1", "m2"),
                    ),
                )
            )
        if a.access.exit == "right" and a.rect.x0 <= max(
            frame.transform.rect(r.active).x1 for r in frame.local.rows
        ):
            problems.append(f"{label}: right landing lies inside its rows")
        if a.access.exit == "left" and a.rect.x1 >= min(
            frame.transform.rect(r.active).x0 for r in frame.local.rows
        ):
            problems.append(f"{label}: left landing lies inside its rows")
        expected.append((label, Shape("m2", a.rect, a.access.net)))
        if a.access.balance == "local_mate":
            if a.mate is None or a.mate[1].cy != a.rect.cy:
                problems.append(f"{label}: missing reflected mate stub")
            else:
                expected.append((label, Shape("m2", a.mate[1], a.mate[0])))
    resolved_corridors: dict[object, connecting.PlacedCorridor] = {}
    for c in drawn.corridors:
        left_stacks = stacks(c.corridor.between[0])
        right_stacks = stacks(c.corridor.between[1])
        left = max(drawn.stack(s).bbox.x1 for s in left_stacks)
        right = min(drawn.stack(s).bbox.x0 for s in right_stacks)
        resolved = connecting.lane_positions(tech, c.corridor, left)
        resolved_corridors[c.corridor._identity] = resolved
        if c.xs != resolved.xs or right < connecting.right_edge(tech, resolved):
            problems.append(
                f"corridor {c.corridor.name}: lane placement or capacity differs from its declaration"
            )
    # Derive required arms/trunks/vias from declarations and independently
    # checked landings. Do not read the generator's route shape list.
    for r in drawn.plan.routes:
        assert r.corridor is not None
        c = resolved_corridors[r.corridor._identity]
        assert r.lane is not None
        endpoints = [next(a for a in landings if a.access is e) for e in r.endpoints]
        x = c.x(r.lane)
        width, _ = connecting.lane_dimensions(tech)
        ys = [a.rect.cy for a in endpoints]
        trunk = primitives.at_least(
            tech,
            "m3",
            Rect(
                x - width // 2,
                min(ys) - width // 2,
                x + width // 2,
                max(ys) + width // 2,
            ),
            horizontal=False,
        )
        label = f"route {r.name} in {c.corridor.name}.{r.lane.name}"
        expected.append((label, Shape("m3", trunk, r.net)))
        for a in endpoints:
            arm = Rect(
                min(a.rect.x0, x - d.via2_m2.width // 2),
                a.rect.cy - d.track // 2,
                max(a.rect.x1, x + d.via2_m2.width // 2),
                a.rect.cy + d.track // 2,
            )
            expected.append((label, Shape("m2", arm, r.net)))
            expected.extend(
                (label, s)
                for s in primitives.via(
                    tech, "m2", "m3", x, a.rect.cy, r.net, landed=("m2", "m3")
                )
            )
    obstacles = obstacles_of(
        tech, cell.shapes if obstacle_shapes is None else obstacle_shapes
    )
    reported: set[tuple[str, str, str]] = set()
    for label, shape in expected:
        if not covered(shape.rect, actual[(shape.layer, shape.net)]):
            key = (label, shape.layer, "missing")
            if key not in reported:
                problems.append(
                    f"{label}: missing declared {shape.layer} path or landing at {shape.rect}"
                )
                reported.add(key)
        own = obstacles_of(tech, [shape])[0]
        for o in obstacles:
            if o.shape.layer != shape.layer:
                continue
            space = max(o.space, own.space)
            if shape.rect.grown(space).overlaps(o.shape.rect):
                if (
                    o.joins
                    and o.shape.net == shape.net
                    and (
                        shape.rect.touches(o.shape.rect)
                        or covered(
                            shape.rect.union(o.shape.rect),
                            actual[(shape.layer, shape.net)],
                        )
                    )
                ):
                    continue
                key = (label, shape.layer, o.shape.net)
                if key not in reported:
                    problems.append(
                        f"{label}: {shape.layer} conflicts with {o.shape.net} at {o.shape.rect}; change exits, local track order or corridor lane order"
                    )
                    reported.add(key)
    return problems
