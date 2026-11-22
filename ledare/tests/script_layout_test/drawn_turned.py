"""The block of drawn.py drawn from a script with a subcell turned,
drawn_turned.stk.star (procedural_layouts.md, "Subcells"): its pair, the
construction of drawn.stk.star, drawn apart as the subcell `pair`, which the
block's own layout places alone in a row of cells, turned a half, passing
each of its pins through as the block's. Its circuit is drawn's, M1 and M2,
so that the two layouts draw the same devices, one cut deeper. It has no
layout code of its own."""

from __future__ import annotations

from ledare.pdk.pdk import Pdk
from ledare.schematic.intents import Symmetric, minimal_match
from ledare.schematic.schematic import Netlist, generator, ground, inout, inp
from ledare.tests.script_layout_test.drawn_pb2 import DrawnParameters


@generator(
    parameters=DrawnParameters,
    ports=[inp("inp"), inp("inn"), inout("outp"), inout("outn"), ground("vss")],
)
def drawn_turned(p: DrawnParameters, pdk: Pdk, netlist: Netlist) -> None:
    core = pdk.device_class("core")
    nmos = core.nmos(w=p.w, l=core.min_length_nm, fingers=p.fingers)
    netlist.add("M1", nmos, d="outn", g="inp", s="vss", b="vss")
    netlist.add("M2", nmos, d="outp", g="inn", s="vss", b="vss")
    netlist.add_intents(Symmetric(("M1", "M2")), *minimal_match(("M1", "M2")))
