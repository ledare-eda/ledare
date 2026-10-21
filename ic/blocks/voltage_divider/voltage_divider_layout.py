"""Layout generator for the resistive voltage divider."""

from __future__ import annotations

from dataclasses import dataclass

from ic.blocks.voltage_divider.voltage_divider import voltage_divider
from ic.blocks.voltage_divider.voltage_divider_pb2 import VoltageDividerParams
from ic.ledare.layout.layout import Devices, Layout, LayoutError, layout
from ic.ledare.layout.routing import Design, DrawnGraph, Routing, lower


@dataclass(frozen=True)
class DividerRouting:
    """Placed resistors and retained routing for inspection and regression tests."""

    resistors: Devices
    routing: Routing
    drawn: DrawnGraph


def draw_divider(p: VoltageDividerParams, layout: Layout) -> DividerRouting:
    """The matched unit resistors in one row, in the order of the chain,
    turned alternately so that each meets the next at the end they share,
    where a straight M1 wire joins them. The last unit is upright, so that
    its ground end is at the bottom, beside the substrate tap's rail, which
    a straight M1 wire joins. Every port's pin is on M1: the input's on the
    first unit's free terminal, the output's on the wire where the legs
    meet and the ground's on the wire to the rail."""
    if p.top_units < 1 or p.bottom_units < 1:
        raise LayoutError("the divider needs at least one unit in each leg")
    names = [f"R{k}" for k in range(p.top_units + p.bottom_units)]
    # Turn every unit whose index has the other parity from the last's.
    upright = (len(names) - 1) % 2
    r = layout.resistors(*names, flipped=names[1 - upright :: 2])
    pins = {f"{n}.{t}": r.terminal(n, t) for n in names for t in ("a", "b")}
    pins["body"] = r.terminal(names[-1], "body")

    d = Design("divider")
    terminals = {name: d.pin(name, source=name) for name in pins}
    d.export("input_port", "vin", terminals[f"{names[0]}.a"])
    for i, (left, right) in enumerate(zip(names, names[1:])):
        joint = d.wire(
            f"join{i}",
            terminals[f"{left}.b"],
            terminals[f"{right}.a"],
            layer="m1",
            direction="right",
        )
        if right == names[p.top_units]:
            d.export("output_port", "out", joint)
    ground = d.wire(
        "body_return",
        terminals[f"{names[-1]}.b"],
        terminals["body"],
        layer="m1",
        direction="down",
    )
    d.export("ground_port", "vss", ground)
    routing = d.finish()
    drawn = lower(layout, routing.graph(), pins)
    return DividerRouting(r, routing, drawn)


@layout(schematic=voltage_divider)
def voltage_divider_layout(p: VoltageDividerParams, layout: Layout) -> None:
    """Join the unit resistors with authored M1 routing; pins stay on M1."""
    draw_divider(p, layout)


@layout(schematic=voltage_divider)
def column_voltage_divider_layout(p: VoltageDividerParams, layout: Layout) -> None:
    """The previous construction, with M3 port columns beside and over the
    row, retained for reproducible comparisons. The output's column runs
    over the gap where the two legs meet; the input's is left of the row,
    and the ground's right of it."""
    names = [f"R{k}" for k in range(p.top_units + p.bottom_units)]
    r = layout.resistors(*names, flipped=names[1::2])
    for left, right in zip(names, names[1:]):
        end, start = r.terminal(left, "b"), r.terminal(right, "a")
        # Metal over both terminals and the gap between them.
        joint = end.rect.union(start.rect)
        layout.add("m1", joint, end.net)
        if right == names[p.top_units]:
            x = layout.tech.snap_down(joint.cx)
            layout.via("out", x, layout.tech.snap_down(joint.cy), "m1", "m3")
            layout.column("out", x)
    pitch = layout.column_pitch()
    x_vin = layout.tech.snap_down(r.bbox.x0 - r.clearance - pitch // 2)
    x_vss = layout.tech.snap_up(r.bbox.x1 + r.clearance + pitch // 2)
    layout.route("vin", r.terminal(names[0], "a"), x_vin)
    layout.route("vss", r.terminal(names[-1], "b"), x_vss)
    layout.route("vss", r.terminal(names[-1], "body"), x_vss)
    layout.column("vin", x_vin)
    layout.column("vss", x_vss)
