"""Checks of the techniques that a cell's rows state in their plan, made
from the drawn cell: so far, where each pair of nets that cross the axis
crosses (`misplaced`), the dummy fingers at the rows' ends (`undummied`),
and the columns kept off a clear group's rows (`uncleared`).

A technique is chosen in the rows' plan, by the rows' generator, a block's
author, an agent or a solver, and the library draws it by its rules. These
checks don't trust either: they read the cell's shapes, as LVS reads them
for the connections and `pinning` for the pins, and compare them with what
the plan states. `Layout.finish` runs them on every cell that has rows, in
milliseconds, as it checks the pins.

The rows' axis is at x = 0, where `Layout.rows` draws them, and their rows
are the bands of diffusion and taps that stack from the top of the rows
down, one per row of the plan: channel k is the gap between the bands of
rows k - 1 and k, channel 0 above the top band and the last below the
bottom one. A pair crosses the axis on "m2" tracks of its own, above the
other tracks of its channel. A transistor's finger is a "diff" shape
without a net, its channel (cell.proto), whose gate is the net of the
"poly" over it, and whose source and drain are the nets of the "diff"
shapes beside it: a device's fingers are the channels with its gate, and
its source and drain beside them, as fingers.py recognises them.
"""

from __future__ import annotations

from collections.abc import Collection, Mapping

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.rows.plan import RowsPlan, Taps, Transistors, grouped

# The rows' active layers, whose bands are the rows.
_ACTIVE = ("diff", "tap")


def bands(shapes: Collection[Shape], rows: Rect) -> list[tuple[int, int]]:
    """The y extents of the rows within `rows`, from the top down: the
    `shapes` of diffusion and taps inside it, joined where their extents
    in y overlap or touch."""
    spans = sorted(
        (s.rect.y0, s.rect.y1)
        for s in shapes
        if s.layer in _ACTIVE and _inside(s.rect, rows)
    )
    joined: list[tuple[int, int]] = []
    for y0, y1 in spans:
        if joined and y0 <= joined[-1][1]:
            joined[-1] = (joined[-1][0], max(joined[-1][1], y1))
        else:
            joined.append((y0, y1))
    return joined[::-1]


def misplaced(shapes: Collection[Shape], rows: Rect, plan: RowsPlan) -> list[str]:
    """How the crossings that rows drew from `plan`, within `rows`, their
    extent, differ from where the plan states them, from the cell's
    `shapes`: each net of a pair that crosses has "m2" across the axis,
    x = 0, in its crossing's channel, between the rows above and below it,
    which the cell's diffusion and taps give (`bands`). If those aren't as
    many as the plan's rows, the channels can't be found, and that is the
    problem. (A net may cross the axis elsewhere too: a track of a split
    net's side whose terminal is on the axis, in a row that isn't
    mirrored, reaches across it.) The highest crossing of each net gives
    the pair's two axis tracks. Four-track pairs also have both nets'
    horizontal metal at those heights and one pitch outside them; a
    two-track pair has each net only on its own axis track. These checks
    read rectangles, not the router's track counts or column placements."""
    if not plan.crossings:
        return []
    found = bands(shapes, rows)
    count = len(plan.cell_rows())
    if len(found) != count:
        return [
            f"the rows' diffusion and taps are in {len(found)} bands from y = "
            f"{_um(rows.y0)} to {_um(rows.y1)} um, but their plan has "
            f"{count} rows, so the channels where its pairs cross the "
            "axis can't be found"
        ]
    problems: list[str] = []
    for c in plan.crossings:
        k = c.channel
        low = found[k][1] if k < len(found) else rows.y0
        high = found[k - 1][0] if k > 0 else rows.y1
        axis: dict[str, Rect] = {}
        for net in (c.rising, c.falling):
            across = [
                s.rect
                for s in shapes
                if s.layer == "m2"
                and s.net == net
                and s.rect.x0 < 0 < s.rect.x1
                and low < s.rect.y0
                and s.rect.y1 < high
            ]
            if not across:
                problems.append(
                    f"{net} has no m2 across the axis, at x = 0, in channels[{k}], "
                    f"from y = {_um(low)} to {_um(high)} um, where {c!r} crosses it"
                )
            else:
                # Ordinary tracks may also cross the axis below the
                # crossing. Its own track is above them.
                axis[net] = max(across, key=lambda r: r.y0)
        if len(axis) != 2:
            continue
        rising, falling = axis[c.rising], axis[c.falling]
        if rising.y0 >= falling.y0:
            problems.append(
                f"{c!r}: the rising net's m2 crosses above the falling net's"
            )
            continue
        pitch = falling.y0 - rising.y0
        levels = (rising.y0 - pitch, rising.y0, falling.y0, falling.y0 + pitch)
        for net in (c.rising, c.falling):
            drawn = {
                s.rect.y0
                for s in shapes
                if s.layer == "m2"
                and s.net == net
                and s.rect.height == rising.height
                and s.rect.width > s.rect.height
                and low < s.rect.y0
                and s.rect.y1 < high
            }
            if c.style == "four_tracks":
                valid = set(levels) <= drawn
            else:
                valid = drawn & {rising.y0, falling.y0} == {axis[net].y0}
            if not valid:
                problems.append(
                    f"{c!r}: {net}'s m2 tracks do not have the stated {c.style} pattern"
                )
    return problems


