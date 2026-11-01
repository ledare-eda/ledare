"""Layout generator for the RC low-pass filter."""

from __future__ import annotations

from ic.blocks.rc_lowpass.rc_lowpass import rc_lowpass
from ic.blocks.rc_lowpass.rc_lowpass_pb2 import RcLowpassParameters
from ic.ledare.layout.layout import Layout, layout


@layout(schematic=rc_lowpass)
def rc_lowpass_layout(p: RcLowpassParameters, layout: Layout) -> None:
    """The resistor upright on the left, above its tap, then the columns of
    the input and the output, the capacitor, and the ground's column beside
    the capacitor's bottom plate."""
    r = layout.resistors("R")
    pitch = layout.column_pitch()
    x_in = layout.tech.snap_up(r.bbox.x1 + r.clearance + pitch // 2)
    x_out = x_in + pitch
    c = layout.capacitor("C")
    c.place(left=x_out + pitch // 2 + c.clearance, bottom=r.bbox.y0)
    x_vss = layout.tech.snap_up(c.bbox.x1 + c.clearance + pitch // 2)
    layout.route("in", r.terminal("R", "a"), x_in, cuts=2, along="y")
    layout.route("out", r.terminal("R", "b"), x_out, cuts=2, along="y")
    layout.route("out", c.terminal("C", "a"), x_out, cuts=2, along="y")
    layout.route("vss", c.terminal("C", "b"), x_vss, cuts=2, along="y")
    layout.route("vss", r.terminal("R", "body"), x_vss, cuts=2, along="y")
    for net, x in (("in", x_in), ("out", x_out), ("vss", x_vss)):
        layout.column(net, x)
