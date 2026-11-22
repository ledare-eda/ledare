"""The block of drawn.py drawn from a script whose subcells nest,
drawn_nested.stk.star (procedural_layouts.md, "Subcells"): drawn_cut's
subcell `pair`, placed mirrored by a second, `outer`, which the block's own
layout places, so that its build draws two levels of subcells, the block's
`subcell_depth`. Its circuit is drawn's, M1 and M2, so that the layouts
draw the same devices, two cuts deeper, its matched group asking for the
same metal over the pair's gates too, which the block's own layout states
though `pair` draws them. It has no layout code of its own."""

from __future__ import annotations

from ledare.pdk.pdk import Pdk
from ledare.schematic.intents import EqualMetalCoverage, Symmetric, minimal_match
from ledare.schematic.schematic import Netlist, generator, ground, inout, inp
from ledare.tests.script_layout_test.drawn_pb2 import DrawnParameters


@generator(
    parameters=DrawnParameters,
    ports=[inp("inp"), inp("inn"), inout("outp"), inout("outn"), ground("vss")],
)
def drawn_nested(p: DrawnParameters, pdk: Pdk, netlist: Netlist) -> None:
    core = pdk.device_class("core")
    nmos = core.nmos(w=p.w, l=core.min_length_nm, fingers=p.fingers)
    netlist.add("M1", nmos, d="outn", g="inp", s="vss", b="vss")
    netlist.add("M2", nmos, d="outp", g="inn", s="vss", b="vss")
    pair = ("M1", "M2")
    netlist.add_intents(
        Symmetric(pair), *minimal_match(pair), EqualMetalCoverage(members=pair)
    )
