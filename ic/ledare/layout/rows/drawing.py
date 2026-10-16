"""Lays a picture out (`draw`): the stages in order (see the package's
docstring), the checks between them, the ports' pins, and the rows
described for people (`Rows.description`).

Each row is drawn in its own coordinates first, and tap rows 1 um wide,
from x = 0: the tap checks, routing and stacking need only their height,
which doesn't depend on their width. Once the rows are placed, the taps
are drawn again across the whole cell, as far as the rows' diffusion (the
1 um taps' included) and the columns reach, so a cell whose transistors
and columns end less than 1 um right of the axis is widened there to
x = 1 um. (Measuring only the transistor rows and the columns would
change what is drawn, so it is left for a change of its own.) The
channels between rows are centred in the gaps that `stacking` left for
them, and those below the bottom row and above the top are as tall as
their tracks need. A port's pin is an "m3" column over the whole height of
the finished cell, at each of its columns' x (of a net that crosses its
image, which has a column on each side, at its pin's side's only; see
`mirroring.pin_side`), and so is the column of a port's twin (see
`mirroring`), though it isn't a pin.
"""

from __future__ import annotations

from collections import defaultdict
from collections.abc import Collection, Mapping, Sequence
from dataclasses import dataclass

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import mos
from ic.ledare.layout.cell import Pin, Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.rows.building import build_mos, shifted
from ic.ledare.layout.rows.channels import Channel
from ic.ledare.layout.rows.dimensions import Dimensions, dimensions
from ic.ledare.layout.rows.mirroring import Seg, label, mirror_map
from ic.ledare.layout.rows.picture import parse
from ic.ledare.layout.rows.plan import RowsError
from ic.ledare.layout.rows.planning import (
    MosRow,
    Row,
    TapRow,
    lost_nets,
    orientations,
    plan,
    sides,
    twin_nets,
)
from ic.ledare.layout.rows.routing import Routes, routed
from ic.ledare.layout.rows.stacking import implants_and_wells, stack
from ic.ledare.layout.rows.taps import check_taps
from ic.ledare.layout.rows.wiring import wires
from ic.ledare.layout.tech import Tech, TechError


@dataclass
class Rows:
    """The rows as laid out: shapes and pins, and a description."""

    shapes: list[Shape]
    pins: list[Pin]
    fingers: dict[str, int]
    description: str
    bbox: Rect


def draw(
    tech: Tech,
    picture: str,
    devices: Mapping[str, circuit_pb2.Mosfet],
    ports: Sequence[str],
) -> Rows:
    """Lays out `picture` (see the package's docstring) with `devices`,
    the schematic's MOSFETs by name. Every net in `ports` gets a column
    over the whole height of the cell, its pin."""
    try:
        return _draw(tech, picture, devices, ports)
    except (TechError, mos.MosError) as error:
        raise RowsError(str(error)) from error


# Ways of turning the rows that `_first_routed` tries, cheapest first,
# before it gives up: enough for any picture of up to 8 rows of transistors.
_TRIES = 256


