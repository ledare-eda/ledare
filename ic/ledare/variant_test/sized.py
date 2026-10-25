"""variant_test's block, of which variants are declared: one transistor,
with its source tied to the bulk, at the sizes of its parameters."""

from __future__ import annotations

from ic.ledare.layout.layout import Layout, layout, tap
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.schematic import Netlist, generator, ground, inout, inp
from ic.ledare.variant_test.sized_pb2 import SizedParameters


@generator(parameters=SizedParameters, ports=[inout("d"), inp("g"), ground("s")])
def sized(p: SizedParameters, pdk: Pdk, netlist: Netlist) -> None:
    nmos = pdk.device_class("core").nmos(w=p.w, l=p.l, fingers=p.fingers)
    netlist.add("M1", nmos, d="d", g="g", s="s", b="s")


@layout(schematic=sized)
def sized_layout(p: SizedParameters, layout: Layout) -> None:
    """The transistor above the tap of its source, which is its bulk."""
    layout.rows(
        "M1",
        tap("s"),
    )
