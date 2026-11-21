"""variant_test's block, of which variants are declared: one transistor,
with its source tied to the bulk, at the sizes of its parameters, drawn
from its stick diagram, sized.stk, of any fingers: below the tap of its
source, which is its bulk, the drains collected on a track below the tap
and the gates on a track below the row, each to its column, d's to the
top edge and g's to the bottom, and s's column beside it, spanning the
cell, its vias one cut."""

from __future__ import annotations

from ledare.pdk.pdk import Pdk
from ledare.schematic.intents import Aggressor, Sensitive
from ledare.schematic.schematic import Netlist, generator, ground, inout, inp
from ledare.tests.variant_test.sized_pb2 import SizedParameters


@generator(parameters=SizedParameters, ports=[inout("d"), inp("g"), ground("s")])
def sized(p: SizedParameters, pdk: Pdk, netlist: Netlist) -> None:
    nmos = pdk.device_class("core").nmos(w=p.w, l=p.l, fingers=p.fingers)
    netlist.add("M1", nmos, d="d", g="g", s="s", b="s")
    # The gate's wiring, and the drain's beside it, whose coupling the
    # spec holds to a limit of its use's, 0 where the use asks for what
    # only the schematic meets (sized.spec, `schematic_only`).
    netlist.add_intents(Sensitive("g"), Aggressor("d"))
