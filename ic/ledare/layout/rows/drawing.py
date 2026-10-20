"""Draws a plan (`draw`): the library's stages in order (see the package's
docstring), the checks between them, the ports' pins, and the rows
described for people (`DrawnRows.description`); and what was drawn, where
(`DrawnRows`).

Each row is drawn in its own coordinates first, and tap rows 1 um wide,
from x = 0 (see `building`). Once the rows are placed, the taps are drawn
again across the whole cell, as far as the rows' diffusion (the 1 um taps'
included) and the columns reach, so a cell whose transistors and columns
end less than 1 um right of the axis is widened there to x = 1 um.
(Measuring only the transistor rows and the columns would change what is
drawn, so it is left for a change of its own.) The channels between rows
are centred in the gaps that `stacking` left for them, and those below the
bottom row and above the top are as tall as their tracks need. A port's
pin is an "m3" column at each of its columns' x (of a net that crosses
its image, which has a column on each side, at the sides that its
crossing pins; see `routing.pins`), which reaches as the port's `Port`
says: over the whole height of the finished cell ("full"), or from the
column's lowest end as `wiring` draws it up to the cell's top ("top"),
or from its highest end down to the bottom ("bottom"). The column of a
port's twin (see `mirroring`) reaches as the port's pins do, though it
isn't a pin.

`draw` gives the dummies that the rows drew at their ends
(`DrawnRows.dummies`), those of one size on one set of nets as one MOSFET,
for the layout to report, as the schematic doesn't have them.

A plan that the generator made from a picture draws what the engine drew
from the picture before it was split into a generator and this library.
Before anything is drawn, `draw` validates the plan (`validating`), which
runs the library's stages up to placing the columns, and continues from
there: a plan that doesn't validate is a PlanError with the problems of
its first stage that has any (see `validating`), and a plan that
validates draws.
"""

from __future__ import annotations

from collections import defaultdict
from collections.abc import Collection, Mapping, Sequence
from dataclasses import dataclass, field

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import mos
from ic.ledare.layout.cell import Pin, Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.rows import accessing, validating
from ic.ledare.layout.rows.building import shifted
from ic.ledare.layout.rows.channels import PackedChannel
from ic.ledare.layout.rows.dimensions import Dimensions
from ic.ledare.layout.rows.plan import (
    Access,
    CellRow,
    Edge,
    Grouped,
    Part,
    Plan,
    Reach,
    RowsError,
    Seg,
    Stack,
    grouped,
)
from ic.ledare.layout.rows.planning import Row, TapRow
from ic.ledare.layout.rows.routing import ShieldColumn, routed, shield_columns
from ic.ledare.layout.rows.stacking import implants_and_wells, stack
from ic.ledare.layout.rows.taps import check_distances
from ic.ledare.layout.rows.wiring import shield_wires, wires
from ic.ledare.layout.tech import Tech, TechError


@dataclass(frozen=True)
class RowPlacement:
    """An attribution candidate, verified against actual shapes at finish."""

    row: CellRow
    active: Rect
    kind: str


