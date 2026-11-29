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

The checks are the crate `pinning` (finish/pinning.rs), which this module
calls through ledare.layout._core (proposals/done/layout_in_rust.md, step 3),
giving it each pin's net and rectangle. They take exactly what they state:
`pins` `Pin`s, `bbox` a `Rect`, `edges` a dict of str to str and
`positions` a dict of str to int, each a dict itself, not a subclass or
another mapping, and anything else is a TypeError that names its type, a
None edge among them, as a schematic's edges leave out the ports that
declare none. Names are valid Unicode text, as every netlist's are: a lone
surrogate is a UnicodeEncodeError. A place is an int of 64 bits, as
`Layout.pins_at` holds it: past them, an OverflowError. An edge's word of
none of the four is taken for the left where a pin's reach is read
(`unreached`), and is a KeyError of the word where a pin of its port is
looked for at its edge (`misplaced`).
"""

from __future__ import annotations

from collections.abc import Collection

from ledare.layout import _core
from ledare.layout.cell import Pin
from ledare.layout.geometry import Rect
from ledare.layout.rows.declarations import Edge


def unreached(pins: Collection[Pin], bbox: Rect, edges: dict[str, Edge]) -> list[str]:
    """The ports in `edges` none of whose `pins` reaches its edge of a cell
    that spans `bbox`: where the schematic says that a parent joins them,
    by their names. A port without pins is left out, as a missing pin is a
    problem of its own."""
    return _core.pins_unreached(pins, bbox, edges)


def misplaced(
    pins: Collection[Pin],
    bbox: Rect,
    edges: dict[str, Edge],
    positions: dict[str, int],
) -> list[str]:
    """The ports whose pins at their edge aren't where `positions` states:
    along the edge that the schematic joins each at (`edges`), the centre
    of one of its pins that reach that edge of a cell spanning `bbox` must
    be at the stated x (top and bottom) or y (left and right), in nm, by
    the ports' names. A port without pins at its edge is left out, as
    `unreached` reports it."""
    return _core.pins_misplaced(pins, bbox, edges, positions)
