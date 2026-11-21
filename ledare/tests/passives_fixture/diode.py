"""A diode of Ledare's passives fixture: an N+ diode `size` square from
vss, the substrate, to g. Its layout, of Python's, draws the diode and its
terminals' columns to its right, each a pin over the whole height, leaving
m3 and m4 open for a parent's tracks over it."""

from __future__ import annotations

from ledare.layout.layout import Layout, layout
from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Netlist, generator, ground, inout
from ledare.tests.passives_fixture.passives_fixture_pb2 import DiodeParameters


@generator(parameters=DiodeParameters, ports=[inout("g"), ground("vss")])
def diode(p: DiodeParameters, pdk: Pdk, netlist: Netlist) -> None:
    netlist.add(
        "D", pdk.diode_class("ndiode").diode(w=p.size, l=p.size), a="vss", c="g"
    )


@layout(schematic=diode)
def diode_layout(p: DiodeParameters, layout: Layout) -> None:
    layout.leave_open("m3", "m4", why="a parent's tracks run over it on m4")
    d = layout.diode("D")
    pitch = layout.column_pitch()
    x = layout.tech.snap_up(d.bbox.x1 + d.clearance + pitch // 2)
    for net, terminal in (("vss", "a"), ("g", "c")):
        layout.route(net, d.terminal("D", terminal), x)
        layout.column(net, x)
        x += pitch