@dataclass(frozen=True)
class DrawnRows:
    """The rows as drawn: what `Layout.rows` returns. Lengths in nm, in the
    rows' coordinates (the axis at x = 0)."""

    # The plan drawn: generated, edited or written.
    plan: Plan[Stack]
    # The extent of the rows' shapes.
    bbox: Rect
    # The x of each segment's "m3" columns' centres, from the left.
    columns: Mapping[Seg, tuple[int, ...]]
    # The segments whose columns reach an edge of the cell, and how far:
    # ports' pins (of a port that crosses its image, the pinned sides')
    # and ports' twins' columns, as their ports' `Port`s say. The others
    # span only the channels and rails they join.
    reach: Mapping[Seg, Reach]
    # The y of each segment's track's centre, by channel (from the top, as
    # in the plan) and segment: the tracks of the plan's channels' bands
    # only. A crossing's tracks carry no one segment (each of the
    # four-track crossing's carries both nets, and each side of a net meets
    # two), and are left out; their y are in `channels`.
    tracks: Mapping[tuple[int, Seg], int]
    # By channel, from the top as in the plan: the y of its track indices,
    # bottom up, the crossings' too.
    channels: tuple[tuple[int, ...], ...]
    # What `Layout.describe()` shows.
    description: str
    # The rows' shapes, their wiring's, and last the "m3" shapes of the
    # columns in `reach` that reach an edge: the pins', in the order of
    # `pins`, and then the columns of ports' twins.
    shapes: tuple[Shape, ...]
    pins: tuple[Pin, ...]
    # Fingers drawn of each device.
    fingers: Mapping[str, int]
    # The dummy fingers drawn at the rows' ends (`Transistors.dummies`):
    # those on one set of nets and of one size as one MOSFET, `fingers` of
    # them, in the order of the nets and sizes.
    dummies: tuple[circuit_pb2.Mosfet, ...] = ()
    # Each group's region as drawn, by name: a group that shares its
    # extent, its rows across the cell, from the bottom of its lowest row
    # to the top of its highest, as the rows' routing counts them.
    groups: Mapping[str, Rect] = field(default_factory=dict)
    rows: tuple[RowPlacement, ...] = ()
    accesses: tuple[accessing.Landing, ...] = ()
    shields: tuple[ShieldColumn, ...] = ()

    @property
    def full(self) -> frozenset[Seg]:
        """The segments whose columns span the cell's height: those that
        `reach` says reach "full"."""
        return frozenset(s for s, r in self.reach.items() if r == "full")

    def column(self, net: str, part: Part = "") -> tuple[int, ...]:
        """The x of the columns of `net`'s segment `part` (see `Seg`). A
        KeyError if it has none; for a net split at the axis named whole,
        the KeyError says to name its sides."""
        s = Seg(net, part)
        if s in self.columns:
            return self.columns[s]
        if not part and Seg(net, "L") in self.columns:
            raise KeyError(
                f"{net} is split at the axis, with a column on each side: name "
                f"{net}(L) or {net}(R)"
            )
        raise KeyError(f"{s} has no column")


def draw(
    tech: Tech,
    plan: Plan[Stack],
    devices: Mapping[str, circuit_pb2.Mosfet],
    ports: Sequence[str],
    edges: Mapping[str, Edge] | None = None,
    places: Mapping[str, int] | None = None,
    accesses: Sequence[Access] = (),
) -> DrawnRows:
    """Draws `plan` (see the package's docstring) with `devices`, the
    schematic's MOSFETs by name. Every net in `ports` gets a column, its
    pin, which reaches as the plan's `Port` says; those in `edges` a parent
    joins at the cell's top or bottom edge, which the reach must keep.
    Raises a PlanError if the plan doesn't validate (see `validating`), and
    a RowsError, after the row's source, if a row is too far from its tap,
    which shows only once the rows are stacked."""
    try:
        return _draw(tech, plan, devices, ports, edges, places, accesses)
    except (TechError, mos.MosError) as error:
        raise RowsError(str(error)) from error


