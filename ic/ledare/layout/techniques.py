"""Checks of the techniques that a cell's rows state in their plan, made
from the drawn cell: so far, where each pair of nets that cross the axis
crosses (`misplaced`), and the dummy fingers at the rows' ends
(`undummied`).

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
shapes beside it.
"""

from __future__ import annotations

from collections.abc import Collection, Mapping

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.rows.plan import RowsPlan, Transistors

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
    mirrored, reaches across it.)"""
    if not plan.crossings:
        return []
    found = bands(shapes, rows)
    if len(found) != len(plan.rows):
        return [
            f"the rows' diffusion and taps are in {len(found)} bands from y = "
            f"{_um(rows.y0)} to {_um(rows.y1)} um, but their plan has "
            f"{len(plan.rows)} rows, so the channels where its pairs cross the "
            "axis can't be found"
        ]
    problems: list[str] = []
    for c in plan.crossings:
        k = c.channel
        low = found[k][1] if k < len(found) else rows.y0
        high = found[k - 1][0] if k > 0 else rows.y1
        for net in (c.rising, c.falling):
            if not any(
                s.layer == "m2"
                and s.net == net
                and s.rect.x0 < 0 < s.rect.x1
                and low < s.rect.y0
                and s.rect.y1 < high
                for s in shapes
            ):
                problems.append(
                    f"{net} has no m2 across the axis, at x = 0, in channels[{k}], "
                    f"from y = {_um(low)} to {_um(high)} um, where {c!r} crosses it"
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
    stated = [
        (k, row) for k, row in enumerate(plan.rows) if isinstance(row, Transistors)
    ]
    if not stated:
        return []
    found = bands(shapes, rows)
    if len(found) != len(plan.rows):
        return [
            f"the rows' diffusion and taps are in {len(found)} bands from y = "
            f"{_um(rows.y0)} to {_um(rows.y1)} um, but their plan has "
            f"{len(plan.rows)} rows, so the rows' dummies can't be found"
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
                problems.append(f"rows[{k}], {row!r}: at its {side} end, {wrong}")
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
