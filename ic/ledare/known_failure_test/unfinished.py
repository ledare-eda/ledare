"""A block that is known to fail post-layout, for testing `ledare_block`:
one transistor, with its source tied to the bulk."""

from __future__ import annotations

from ic.ledare.layout.layout import Layout, layout, straight_route
from ic.ledare.parameters_pb2 import NoParameters
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.schematic import Netlist, generator, ground, inout, inp


@generator(params=NoParameters, ports=[inout("d"), inp("g"), ground("s")])
def unfinished(p: NoParameters, pdk: Pdk, netlist: Netlist) -> None:
    core = pdk.device_class("core")
    nmos = core.nmos(w=2 * core.min_length_nm, l=core.min_length_nm)
    netlist.add("M1", nmos, d="d", g="g", s="s", b="s")


@layout(schematic=unfinished)
def unfinished_layout(p: NoParameters, layout: Layout) -> None:
    mosfet = layout.top << layout.mosfet("M1")
    layout.top << straight_route(
        layout.glayout, mosfet.ports["source_W"], mosfet.ports["tie_W_top_met_E"]
    )
    layout.pin(mosfet.ports["drain_E"], "d")
    layout.pin(mosfet.ports["gate_W"], "g")
    layout.pin(mosfet.ports["tie_S_top_met_S"], "s")