def undummied(
    shapes: Collection[Shape],
    rows: Rect,
    plan: RowsPlan,
    devices: Mapping[str, circuit_pb2.Mosfet],
) -> list[str]:
    """How the dummy fingers that rows drew from `plan`, within `rows`,
    their extent, differ from what the plan states (`Transistors.dummies`),
    from the cell's `shapes`: each row of transistors has as many at each
    of its outer ends as the plan states, and no more, none where it states
    none. They are the outermost fingers of its band (`bands`), each with
    its gate on the row's bulk (the bulk of its `devices`) and diffusion of
    one net on both sides. The next finger in is the row's end finger, of
    the device that the plan puts at that end (at a mirrored row's right
    end, its right half's last): it has that device's gate, and its source
    and drain beside it, and shares its diffusion with the innermost dummy.
    (Whether a channel of the right nets is a dummy or a schematic device,
    which LVS tells, the fingers' recognition (`fingers.py`) decides: a
    schematic device on a dummy's nets at a row's end, as the mirror bank's
    MD is, is the row's end device here.)"""
    cells = plan.cell_rows()
    stated = [(k, row) for k, row in enumerate(cells) if isinstance(row, Transistors)]
    if not stated:
        return []
    found = bands(shapes, rows)
    if len(found) != len(cells):
        return [
            f"the rows' diffusion and taps are in {len(found)} bands from y = "
            f"{_um(rows.y0)} to {_um(rows.y1)} um, but their plan has "
            f"{len(cells)} rows, so the rows' dummies can't be found"
        ]
    problems: list[str] = []
    polys = [s for s in shapes if s.layer == "poly" and s.net]
    for k, row in stated:
        y0, y1 = found[k]
        band = Rect(rows.x0, y0, rows.x1, y1)
        channels = sorted(
            (
                s.rect
                for s in shapes
                if s.layer == "diff" and not s.net and _inside(s.rect, band)
            ),
            key=lambda r: r.x0,
        )
        regions = [
            s for s in shapes if s.layer == "diff" and s.net and _inside(s.rect, band)
        ]
        bulk = devices[row.left[0]].b if row.left[0] in devices else ""
        right = row.left[-1] if row.right is None else row.right[-1]
        for side, order, name in (
            ("left", channels, row.left[0]),
            ("right", channels[::-1], right),
        ):
            wrong = _end(order, row.dummies, bulk, regions, polys)
            if not wrong and name in devices:
                wrong = _end_finger(
                    order[row.dummies], row.dummies, name, devices[name], regions, polys
                )
            if wrong:
                problems.append(
                    f"{plan.row_name(k)}, {row!r}: at its {side} end, {wrong}"
                )
    return problems


