"""Checks of the techniques that a cell's rows state in their plan, made
from the drawn cell: so far, where each pair of nets that cross the axis
crosses (`misplaced`).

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
other tracks of its channel.
"""

from __future__ import annotations

from collections.abc import Collection

from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.rows.plan import RowsPlan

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


def _inside(rect: Rect, extent: Rect) -> bool:
    return (
        extent.x0 <= rect.x0
        and rect.x1 <= extent.x1
        and extent.y0 <= rect.y0
        and rect.y1 <= extent.y1
    )


def _um(nm: int) -> str:
    return f"{nm / 1000:g}"
