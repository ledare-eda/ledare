"""A block whose layout is known to fall short of its matched group's level,
for testing `known_violations` in `ledare_block` for the matching and
symmetry tests: two transistors that must match precisely, drawn side by
side, which no common centroid is, from its stick diagram, mismatched.stk:
the pair sharing its source above its tap, the gates collected on a track
above the row, from which g's column rises to the top edge, each drain's
column rising from its contact, below the row, across it to the top edge,
so that a parent's wire can join them at any height of the row, and s's
column beside the row, spanning the cell; a's and b's vias one cut."""

from __future__ import annotations

from ledare.parameters_pb2 import NoParameters
from ledare.pdk.pdk import Pdk
from ledare.schematic.intents import precise_match
from ledare.schematic.schematic import Netlist, generator, ground, inout, inp


@generator(
    parameters=NoParameters, ports=[inout("a"), inout("b"), inp("g"), ground("s")]
)
def mismatched(p: NoParameters, pdk: Pdk, netlist: Netlist) -> None:
    core = pdk.device_class("core")
    nmos = core.nmos(w=4 * core.min_length_nm, l=core.min_length_nm)
    netlist.add("M1", nmos, d="a", g="g", s="s", b="s")
    netlist.add("M2", nmos, d="b", g="g", s="s", b="s")
    netlist.add_intents(
        *precise_match(
            (
                "M1",
                "M2",
            )
        )
    )
