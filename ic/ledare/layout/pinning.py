"""Checks of a cell's pins, made from the drawn cell: that each port's pins
reach the edge where its schematic says that a parent joins it
(`unreached`), and that the pins of the cell's rows are what their plan
states (`unplanned`).

The edge where a parent joins a port, the cell's top, bottom, left or
right, is intent, which the schematic declares on the port
(`PortSpec.edge`); how far the
rows' pins reach (`Port`) and which columns of a pair of ports that cross
the axis are pins (`Crossing.pins`) are technique, which the rows' plan
states. Both are checked from the cell's pins and the cuts under them, not
from the code that drew them, so that they hold whoever chose the
technique: the rows' generator, a block's author, an agent or a solver.
`Layout.finish` runs them on every cell, in milliseconds, as it checks
the connections.
"""

from __future__ import annotations

from collections.abc import Collection, Mapping, Sequence

from ic.ledare.layout import primitives
from ic.ledare.layout.cell import Pin, Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.rows.plan import Edge, Reach, Stack
from ic.ledare.layout.tech import Tech


def unreached(pins: Sequence[Pin], bbox: Rect, edges: Mapping[str, Edge]) -> list[str]:
    """The ports in `edges` none of whose `pins` reaches its edge of a cell
    that spans `bbox`: where the schematic says that a parent joins them.
    A port without pins is left out, as a missing pin is a problem of its
    own."""
    problems: list[str] = []
    for net, edge in sorted(edges.items()):
        mine = [pin.rect for pin in pins if pin.net == net]
        if not mine:
            continue
        if edge == "top":
            reached, limit = max(r.y1 for r in mine), bbox.y1
        elif edge == "bottom":
            reached, limit = min(r.y0 for r in mine), bbox.y0
        elif edge == "right":
            reached, limit = max(r.x1 for r in mine), bbox.x1
        else:
            reached, limit = min(r.x0 for r in mine), bbox.x0
        outward = edge in ("top", "right")
        if reached < limit if outward else reached > limit:
            most = "at most" if outward else "at least"
            axis = "y" if edge in ("top", "bottom") else "x"
            problems.append(
                f"port {net}'s pins don't reach the cell's {edge} edge, at "
                f"{axis} = {_um(limit)} um, where the schematic says that a parent "
                f"joins it: they reach {axis} = {_um(reached)} um {most}"
            )
    return problems


def misplaced(
    pins: Sequence[Pin],
    bbox: Rect,
    edges: Mapping[str, Edge],
    positions: Mapping[str, int],
) -> list[str]:
    """The ports whose pins at their edge aren't where `positions` states:
    along the edge that the schematic joins each at (`edges`), the centre
    of one of its pins that reach that edge of a cell spanning `bbox` must
    be at the stated x (top and bottom) or y (left and right), in nm. A
    port without pins at its edge is left out, as `unreached` reports it."""
    problems: list[str] = []
    for net, position in sorted(positions.items()):
        edge = edges.get(net)
        if edge is None:
            continue
        reaching = [
            pin.rect
            for pin in pins
            if pin.net == net
            and {
                "top": pin.rect.y1 >= bbox.y1,
                "bottom": pin.rect.y0 <= bbox.y0,
                "left": pin.rect.x0 <= bbox.x0,
                "right": pin.rect.x1 >= bbox.x1,
            }[edge]
        ]
        if not reaching:
            continue
        axis = "x" if edge in ("top", "bottom") else "y"
        twice = [r.x0 + r.x1 if axis == "x" else r.y0 + r.y1 for r in reaching]
        if 2 * position in twice:
            continue
        at = ", ".join(f"{t / 2000:g}" for t in twice)
        problems.append(
            f"port {net}'s pins at the cell's {edge} edge are centred at {axis} = "
            f"{at} um, but the parameters state {axis} = {_um(position)} um "
            "(Layout.pins_at)"
        )
    return problems


