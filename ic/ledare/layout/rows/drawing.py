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
pin is an "m3" column over the whole height of the finished cell, at each
of its columns' x (of a net that crosses its image, which has a column on
each side, at the side that its crossing pins only; see `routing.pins`),
and so is the column of a port's twin (see `mirroring`), though it isn't
a pin.

A plan that the generator made from a picture draws what the engine drew
from the picture before it was split into a generator and this library.
Before it routes the rows, `draw` checks their taps and the ports as the
generator does (`validating`), with a picture's errors; a plan's own
validation is to come.
"""

from __future__ import annotations

from collections import defaultdict
from collections.abc import Collection, Mapping, Sequence
from dataclasses import dataclass

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import mos
from ic.ledare.layout.cell import Pin, Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.rows import planning, validating
from ic.ledare.layout.rows.building import facing, shifted, upright
from ic.ledare.layout.rows.channels import PackedChannel
from ic.ledare.layout.rows.dimensions import Dimensions, dimensions
from ic.ledare.layout.rows.mirroring import mirror_map
from ic.ledare.layout.rows.plan import Part, RowsError, RowsPlan, Seg
from ic.ledare.layout.rows.planning import Row, TapRow, lost_nets
from ic.ledare.layout.rows.routing import resolve, twin_map
from ic.ledare.layout.rows.stacking import implants_and_wells, stack
from ic.ledare.layout.rows.taps import check_distances
from ic.ledare.layout.rows.wiring import wires
from ic.ledare.layout.tech import Tech, TechError


@dataclass(frozen=True)
class DrawnRows:
    """The rows as drawn: what `Layout.rows` returns. Lengths in nm, in the
    rows' coordinates (the axis at x = 0)."""

    # The plan drawn: generated, edited or written.
    plan: RowsPlan
    # The extent of the rows' shapes.
    bbox: Rect
    # The x of each segment's "m3" columns' centres, from the left.
    columns: Mapping[Seg, tuple[int, ...]]
    # The segments whose columns span the cell's height: ports' pins (of a
    # port that crosses its image, the pinned side's) and ports' twins. The
    # others span only the channels and rails they join.
    full: frozenset[Seg]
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
    shapes: tuple[Shape, ...]
    pins: tuple[Pin, ...]
    # Fingers drawn of each device.
    fingers: Mapping[str, int]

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
    plan: RowsPlan,
    devices: Mapping[str, circuit_pb2.Mosfet],
    ports: Sequence[str],
) -> DrawnRows:
    """Draws `plan` (see the package's docstring) with `devices`, the
    schematic's MOSFETs by name. Every net in `ports` gets a column over
    the whole height of the cell, its pin. Raises a RowsError, after the
    row's source, if a row is too far from its tap, which shows only once
    the rows are stacked."""
    try:
        return _draw(tech, plan, devices, ports)
    except (TechError, mos.MosError) as error:
        raise RowsError(str(error)) from error