def _draw(
    tech: Tech,
    plan: Plan[Stack],
    devices: Mapping[str, circuit_pb2.Mosfet],
    ports: Sequence[str],
    edges: Mapping[str, Edge] | None,
    places: Mapping[str, int] | None,
    accesses: Sequence[Access],
) -> DrawnRows:
    # The rows planned, drawn each in its own coordinates and turned as the
    # plan turns them, their columns placed and their tracks' extents taken,
    # if the plan is valid.
    placement = plan.placement
    valid = validating.checked(tech, placement, devices, ports, edges, places, accesses)
    rows, built, routing = valid.rows, valid.built, valid.routing
    lost, twins = valid.lost, valid.placed.twins
    routes = routed(placement, built, valid.placed, routing)
    columns, channels = routes.columns, routes.channels
    shielding = shield_columns(
        placement.shields, valid.placed.mates, columns, routing.column_pitch
    )
    if valid.accesses:
        built = accessing.widened_taps(
            tech, built, columns, routing, [s.x for s in shielding]
        )
        built = accessing.reserve_rails(tech, built, valid.accesses, routing)
    # Place the rows bottom up, the taps across the whole width, and the
    # channels' tracks between the rows.
    offsets = stack(tech, rows, built, channels, routing)
    placed = [shifted(r, 0, dy) for r, dy in zip(built, offsets)]
    _widen_taps(tech, rows, placed, offsets, columns, routing, [s.x for s in shielding])
    if valid.accesses:
        placed = accessing.reserve_rails(tech, placed, valid.accesses, routing)
    shapes: list[Shape] = []
    for r in placed:
        shapes.extend(r.shapes)
    place_channels(tech, channels, placed, routing)
    rails = {i: row.net for i, row in enumerate(rows) if isinstance(row, TapRow)}
    shapes.extend(
        wires(
            tech,
            placed,
            routes.ends,
            routes.split,
            channels,
            columns,
            routing,
            rails,
            twins,
        )
    )
    shapes.extend(implants_and_wells(tech, placed))
    # The cell's extent; ports' pins on their columns (of a net that
    # crosses its image, the pinned sides'), each reaching as its port's
    # `Port` says; and the columns of ports' twins reaching as the pins
    # they mirror.
    bbox = Rect.bounding(s.rect for s in shapes)
    ordered = sorted(routes.pinned)
    pinned = {s: routes.pinned[s] for net in ports for s in ordered if s.net == net}
    pins = [
        Pin(s.net, s.layer, s.rect)
        for s in _reaching(pinned, columns, shapes, bbox, routing)
    ]
    shapes.extend(Shape("m3", pin.rect, pin.net) for pin in pins)
    port_twins = {
        Seg(n): routes.pinned.get(Seg(twins[n]), "full")
        for n in sorted(twins)
        if twins[n] in ports and n not in ports
    }
    shapes.extend(_reaching(port_twins, columns, shapes, bbox, routing))
    shapes.extend(shield_wires(tech, shielding, shapes, placed, rails, routing))
    reach = {**pinned, **port_twins}
    check_distances(tech, rows, placed)
    extent = Rect.bounding(s.rect for s in shapes)
    groups = grouped(placement.rows)
    regions = {g.group.name: _region(g, placed, extent) for g in groups}
    fingers: dict[str, int] = defaultdict(int)
    for r in placed:
        for device, count in r.fingers.items():
            fingers[device] += count
    top = len(rows)
    return DrawnRows(
        plan=plan,
        bbox=extent,
        columns={s: tuple(sorted(xs)) for s, xs in columns.items()},
        reach=reach,
        tracks={
            (top - c, track.seg): channel.y0 + track.index * routing.pitch
            for c, channel in channels.items()
            for track in channel.tracks
        },
        channels=tuple(
            tuple(channels[c].y0 + k * routing.pitch for k in range(channels[c].count))
            for c in reversed(range(top + 1))
        ),
        description=_describe(rows, placed, channels, columns, reach, lost, twins)
        + _groups_described(groups, regions)
        + "".join(
            f"\nshield {s.victim} at x = {s.victim_x / 1000:g} um "
            f"by {s.net} at x = {s.x / 1000:g} um"
            for s in shielding
        )
        + "".join(f"\n{spacing!r}" for spacing in placement.spacings),
        shapes=tuple(shapes),
        pins=tuple(pins),
        fingers=dict(fingers),
        dummies=gathered([m for r in placed for m in r.dummies]),
        groups=regions,
        rows=tuple(
            RowPlacement(row, built.active, built.kind)
            for row, built in zip(placement.cell_rows(), reversed(placed), strict=True)
        ),
        accesses=accessing.landings(valid.accesses, placed, channels, routing),
        shields=shielding,
    )


