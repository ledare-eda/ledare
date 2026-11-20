"""A block drawn from its procedural layout, drawn_layout.star, for testing
the framework's actions that draw a block's layout from its script
(ledare/layout/procedural/script_layout.py, the drawing step's script mode
and `ScriptLayout`) as a block's BUILD reaches them
(`ledare_block(layout = "drawn_layout.star")`): a matched pair of
transistors of the size that its parameters give, M1 and M2, symmetric,
each its own gate and drain, their sources tied to the bulk. It has no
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
def drawn(p: DrawnParameters, pdk: Pdk, netlist: Netlist) -> None:
    core = pdk.device_class("core")
    nmos = core.nmos(w=p.w, l=core.min_length_nm, fingers=p.fingers)
    netlist.add("M1", nmos, d="outn", g="inp", s="vss", b="vss")
    netlist.add("M2", nmos, d="outp", g="inn", s="vss", b="vss")
    netlist.add_intents(Symmetric(("M1", "M2")), *minimal_match(("M1", "M2")))
