"""A block whose spec measures its layout, for testing `ledare_block`: one
transistor, with its source tied to the bulk, drawn from its stick diagram,
measured.stk: below the tap of its source, which is its bulk, its source
and drain of one contact each, the drains collected on a track below the
tap and the gates on a track below the row, each to its column, d's to
the top edge and g's to the bottom, and s's column beside it, spanning the
cell."""

from __future__ import annotations

from ledare.parameters_pb2 import NoParameters
from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Netlist, generator, ground, inout, inp


@generator(parameters=NoParameters, ports=[inout("d"), inp("g"), ground("s")])
def measured(p: NoParameters, pdk: Pdk, netlist: Netlist) -> None:
    core = pdk.device_class("core")
    nmos = core.nmos(w=2 * core.min_length_nm, l=core.min_length_nm)
    netlist.add("M1", nmos, d="d", g="g", s="s", b="s")