def _region(g: Grouped, placed: Sequence[mos.Row], extent: Rect) -> Rect:
    """Group `g`'s region as drawn, its rows `placed` (bottom up) in the
    cell's `extent`: as it shares its extent, its rows across the cell."""
    count = len(placed)
    # The cell's rows are numbered from the top, and `placed` bottom up.
    held = [placed[count - 1 - k] for k in range(g.first, g.last + 1)]
    if not held:
        return Rect(extent.x0, extent.y0, extent.x1, extent.y0)
    return Rect(
        extent.x0,
        min(r.bottom for r in held),
        extent.x1,
        max(r.top for r in held),
    )


def _groups_described(groups: Sequence[Grouped], regions: Mapping[str, Rect]) -> str:
    """The lines of the rows' description for their `groups`, each with its
    extent, columns, rows and region as drawn; none for rows without
    groups, whose description is as it was before groups."""
    lines = []
    for g in groups:
        region = regions[g.group.name]
        held = (
            f"the cell's row {g.first}"
            if g.first == g.last
            else f"the cell's rows {g.first} to {g.last}"
        )
        lines.append(
            f"group {g.group.name} at {g.path}: {g.group.extent}, columns "
            f"{g.group.columns}, {held} from the top, y = {region.y0 / 1000:g} "
            f"to {region.y1 / 1000:g} um"
        )
    return "".join(f"\n{line}" for line in lines)


def gathered(dummies: Sequence[circuit_pb2.Mosfet]) -> tuple[circuit_pb2.Mosfet, ...]:
    """`dummies`, those on one set of nets and of one size as one MOSFET
    with their fingers added up, in the order of their nets and sizes."""
    found: dict[tuple[object, ...], circuit_pb2.Mosfet] = {}
    for m in dummies:
        key = (
            m.d,
            m.g,
            m.s,
            m.b,
            m.cell,
            m.device_class,
            m.polarity,
            m.finger_width_nm,
            m.length_nm,
        )
        if key in found:
            found[key].fingers += m.fingers
        else:
            found[key] = circuit_pb2.Mosfet()
            found[key].CopyFrom(m)
    return tuple(found[key] for key in sorted(found, key=str))


