"""`turned_rc`'s layout in Python, through the rows' own declarations: the
capacitor's row turned `c_turn`, 90 or 270, above the resistors' mirrored
pair, turned 90 and 270 (turned_rc.py)."""

from __future__ import annotations

from ledare.layout.layout import (
    Layout,
    NativeRow,
    Shape,
    capacitors,
    layout,
    resistors,
)
from ledare.tests.turned_passives_test.turned_rc import turned_rc
from ledare.tests.turned_passives_test.turned_rc_pb2 import TurnedRcParameters


@layout(schematic=turned_rc)
def turned_rc_layout(p: TurnedRcParameters, layout: Layout) -> None:
    """The capacitor's row, turned `c_turn`, its bottom plate's cuts, on
    the left of its top plates as drawn, below them turned 90 and above
    them turned 270, above the resistors' row, R1 turned 90 at the left, its a, in, at its
    left end, and R2 turned 270 at the right, its a, out, at its right end;
    their ends on mid joined across the axis on their own metal. Each port
    is a column beside the rows: in's at the left, out's and the ground's at
    the right, where the capacitor's terminals and the resistors' tap run
    to them."""
    cap = capacitors("C1", name="cap", contacts="left", turned={"C1": p.c_turn})
    loads = resistors("R1 | R2", name="loads", turned={"R1": 90, "R2": 270})
    native = layout.place_rows(cap, loads)
    capacitor, pair = native.row(cap), native.row(loads)
    tech = layout.tech
    column = "m2"
    pitch = layout.column_pitch(column)
    x_out = tech.snap_up(max(r.envelope.x1 for r in native.rows) + 2 * pitch)
    x_vss = x_out + 2 * pitch
    x_in = tech.snap_down(min(r.envelope.x0 for r in native.rows) - 2 * pitch)

    def terminal(row: NativeRow, device: str, name: str) -> Shape:
        contact = row.terminal(device, name)
        assert contact is not None, (device, name)
        return contact.shape

    layout.route("in", terminal(pair, "R1", "a"), x_in, column, cuts=2, along="y")
    layout.route("out", terminal(pair, "R2", "a"), x_out, column, cuts=2, along="y")
    layout.route(
        "out", terminal(capacitor, "C1", "a"), x_out, column, cuts=2, along="y"
    )
    layout.route(
        "vss", terminal(capacitor, "C1", "b"), x_vss, column, cuts=2, along="y"
    )
    rail = pair.rail
    assert rail is not None
    layout.route("vss", rail.shape, x_vss, column, cuts=2, along="y")
    left, right = terminal(pair, "R1", "b"), terminal(pair, "R2", "b")
    y = left.rect.cy
    layout.wire("mid", left.layer, (left.rect.cx, y), (right.rect.cx, y))
    for net, x in (("in", x_in), ("out", x_out), ("vss", x_vss)):
        layout.column(net, x, column)
