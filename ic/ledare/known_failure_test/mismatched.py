"""A block whose layout is known to fall short of its matched group's level,
for testing `known_mismatches` in `ledare_block`: two transistors that must
match precisely, drawn side by side, which no common centroid is."""

from __future__ import annotations

from ic.ledare.layout.layout import Layout, layout, tap
from ic.ledare.parameters_pb2 import NoParameters
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.intents import precise_match
from ic.ledare.schematic.schematic import Netlist, generator, ground, inout, inp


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


@layout(schematic=mismatched)
def mismatched_layout(p: NoParameters, layout: Layout) -> None:
    """The transistors side by side, sharing their source, above its tap."""
    layout.rows(
        "M1 M2",
        tap("s"),
    )