def _widen_taps(
    tech: Tech,
    rows: Sequence[Row],
    placed: list[mos.Row],
    offsets: Sequence[int],
    columns: Mapping[Seg, list[int]],
    routing: Dimensions,
    shield_x: Sequence[int] = (),
) -> None:
    """Draws the `placed` tap rows again, across the cell's extent: the
    rows' diffusion, including the 1 um taps' from x = 0, and the
    columns."""
    xs = [r.active.x0 for r in placed] + [r.active.x1 for r in placed]
    for x_list in columns.values():
        xs += [x - routing.column // 2 for x in x_list]
        xs += [x + routing.column // 2 for x in x_list]
    xs += [x + side * routing.column // 2 for x in shield_x for side in (-1, 1)]
    left, right = min(xs), max(xs)
    for i, row in enumerate(rows):
        if isinstance(row, TapRow):
            tap = mos.tap_row(
                tech, row.kind, row.net, tech.snap_down(left), tech.snap_up(right)
            )
            placed[i] = shifted(tap, 0, offsets[i])


def place_channels(
    tech: Tech,
    channels: Mapping[int, PackedChannel],
    placed: Sequence[mos.Row],
    routing: Dimensions,
) -> None:
    """Sets the y of each channel's track 0: its tracks in the middle of
    the gap between the rows below and above it, or of the height they
    need below the bottom row or above the top one."""
    for c, channel in channels.items():
        low = placed[c - 1].top if c > 0 else None
        high = placed[c].bottom if c < len(placed) else None
        if low is None and high is not None:
            low = high - (
                2 * routing.margin + max(channel.count - 1, 0) * routing.pitch
            )
        if high is None and low is not None:
            high = low + 2 * routing.margin + max(channel.count - 1, 0) * routing.pitch
        assert low is not None and high is not None
        span = (channel.count - 1) * routing.pitch
        channel.y0 = tech.snap_down((low + high - span) // 2)


def _reaching(
    segments: Mapping[Seg, Reach],
    columns: Mapping[Seg, list[int]],
    wired: Sequence[Shape],
    bbox: Rect,
    routing: Dimensions,
) -> list[Shape]:
    """The "m3" shapes of `segments` at each of their columns, reaching as
    each says: over the height of `bbox` ("full"), or from the column's
    lowest end up to its top ("top"), or from its highest end down to its
    bottom ("bottom"). A column's ends are those of the "m3" of its net
    that `wiring` drew across its x (`wired`): the column, and its vias'
    pads, which may pass the column's own ends."""
    m3 = [s for s in wired if s.layer == "m3"]
    shapes: list[Shape] = []
    for s, reach in segments.items():
        for x in columns.get(s, []):
            mine = [t.rect for t in m3 if t.net == s.net and t.rect.x0 <= x < t.rect.x1]
            y0 = bbox.y0 if reach != "top" else min(r.y0 for r in mine)
            y1 = bbox.y1 if reach != "bottom" else max(r.y1 for r in mine)
            left = x - routing.column // 2
            shapes.append(Shape("m3", Rect(left, y0, left + routing.column, y1), s.net))
    return shapes


def _describe(
    rows: Sequence[Row],
    placed: Sequence[mos.Row],
    channels: Mapping[int, PackedChannel],
    columns: Mapping[Seg, list[int]],
    reach: Mapping[Seg, Reach],
    lost: Collection[str],
    twins: Mapping[str, str],
) -> str:
    """The rows' description, for people: rows from the top, with the nets
    of the tracks between them from the top, the columns, with the edge
    that each reaches if it reaches only one (`reach`: a pin's, or a port's
    twin's), and the nets without an image, with the twins among them."""
    lines: list[str] = []

    def tracks(c: int) -> None:
        channel = channels.get(c)
        if channel is None or not channel.count:
            return
        by_index: dict[int, list[str]] = defaultdict(list)
        for track in channel.tracks:
            by_index[track.index].append(str(track.seg))
        # Two tracks carry one net each; all four of a four-track pair
        # carry both nets.
        for twist in channel.twists:
            if twist.style == "two_tracks":
                by_index[twist.lower].append(str(Seg(twist.rising, "X")))
                by_index[twist.upper].append(str(Seg(twist.falling, "X")))
                continue
            for k in (twist.lower, twist.lower + 1, twist.upper, twist.upper + 1):
                by_index[k] += [
                    str(Seg(net, "X")) for net in (twist.rising, twist.falling)
                ]
        text = " | ".join(
            " ".join(sorted(by_index[k])) for k in reversed(range(channel.count))
        )
        lines.append(f"    tracks: {text}")

    for i in reversed(range(len(rows))):
        tracks(i + 1)
        row, r = rows[i], placed[i]
        if isinstance(row, TapRow):
            lines.append(f"{row.kind} {row.net}")
        else:
            side = "sources and drains up" if row.up else "sources and drains down"
            names = " ".join(f"{g.device}x{g.fingers}" for g in row.groups)
            more = " | mirrored" if row.symmetric else ""
            if row.dummies:
                count = "a dummy" if row.dummies == 1 else f"{row.dummies} dummies"
                more += f", {count} at each end"
            lines.append(f"{r.kind} {names}{more} ({side})")
    tracks(0)
    for s in sorted(columns):
        xs = ", ".join(f"{x / 1000:g}" for x in columns[s])
        edge = reach.get(s, "full")
        reaching = f", reaching the {edge} edge" if edge != "full" else ""
        lines.append(f"column {s} at x = {xs} um{reaching}")
    if lost:
        pairs = sorted(f"{a} and {b}" for a, b in twins.items() if a < b)
        named = f"; twins: {', '.join(pairs)}" if pairs else ""
        lines.append(f"not mirrored: {', '.join(sorted(lost))}{named}")
    return "\n".join(lines)
