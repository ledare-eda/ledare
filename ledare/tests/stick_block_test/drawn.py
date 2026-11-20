"""A block drawn from its stick diagram, drawn.stk, for testing the
framework's actions that draw a block's layout from its diagram
(ledare/layout/stick/diagram.py) as a block's BUILD reaches them
(`ledare_block(layout = "drawn.stk")`): one transistor of the width and the
fingers that its parameters give, its source tied to the bulk. It has no
layout code of its own."""

from __future__ import annotations

from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Netlist, generator, ground, inout, inp
from ledare.tests.stick_block_test.drawn_pb2 import DrawnParameters


@generator(parameters=DrawnParameters, ports=[inout("d"), inp("g"), ground("s")])
def drawn(p: DrawnParameters, pdk: Pdk, netlist: Netlist) -> None:
    core = pdk.device_class("core")
    nmos = core.nmos(w=p.w, l=core.min_length_nm, fingers=p.fingers)
    netlist.add("M1", nmos, d="d", g="g", s="s", b="s")
