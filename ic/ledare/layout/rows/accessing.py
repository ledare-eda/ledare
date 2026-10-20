"""Bounded side exits, with demands applied before channel packing."""

from __future__ import annotations

from collections.abc import Mapping, Sequence
from dataclasses import dataclass, replace

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import mos, primitives
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.rows.channels import PackedChannel
from ic.ledare.layout.rows.dimensions import Dimensions
from ic.ledare.layout.rows.mirroring import seg
from ic.ledare.layout.rows.plan import (
    Access,
    CellRow,
    Part,
    PassiveTerminal,
    RowsError,
    Seg,
    Taps,
    Terminal,
)
from ic.ledare.layout.rows.routing import Extents, Segments
from ic.ledare.layout.tech import Tech


@dataclass(frozen=True)
class Demand:
    access: Access
    row: int  # bottom up
    channel: int | None
    segment: Seg | None
    x: int
    width: int
    # Intrinsic track interval before extension, or the widened tap rail.
    origin: tuple[int, int]
    mate: tuple[Seg, tuple[int, int]] | None = None


@dataclass(frozen=True)
class Landing:
    """Resolved geometry, checked against the final cell rather than trusted."""

    access: Access
    rect: Rect
    origin: Rect
    channel: int | None  # top down, as the public plan
    segment: Seg | None
    mate: tuple[str, Rect] | None = None

    def moved(self, dx: int, dy: int) -> Landing:
        return replace(
            self,
            rect=self.rect.moved(dx, dy),
            origin=self.origin.moved(dx, dy),
            mate=(self.mate[0], self.mate[1].moved(dx, dy)) if self.mate else None,
        )