def uncleared(
    shapes: Collection[Shape],
    rows: Rect,
    plan: RowsPlan,
    devices: Mapping[str, circuit_pb2.Mosfet],
) -> list[str]:
    """How the shapes within `rows`, their extent, break the groups of
    `plan` whose columns are "clear": for each, the nets that aren't its own
    whose "m3" crosses its span, the span that the library's rule 5 keeps
    clear (`routing.keep_outs`): in y its rows, the bands of the first to
    the last (`bands`), and in x the extent of their diffusion, every
    "diff" shape in those bands, its devices' channels, sources and drains
    and the dummies'. Its own nets are its devices' terminals and bulks (of
    `devices`), and its tap rows' nets. Metal of other layers, and of its
    own nets, is the matching test's (no unrelated metal), not this check's.
    If the bands aren't as many as the plan's rows, the groups' rows can't
    be found, and that is the problem."""
    clear = [g for g in grouped(plan.rows) if g.group.columns == "clear"]
    if not clear:
        return []
    cells = plan.cell_rows()
    found = bands(shapes, rows)
    if len(found) != len(cells):
        return [
            f"the rows' diffusion and taps are in {len(found)} bands from y = "
            f"{_um(rows.y0)} to {_um(rows.y1)} um, but their plan has "
            f"{len(cells)} rows, so the rows of its clear groups can't be found"
        ]
    problems: list[str] = []
    for g in clear:
        held = cells[g.first : g.last + 1]
        nets = {row.net for row in held if isinstance(row, Taps)}
        for row in held:
            if isinstance(row, Transistors):
                for name in row.left + (row.right or ()):
                    if name in devices:
                        m = devices[name]
                        nets |= {m.d, m.g, m.s, m.b}
        # Its rows' bands, from the top: the first's top to the last's
        # bottom.
        band = Rect(rows.x0, found[g.last][0], rows.x1, found[g.first][1])
        diffusion = [
            s.rect for s in shapes if s.layer == "diff" and _inside(s.rect, band)
        ]
        statement = f'{g.path}, group(name="{g.group.name}", columns="clear", ...)'
        if not diffusion:
            problems.append(
                f"{statement}: its rows, from y = {_um(band.y0)} to "
                f"{_um(band.y1)} um, have no diffusion"
            )
            continue
        extent = Rect.bounding(diffusion)
        span = Rect(extent.x0, band.y0, extent.x1, band.y1)
        crossing = sorted(
            {
                s.net or "no net"
                for s in shapes
                if s.layer == "m3" and s.net not in nets and s.rect.overlaps(span)
            }
        )
        if crossing:
            listed = " and ".join(crossing)
            problems.append(
                f"{statement}: m3 of {listed} crosses its span, its rows' "
                f"diffusion from x = {_um(span.x0)} to {_um(span.x1)} um and its "
                f"rows from y = {_um(span.y0)} to {_um(span.y1)} um, where only "
                "its own nets' columns may"
            )
    return problems


def _gates(channel: Rect, polys: Collection[Shape]) -> list[str]:
    """The nets of the poly over `channel`."""
    return sorted({p.net for p in polys if p.rect.overlaps(channel)})


def _beside(channel: Rect, regions: Collection[Shape]) -> list[str]:
    """The nets of the diffusion beside `channel`."""
    return sorted({r.net for r in regions if r.rect.touches(channel)})


def _end(
    order: list[Rect],
    count: int,
    bulk: str,
    regions: Collection[Shape],
    polys: Collection[Shape],
) -> str:
    """What is wrong with the `count` dummies at one end of a row whose
    channels are `order`, from that end inwards; "" if nothing is."""
    if len(order) <= count:
        return (
            f"it has {len(order)} {'finger' if len(order) == 1 else 'fingers'}, "
            f"too few for {count} {'dummy' if count == 1 else 'dummies'} and an end "
            "finger"
        )
    for j in range(count):
        channel = order[j]
        gates = _gates(channel, polys)
        beside = _beside(channel, regions)
        where = f"the finger at x = {_um(channel.x0)} um"
        if gates != [bulk]:
            on = " and ".join(gates) or "nothing"
            return f"{where} has its gate on {on}, not the bulk, {bulk}"
        if len(beside) != 1:
            nets = " and ".join(beside) or "none"
            return f"{where} has diffusion of {nets} beside it, not of one net"
    if not count:
        return ""
    inner, end = order[count - 1], order[count]
    if not any(r.rect.touches(inner) and r.rect.touches(end) for r in regions):
        return (
            f"the dummy at x = {_um(inner.x0)} um shares no diffusion with the end "
            f"finger at x = {_um(end.x0)} um"
        )
    return ""


def _end_finger(
    channel: Rect,
    count: int,
    name: str,
    device: circuit_pb2.Mosfet,
    regions: Collection[Shape],
    polys: Collection[Shape],
) -> str:
    """What is wrong with `channel`, the finger next in from a row's
    `count` dummies at one end, which is the row's end finger, of `device`,
    named `name`; "" if nothing is."""
    gates = _gates(channel, polys)
    beside = _beside(channel, regions)
    terminals = sorted({device.d, device.s})
    if gates == [device.g] and beside == terminals:
        return ""
    dummies = f"{count} {'dummy' if count == 1 else 'dummies'}"
    where = f"the finger next in from its {dummies}" if count else "its outer finger"
    on = " and ".join(gates) or "nothing"
    nets = " and ".join(beside) or "none"
    return (
        f"{where}, at x = {_um(channel.x0)} um, has its gate on {on} and diffusion "
        f"of {nets} beside it, so it isn't the end finger, {name}'s, with its gate "
        f"on {device.g} and diffusion of {' and '.join(terminals)} beside it: the "
        f"row has other than {dummies} at that end"
    )


def _inside(rect: Rect, extent: Rect) -> bool:
    return (
        extent.x0 <= rect.x0
        and rect.x1 <= extent.x1
        and extent.y0 <= rect.y0
        and rect.y1 <= extent.y1
    )


def _um(nm: int) -> str:
    return f"{nm / 1000:g}"
