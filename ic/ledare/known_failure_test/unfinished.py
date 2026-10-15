"""A block that is known to fail post-layout, for testing `ledare_block`:
one transistor, with its source tied to the bulk."""

from __future__ import annotations

from ic.ledare.layout.layout import Layout, layout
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
    """The transistor above the tap of its source, which is its bulk."""
    layout.rows(
        """
        M1
        tap s
        """
    )