def unplanned(
    tech: Tech,
    pins: Sequence[Pin],
    shapes: Collection[Shape],
    rows: Rect,
    plan: Stack,
) -> list[str]:
    """How the `pins` that rows drew from `plan`, within `rows`, their
    extent, differ from what the plan states, from the pins and the cell's
    `shapes`: a pin of a port whose `Port` says "full" that doesn't span the
    rows' height; one whose `Port` says "top" that doesn't reach their top,
    or whose other end isn't exactly where its column ends at the lowest cut
    that joins it to the metal below, but past that cut's pad or short of it
    ("bottom" likewise, at the highest); and a pair of ports that cross the
    axis whose pins aren't on the sides that their `Crossing` pins: under
    "one", the rising net's left and the falling net's right, and under
    "both", both sides of each. A twin's column reaches as far as its
    twin's, whose cuts, on the mirrored column, count as its own. The rows'
    axis is at x = 0, where `Layout.rows` draws them; pins that a block adds
    to the rows' ports besides theirs aren't the plan's, and aren't given
    here."""
    drawn = list(pins)
    twins = {t.first: t.second for t in plan.twins}
    twins.update({t.second: t.first for t in plan.twins})
    problems: list[str] = []
    for port in plan.ports:
        for pin in (p for p in drawn if p.net == port.net):
            where = (
                f"{port.net}'s pin at x = {_um(pin.rect.cx)} um, from y = "
                f"{_um(pin.rect.y0)} to {_um(pin.rect.y1)} um,"
            )
            wrong = _unlike(tech, pin, shapes, rows, port.reach, twins.get(port.net))
            if wrong:
                problems.append(f"{where} {wrong}, as {port!r} says")
    ports = {port.net for port in plan.ports}
    for c in plan.crossings:
        for net, side in ((c.rising, -1), (c.falling, 1)):
            if net not in ports:
                continue
            xs = sorted(p.rect.cx for p in drawn if p.net == net)
            sides = {x > 0 for x in xs}
            wanted = {side > 0} if c.pins == "one" else {False, True}
            if xs and sides != wanted:
                at = ", ".join(_um(x) for x in xs)
                which = (
                    f"its {'left' if side < 0 else 'right'} column only"
                    if c.pins == "one"
                    else "both of its columns"
                )
                problems.append(
                    f"{net}'s pins are at x = {at} um, but {c!r} pins {which}"
                )
    return problems


def _unlike(
    tech: Tech,
    pin: Pin,
    shapes: Collection[Shape],
    rows: Rect,
    reach: Reach,
    twin: str | None,
) -> str:
    """How `pin` doesn't reach as `reach` says, in rows that span `rows`;
    "" if it does. Its column's cuts to the metal below are those of its
    net under it and, if it has a `twin`, those of the twin's net under the
    pin's mirror image."""
    top, bottom = pin.rect.y1 >= rows.y1, pin.rect.y0 <= rows.y0
    if reach == "full":
        if top and bottom:
            return ""
        return (
            f"doesn't span the rows' height, from y = {_um(rows.y0)} to "
            f"{_um(rows.y1)} um"
        )
    if not (top if reach == "top" else bottom):
        edge = rows.y1 if reach == "top" else rows.y0
        return f"doesn't reach the rows' {reach} edge, at y = {_um(edge)} um"
    below = tech.conductors[tech.conductors.index(pin.layer) - 1]
    cut = tech.cut_between(below, pin.layer)
    # The pad of a cut on the pin's layer, as a via drawn at the origin on
    # wires of both layers has it.
    via = primitives.via(
        tech, below, pin.layer, 0, 0, pin.net, landed=(below, pin.layer)
    )
    pad = next(s.rect for s in via if s.layer == pin.layer)
    half = pin.rect.width // 2
    # Where the column ends at each cut: half its width, or its pad's
    # height, past its centre; at a cut of its twin's, which has no pad on
    # this column, half its width.
    image = Rect(-pin.rect.x1, pin.rect.y0, -pin.rect.x0, pin.rect.y1)
    ends: list[tuple[int, int]] = []
    for shape in shapes:
        if shape.layer != cut.name:
            continue
        r = shape.rect
        if shape.net == pin.net and pin.rect.x0 <= r.x0 and r.x1 <= pin.rect.x1:
            ends.append((r.cy - max(half, -pad.y0), r.cy + max(half, pad.y1)))
        elif shape.net == twin and image.x0 <= r.x0 and r.x1 <= image.x1:
            ends.append((r.cy - half, r.cy + half))
    if not ends:
        return f"joins nothing below it, with no {cut.name} cut"
    if reach == "top":
        end = min(low for low, _ in ends)
        past, name = end - pin.rect.y0, "lowest"
    else:
        end = max(high for _, high in ends)
        past, name = pin.rect.y1 - end, "highest"
    if past == 0:
        return ""
    how = f"runs {_um(past)} um past" if past > 0 else f"stops {_um(-past)} um short of"
    return (
        f"{how} where its column ends, at y = {_um(end)} um, by its {name} "
        f"{cut.name} cut"
    )


def _um(nm: int) -> str:
    return f"{nm / 1000:g}"
