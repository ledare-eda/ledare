"""An RC of Ledare's passives fixture: a resistor 40 um long from a to b,
and a MIM capacitor `size` wide and long from b to vss. Its layout, of
Python's, draws the resistor, the columns of a and b, the capacitor and
the column of vss, left to right, each column a pin over the whole height,
leaving m3 and m4 open for a parent's tracks over it. On sky130A the top
plate's m4 runs on 1 um above the plate, as wide as it: wide metal
(met4.5b) beyond capm, whose own spaces would otherwise keep a parent's
track further from it than the wide metal's (two_rc.stk)."""

from __future__ import annotations

from ledare import units
from ledare.layout.layout import Layout, Rect, layout
from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Netlist, generator, ground, inout
from ledare.tests.passives_fixture.passives_fixture_pb2 import RcParameters


@generator(parameters=RcParameters, ports=[inout("a"), inout("b"), ground("vss")])
def rc(p: RcParameters, pdk: Pdk, netlist: Netlist) -> None:
    resistor = pdk.resistor_class("poly_high").resistor(l=units.um(40))
    netlist.add("R", resistor, a="a", b="b", body="vss")
    capacitor = pdk.capacitor_class("mim").capacitor(w=p.size, l=p.size)
    netlist.add("C", capacitor, a="b", b="vss")


@layout(schematic=rc)
def rc_layout(p: RcParameters, layout: Layout) -> None:
    layout.leave_open("m3", "m4", why="a parent's tracks run over it on m4")
    r = layout.resistors("R")
    pitch = layout.column_pitch()
    x_a = layout.tech.snap_up(r.bbox.x1 + r.clearance + pitch // 2)
    x_b = x_a + pitch
    c = layout.capacitor("C")
    c.place(left=x_b + pitch // 2 + c.clearance, bottom=r.bbox.y0)
    x_vss = layout.tech.snap_up(c.bbox.x1 + c.clearance + pitch // 2)
    layout.route("a", r.terminal("R", "a"), x_a)
    layout.route("b", r.terminal("R", "b"), x_b)
    top = c.terminal("C", "a")
    layout.route("b", top, x_b)
    if layout.pdk.name == "sky130A":
        plate = top.rect
        layout.add(top.layer, Rect(plate.x0, plate.y0, plate.x1, plate.y1 + 1000), "b")
    bottom = c.terminal("C", "b")
    if layout.pdk.name == "gf180mcuD":
        # Reach GF's MIM bottom plate through Via4. Via3 on its Metal4
        # conductor outside FuseTop is forbidden by MIMTM.10.
        x_bottom = layout.tech.snap_down(bottom.rect.cx)
        y_bottom = layout.tech.snap_down(bottom.rect.cy)
        layout.via("vss", x_bottom, y_bottom, "m4", "m5")
        layout.wire("vss", "m5", (x_bottom, y_bottom), (x_vss, y_bottom))
        layout.via("vss", x_vss, y_bottom, "m3", "m5")
    else:
        layout.route("vss", bottom, x_vss)
    layout.route("vss", r.terminal("R", "body"), x_vss)
    for net, x in (("a", x_a), ("b", x_b), ("vss", x_vss)):
        layout.column(net, x)