def _draw(
    tech: Tech,
    plan: RowsPlan,
    devices: Mapping[str, circuit_pb2.Mosfet],
    ports: Sequence[str],
) -> DrawnRows:
    device_image, image = mirror_map(plan.rows, devices)
    rows = planning.plan(plan.rows, devices, image, device_image)
    routing = dimensions(tech)
    # Draw each row in its own coordinates, centred, sources and drains up.
    drawn = upright(tech, rows)
    validating.check_taps(rows, drawn)
    validating.check_ports(rows, ports)
    lost = lost_nets(rows, image)
    twins = twin_map(plan.twins)
    built = facing(rows, drawn)
    routes = resolve(tech, rows, built, plan, image, ports, lost, routing)
    columns, channels = routes.columns, routes.channels
    # Place the rows bottom up, the taps across the whole width, and the
    # channels' tracks between the rows.
    offsets = stack(tech, rows, built, channels, routing)
    placed = [shifted(r, 0, dy) for r, dy in zip(built, offsets)]
    _widen_taps(tech, rows, placed, offsets, columns, routing)
    shapes: list[Shape] = []
    for r in placed:
        shapes.extend(r.shapes)
    _place_channels(tech, channels, placed, routing)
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
    # The cell's extent, port pins on full-height columns (of a net that
    # crosses its image, one side's), and the columns of ports' twins over
    # the whole height too, as the pins they mirror.
    bbox = Rect.bounding(s.rect for s in shapes)
    pinned = [s for net in ports for s in sorted(routes.full) if s.net == net]
    pins = [
        Pin(s.net, s.layer, s.rect)
        for s in _full_height(pinned, columns, bbox, routing)
    ]
    shapes.extend(Shape("m3", pin.rect, pin.net) for pin in pins)
    port_twins = sorted(Seg(n) for n in twins if twins[n] in ports and n not in ports)
    shapes.extend(_full_height(port_twins, columns, bbox, routing))
    check_distances(tech, rows, placed)
    fingers: dict[str, int] = defaultdict(int)
    for r in placed:
        for device, count in r.fingers.items():
            fingers[device] += count
    top = len(rows)
    return DrawnRows(
        plan=plan,
        bbox=Rect.bounding(s.rect for s in shapes),
        columns={s: tuple(sorted(xs)) for s, xs in columns.items()},
        full=routes.full | frozenset(port_twins),
        tracks={
            (top - c, track.seg): channel.y0 + track.index * routing.pitch
            for c, channel in channels.items()
            for track in channel.tracks
        },
        channels=tuple(
            tuple(channels[c].y0 + k * routing.pitch for k in range(channels[c].count))
            for c in reversed(range(top + 1))
        ),
        description=_describe(rows, placed, channels, columns, lost, twins),
        shapes=tuple(shapes),
        pins=tuple(pins),
        fingers=dict(fingers),
    )


def _widen_taps(
    tech: Tech,
    rows: Sequence[Row],
    placed: list[mos.Row],
    offsets: Sequence[int],
    columns: Mapping[Seg, list[int]],
    routing: Dimensions,
) -> None:
    """Draws the `placed` tap rows again, across the cell's extent: the
    rows' diffusion, including the 1 um taps' from x = 0, and the
    columns."""
    xs = [r.active.x0 for r in placed] + [r.active.x1 for r in placed]
    for x_list in columns.values():
        xs += [x - routing.column // 2 for x in x_list]
        xs += [x + routing.column // 2 for x in x_list]
    left, right = min(xs), max(xs)
    for i, row in enumerate(rows):
        if isinstance(row, TapRow):
            tap = mos.tap_row(
                tech, row.kind, row.net, tech.snap_down(left), tech.snap_up(right)
            )
            placed[i] = shifted(tap, 0, offsets[i])


def _place_channels(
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


def _full_height(
    segments: Sequence[Seg],
    columns: Mapping[Seg, list[int]],
    bbox: Rect,
    routing: Dimensions,
) -> list[Shape]:
    """The "m3" shapes of `segments` at each of their columns, over the
    height of `bbox`."""
    shapes: list[Shape] = []
    for s in segments:
        for x in columns.get(s, []):
            left = x - routing.column // 2
            rect = Rect(left, bbox.y0, left + routing.column, bbox.y1)
            shapes.append(Shape("m3", rect, s.net))
    return shapes


def _describe(
    rows: Sequence[Row],
    placed: Sequence[mos.Row],
    channels: Mapping[int, PackedChannel],
    columns: Mapping[Seg, list[int]],
    lost: Collection[str],
    twins: Mapping[str, str],
) -> str:
    """The rows' description, for people: rows from the top, with the nets
    of the tracks between them from the top, the columns, and the nets
    without an image, with the twins among them."""
    lines: list[str] = []

    def tracks(c: int) -> None:
        channel = channels.get(c)
        if channel is None or not channel.count:
            return
        by_index: dict[int, list[str]] = defaultdict(list)
        for track in channel.tracks:
            by_index[track.index].append(str(track.seg))
        # A pair's two nets are on all four tracks of its crossings.
        for twist in channel.twists:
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
            mirrored = " | mirrored" if row.symmetric else ""
            lines.append(f"{r.kind} {names}{mirrored} ({side})")
    tracks(0)
    for s in sorted(columns):
        xs = ", ".join(f"{x / 1000:g}" for x in columns[s])
        lines.append(f"column {s} at x = {xs} um")
    if lost:
        pairs = sorted(f"{a} and {b}" for a, b in twins.items() if a < b)
        named = f"; twins: {', '.join(pairs)}" if pairs else ""
        lines.append(f"not mirrored: {', '.join(sorted(lost))}{named}")
    return "\n".join(lines)
