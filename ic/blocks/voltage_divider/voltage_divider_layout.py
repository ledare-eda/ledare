"""Layout generator for the resistive voltage divider."""

from __future__ import annotations

from ic.blocks.voltage_divider.voltage_divider import voltage_divider
from ic.blocks.voltage_divider.voltage_divider_pb2 import VoltageDividerParams
from ic.ledare.layout.layout import Layout, layout


@layout(schematic=voltage_divider)
def voltage_divider_layout(p: VoltageDividerParams, layout: Layout) -> None:
    """The matched unit resistors in one row, in the order of the chain,
    every other one turned over so that each meets the next at the end
    they share, where metal joins them. The output's column runs over the
    gap where the two legs meet; the input's is left of the row, and the
    ground's right of it."""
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
