"""A transistor on sky130A, whose sign-off checks hold Ledare's estimates of
what SkyWater doesn't publish, for the estimates' tests of a check's
figures: one NMOS, its source, drain and body on its substrate tap, so
that its body is on a ground port's net, as the well bias asks, and its
substrate has a channel and contacts, which the tap contacts hold. Its
target declines the one and gives its own figure for the other."""

from __future__ import annotations

from ic.ledare.estimates_test.transistor_pb2 import TransistorParameters
from ic.ledare.layout.layout import Layout, Rect, layout, row, single_cuts, tap
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.schematic import Netlist, generator, ground, inp


@generator(parameters=TransistorParameters, ports=[ground("b"), inp("g")])
def transistor(p: TransistorParameters, pdk: Pdk, netlist: Netlist) -> None:
    nmos = pdk.device_class("core").nmos(w=p.w, l=p.l)
    netlist.add("M1", nmos, d="b", g="g", s="b", b="b")


@layout(schematic=transistor)
def transistor_layout(p: TransistorParameters, layout: Layout) -> None:
    """The transistor over its substrate tap, its source and drain joined to
    the tap's rail on m1, and its gate's pin on its strap, as the unfinished
    block of ic/ledare/known_failure_test draws it on sky130A. Its source
    and drain, the least NMOS's, hold one cut each up to m1."""
    layout.state(
        single_cuts("b", why="the least NMOS's source and drain hold one cut each")
    )
    native = layout.place_rows(
        row("M1", name="nmos", sd="down"), tap("b", name="ground")
    )
    tech = layout.tech
    width = tech.width("m1")
    rail = native.pins["ground.rail"].rect
    for key, region in native.pins.items():
        if key.startswith("nmos.b.sd."):
            x = region.rect.cx
            layout.wire("b", "m1", (x, region.rect.y1 - width // 2), (x, rail.cy))
    layout.pin("b", "m1", rail)
    (gate,) = [shape for key, shape in native.pins.items() if key.startswith("nmos.g.")]
    x = gate.rect.cx
    y = tech.snap_up(native.bbox.y1 + tech.space("m1") + width)
    layout.wire("g", "m1", (x, gate.rect.y1 - width // 2), (x, y))
    half = tech.snap_up(width // 2)
    layout.pin("g", "m1", Rect(x - half, y - half, x + half, y + half))