def widened_taps(
    tech: Tech,
    built: Sequence[mos.Row],
    columns: Mapping[Seg, list[int]],
    routing: Dimensions,
    shield_x: Sequence[int] = (),
) -> list[mos.Row]:
    """The same intrinsic tap width that drawing uses; no access enlarges diffusion."""
    xs = [x for r in built for x in (r.active.x0, r.active.x1)]
    xs += [
        x + sign * routing.column // 2
        for values in columns.values()
        for x in values
        for sign in (-1, 1)
    ]
    xs += [x + sign * routing.column // 2 for x in shield_x for sign in (-1, 1)]
    left, right = tech.snap_down(min(xs)), tech.snap_up(max(xs))
    return [
        mos.tap_row(tech, r.kind, r.net, left, right) if r.rail is not None else r
        for r in built
    ]


def prepare(
    tech: Tech,
    accesses: Sequence[Access],
    cells: Sequence[CellRow],
    devices: Mapping[str, circuit_pb2.Mosfet],
    built: Sequence[mos.Row],
    segmented: Segments,
    columns: Mapping[Seg, list[int]],
    extents: Mapping[int, Extents],
    mates: Mapping[Seg, Seg],
    routing: Dimensions,
    shield_x: Sequence[int] = (),
) -> tuple[Demand, ...]:
    """Extend the shared interval data before ordering or validating channels.

    The intrinsic envelope is fixed before any exits are added. Calling this in
    completion and validation therefore produces identical resource demands.
    """
    if not accesses:
        return ()
    widened = widened_taps(tech, built, columns, routing, shield_x)
    xs = [
        x for r in widened for shape in r.shapes for x in (shape.rect.x0, shape.rect.x1)
    ]
    xs += [x for e in extents.values() for span in e.tracks.values() for x in span]
    # Rail-to-column stacks have an intermediate m2 pad with minimum area,
    # unlike a via whose m2 is already landed on a channel track.
    column_pads = primitives.via(tech, "m1", "m3", 0, 0, "", landed=("m1", "m3"))
    column_width = max(routing.column, *(s.rect.width for s in column_pads))
    xs += [
        x + sign * column_width // 2
        for values in columns.values()
        for x in values
        for sign in (-1, 1)
    ]
    xs += [x + sign * column_width // 2 for x in shield_x for sign in (-1, 1)]
    radius = max(abs(x) for x in xs)
    width = max(routing.min_track, routing.via1_m2.width, routing.via2_m2.width)
    width = tech.snap_up(-(-width // 2)) * 2
    reach = tech.snap_up(
        radius + max(tech.space(m) for m in ("m1", "m2", "m3")) + width // 2
    )
    demands = []
    originals = {c: dict(e.tracks) for c, e in extents.items()}

    def extend(channel: int, segment: Seg, x: int) -> None:
        for spans in (extents[channel].own, extents[channel].tracks):
            low, high = spans.get(segment, extents[channel].tracks[segment])
            spans[segment] = (min(low, x - width // 2), max(high, x + width // 2))

    for a in accesses:
        anchor = a.anchor
        if isinstance(anchor, PassiveTerminal):
            raise RowsError("a passive terminal cannot belong to a transistor stack")
        row = anchor.row if isinstance(anchor, Terminal) else anchor
        indexes = [
            len(cells) - 1 - i
            for i, r in enumerate(cells)
            if r._identity is row._identity
        ]
        if len(indexes) != 1:
            raise RowsError(f"access {a.name}: row is not owned by this stack")
        i = indexes[0]
        x = reach if a.exit == "right" else -reach
        if isinstance(anchor, Taps):
            if anchor.net != a.net:
                raise RowsError(
                    f"access {a.name}: tap is on {anchor.net}, expected {a.net}"
                )
            rail = widened[i].rail
            assert rail is not None
            demands.append(Demand(a, i, None, None, x, width, (rail.x0, rail.x1)))
            continue
        m = devices.get(anchor.device)
        if m is None or getattr(m, anchor.pin) != a.net:
            actual = getattr(m, anchor.pin) if m is not None else "missing device"
            raise RowsError(
                f"access {a.name}: {anchor.device}.{anchor.pin} is on {actual}, expected {a.net}"
            )
        if anchor.pin == "b":
            raise RowsError(
                f"access {a.name}: bulk has no terminal track; select its tap with rail_side"
            )
        split = a.net in segmented.split
        if split and anchor.segment == "whole":
            raise RowsError(
                f"access {a.name}: {a.net} is split; select a left or right terminal segment"
            )
        part: Part = ("L" if anchor.segment == "left" else "R") if split else ""
        s = Seg(a.net, part)
        ends = [
            e
            for e in segmented.ends
            if e.row == i
            and e.terminal.net == a.net
            and e.terminal.side == ("gate" if anchor.pin == "g" else "sd")
            and seg(segmented.split, a.net, e.terminal.strap.cx) == s
        ]
        if not ends or any(e.rail >= 0 for e in ends):
            raise RowsError(
                f"access {a.name}: terminal has no channel track; select its tap with rail_side"
            )
        channels = {e.channel for e in ends}
        if len(channels) != 1:
            raise RowsError(
                f"access {a.name}: terminal does not resolve to one channel"
            )
        channel = next(iter(channels))
        origin = originals[channel].get(s)
        if origin is None:
            raise RowsError(f"access {a.name}: selected terminal has no {s} track")
        extend(channel, s, x)
        mate = None
        if a.balance == "local_mate":
            other = mates.get(s)
            if other is None or other not in originals[channel]:
                raise RowsError(f"access {a.name}: no local mate track in its channel")
            mate = (other, originals[channel][other])
            extend(channel, other, -x)
            if other != s:
                one, two = extents[channel].tracks[s], extents[channel].tracks[other]
                if (
                    one[0] < two[1] + routing.track_space
                    and two[0] < one[1] + routing.track_space
                ):
                    raise RowsError(
                        f"access {a.name}: balanced exits cross their mate; choose outward exits"
                    )
        demands.append(Demand(a, i, channel, s, x, width, origin, mate))
    return tuple(demands)


def rail_shapes(
    tech: Tech, rail: Rect, demand: Demand, routing: Dimensions
) -> list[Shape]:
    net, x, y = demand.access.net, demand.x, rail.cy
    width = max(rail.height, routing.via1_m1.height)
    # The via is outside the intrinsic conductors; only a short m1 arm grows.
    start = tech.snap_down(rail.cx)
    arm = Rect(min(start, x), y - width // 2, max(start, x), y - width // 2 + width)
    return [
        Shape("m1", arm, net),
        *primitives.via(tech, "m1", "m2", x, y, net, landed=("m1", "m2")),
        Shape("m2", Rect.centered(x, y, demand.width, routing.track), net),
    ]


def reserve_rails(
    tech: Tech, built: Sequence[mos.Row], demands: Sequence[Demand], routing: Dimensions
) -> list[mos.Row]:
    """Include complete rail-exit footprints in row spacing and channel bounds."""
    result = list(built)
    for demand in demands:
        if demand.channel is not None:
            continue
        r = result[demand.row]
        assert r.rail is not None
        added = rail_shapes(tech, r.rail, demand, routing)
        box = Rect.bounding(s.rect for s in added)
        result[demand.row] = replace(
            r,
            shapes=[*r.shapes, *added],
            bottom=min(r.bottom, box.y0),
            top=max(r.top, box.y1),
        )
    return result


def landings(
    demands: Sequence[Demand],
    placed: Sequence[mos.Row],
    channels: Mapping[int, PackedChannel],
    routing: Dimensions,
) -> tuple[Landing, ...]:
    results = []
    for d in demands:
        mate = None
        if d.channel is None:
            rail = placed[d.row].rail
            assert rail is not None
            y, origin = rail.cy, rail
        else:
            ch = channels[d.channel]
            track = next(t for t in ch.tracks if t.seg == d.segment)
            y = ch.y0 + track.index * routing.pitch
            origin = Rect(
                d.origin[0], y - routing.track // 2, d.origin[1], y + routing.track // 2
            )
            if d.mate:
                other = next(t for t in ch.tracks if t.seg == d.mate[0])
                other_y = ch.y0 + other.index * routing.pitch
                if other_y != y:
                    raise RowsError(
                        f"access {d.access.name}: mate tracks must retain one reflected level"
                    )
                mate = (
                    d.mate[0].net,
                    Rect(
                        min(d.mate[1][0], -d.x - d.width // 2),
                        y - routing.track // 2,
                        max(d.mate[1][1], -d.x + d.width // 2),
                        y + routing.track // 2,
                    ),
                )
        results.append(
            Landing(
                d.access,
                Rect.centered(d.x, y, d.width, routing.track),
                origin,
                len(placed) - d.channel if d.channel is not None else None,
                d.segment,
                mate,
            )
        )
    return tuple(results)