def _draw(
    tech: Tech,
    picture: str,
    devices: Mapping[str, circuit_pb2.Mosfet],
    ports: Sequence[str],
) -> Rows:
    lines = parse(picture)
    device_image, image = mirror_map(lines, devices)
    rows = plan(lines, devices, image, device_image)
    ways = orientations(rows)
    routing = dimensions(tech)
    # Draw each row in its own coordinates, centred, sources and drains up.
    upright = [
        build_mos(tech, row)
        if isinstance(row, MosRow)
        else mos.tap_row(tech, row.kind, row.net, 0, 1000)
        for row in rows
    ]
    # Taps first: a port that is a bulk net without its tap row isn't in
    # the rows either, and the tap is what is missing.
    check_taps(tech, rows, upright, distances=False)
    _check_ports(rows, ports)
    # Nets of mirrored rows whose terminals mirror to more than one net have
    # no image. Two of them that mirror only to each other are twins, whose
    # columns and tracks are placed as mirror images are, but for tracks
    # that would overlap, which are each their own mirror image; the
    # others' columns go where their terminals are, and their tracks are
    # their own mirror images. Other nets of a symmetric layout are their
    # own images.
    lost = lost_nets(rows, image)
    twins = twin_nets(rows, lost)
    routes = _first_routed(
        tech, rows, upright, ways, image, ports, lost, twins, routing
    )
    built, ends = routes.built, routes.ends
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
        wires(tech, placed, ends, routes.seg, channels, columns, routing, rails, twins)
    )
    shapes.extend(implants_and_wells(tech, placed))
    # The cell's extent, port pins on full-height columns (of a net that
    # crosses its image, one side's), and the columns of ports' twins over
    # the whole height too, as the pins they mirror.
    bbox = Rect.bounding(s.rect for s in shapes)
    pinned = [s for net in ports for s in sorted(routes.full) if s[0] == net]
    pins = [
        Pin(s.net, s.layer, s.rect)
        for s in _full_height(pinned, columns, bbox, routing)
    ]
    shapes.extend(Shape("m3", pin.rect, pin.net) for pin in pins)
    port_twins = sorted((n, "") for n in twins if twins[n] in ports and n not in ports)
    shapes.extend(_full_height(port_twins, columns, bbox, routing))
    check_taps(tech, rows, placed)
    fingers: dict[str, int] = defaultdict(int)
    for r in placed:
        for device, count in r.fingers.items():
            fingers[device] += count
    return Rows(
        shapes=shapes,
        pins=pins,
        fingers=dict(fingers),
        description=_describe(rows, placed, channels, columns, lost, twins),
        bbox=Rect.bounding(s.rect for s in shapes),
    )


def _check_ports(rows: Sequence[Row], ports: Sequence[str]) -> None:
    """Checks that every port is on a transistor or a tap of the rows."""
    nets = {row.net for row in rows if isinstance(row, TapRow)}
    for row in rows:
        if isinstance(row, MosRow):
            nets.update(*sides(row))
    for net in ports:
        if net not in nets:
            raise RowsError(f"port {net} is not on any transistor or tap in the rows")


def _first_routed(
    tech: Tech,
    rows: Sequence[Row],
    upright: Sequence[mos.Row],
    ways: Sequence[tuple[bool, ...]],
    image: Mapping[str, str],
    ports: Sequence[str],
    lost: Collection[str],
    twins: Mapping[str, str],
    routing: Dimensions,
) -> Routes:
    """The rows turned to join nets in as few places as possible, or if a
    channel's tracks can't be ordered then, the next fewest, and routed."""
    errors: list[RowsError] = []
    for ups in ways[:_TRIES]:
        try:
            return routed(tech, rows, upright, ups, image, ports, lost, twins, routing)
        except RowsError as error:
            errors.append(error)
    tried = (
        "however the rows are turned"
        if len(ways) <= _TRIES
        else f"in the {_TRIES} ways of turning the rows that join nets in the "
        "fewest places"
    )
    raise RowsError(
        f"{errors[0]}, {tried}; try another order of rows or of the transistors in them"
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
    channels: Mapping[int, Channel],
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
    for net, part in segments:
        for x in columns.get((net, part), []):
            left = x - routing.column // 2
            rect = Rect(left, bbox.y0, left + routing.column, bbox.y1)
            shapes.append(Shape("m3", rect, net))
    return shapes


def _describe(
    rows: Sequence[Row],
    placed: Sequence[mos.Row],
    channels: Mapping[int, Channel],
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
            by_index[track.index].append(label(track.seg))
        # A pair's two nets are on all four tracks of its crossings.
        for twist in channel.twists:
            for k in (twist.lower, twist.lower + 1, twist.upper, twist.upper + 1):
                by_index[k] += [
                    label((net, "X")) for net in (twist.rising, twist.falling)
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
        lines.append(f"column {label(s)} at x = {xs} um")
    if lost:
        pairs = sorted(f"{a} and {b}" for a, b in twins.items() if a < b)
        named = f"; twins: {', '.join(pairs)}" if pairs else ""
        lines.append(f"not mirrored: {', '.join(sorted(lost))}{named}")
    return "\n".join(lines)
