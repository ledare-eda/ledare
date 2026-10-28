"""Checks of a cell's pins, made from the drawn cell: that each port's pins
reach the edge where its schematic says that a parent joins it
(`unreached`), and that they stand along it where the layout states
(`misplaced`, `Layout.pins_at`).

The edge where a parent joins a port, the cell's top, bottom, left or
right, is intent, which the schematic declares on the port
(`PortSpec.edge`); where along it the pin stands is technique, which the
block's parameters may state. Both are checked from the cell's pins, not
from the code that drew them, so that they hold whoever chose the
technique: a block's author, an agent or a solver. `Layout.finish` runs
them on every cell, in milliseconds, as it checks the connections.
"""

from __future__ import annotations

from collections.abc import Mapping, Sequence

from ic.ledare.layout.cell import Pin
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.rows.declarations import Edge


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


def _um(nm: int) -> str:
    return f"{nm / 1000:g}"
