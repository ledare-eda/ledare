"""A transistor on sky130A whose activity's bench drives its gate past the
supply, for the tests of a block's own figure for its transients: one
NMOS, its source, drain and body on its substrate tap, drawn as the
estimates' tests' transistor is (ic/ledare/estimates_test/transistor.py),
so that its gate is the one node that the activity kicks past a rail."""

from __future__ import annotations

from ic.ledare.layout.layout import Layout, Rect, layout, row, single_cuts, tap
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.schematic import Netlist, generator, ground, inp
from ic.ledare.transient_figures_test.kicked_pb2 import KickedParameters


@generator(parameters=KickedParameters, ports=[ground("b"), inp("g")])
def kicked(p: KickedParameters, pdk: Pdk, netlist: Netlist) -> None:
    nmos = pdk.device_class("core").nmos(w=p.w, l=p.l)
    netlist.add("M1", nmos, d="b", g="g", s="b", b="b")


@layout(schematic=kicked)
def kicked_layout(p: KickedParameters, layout: Layout) -> None:
    """The transistor over its substrate tap, its source and drain joined to
    the tap's rail on m1, and its gate's pin on its strap. Its source and
    drain, the least NMOS's, hold one cut each up to m1."""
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
