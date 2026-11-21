"""The graph that a picture's draw lowers, as `fingerprints` lowers it again
(`renaming.Drawn`): for the pictures' check tests of names reversed."""

from __future__ import annotations

import dataclasses

from ledare.layout.layout import Layout, NativeRows
from ledare.layout.routing.graph import Graph
from ledare.layout.routing.pictures import Expansion, draw
from ledare.layout.routing.renaming import Drawn


def drawn(layout: Layout, expansion: Expansion, native: NativeRows) -> Graph:
    """The graph that draw() lowers: the expansion's, with the gaps of the
    rows that it lowers it on, where it placed them again (`Drawn`). Its
    completed orders
    aren't the graph's: `fingerprints` completes them as draw() does, as an
    order that a pass completed holds, stated, more than the open order
    that the pass that decides nothing left it."""
    draw(layout, expansion, native)
    final = layout.native_rows
    fields = {
        f.name: getattr(expansion.graph, f.name) for f in dataclasses.fields(Graph)
    }
    if final is None or final is native:
        return Drawn(**fields)
    return Drawn(**fields, gaps=_gaps(final), apart=_apart(final))


def _gaps(native: NativeRows) -> tuple[int, ...]:
    return tuple(
        native.rows[i].envelope.y0 - native.rows[j].envelope.y1
        for i, j in native.adjacent
    )


def _apart(native: NativeRows) -> tuple[int, ...]:
    return tuple(
        native.frames[k].envelope.x0 - native.frames[k - 1].envelope.x1
        for k in range(1, len(native.frames))
    )
