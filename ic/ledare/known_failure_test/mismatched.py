"""A block whose layout is known to fall short of its matched group's level,
for testing `known_violations` in `ledare_block` for the matching and
symmetry tests: two transistors that must match precisely, drawn side by
side, which no common centroid is."""

from __future__ import annotations

from ic.ledare.layout.layout import Layout, layout, row, single_cuts, tap
from ic.ledare.layout.routing.pictures import draw, expand, parse
from ic.ledare.parameters_pb2 import NoParameters
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.intents import precise_match
from ic.ledare.schematic.schematic import Netlist, generator, ground, inout, inp

# The drains' columns (A and B) rise from their contacts' vias below the
# row, across it, to the top edge, each over its own transistor's drain,
# so that a parent's wire can join them at any height of the row; the
# gates collect on a track above the row, from whose middle g's column (G)
# rises to the top edge. The shared source straps to the rail, and s's
# column (S), beside the row, lands on the rail beyond its end and spans
# the cell. The ports' pins are in the schematic's order, a, b, g and s,
# read from the top down.
ROUTING = """
                 A         G         B     S
top              ↑         ↑         ↑     ↑
                 ║@a       ║         ║@b   ║
                 ║         ║@g       ║     ║@s↕
                 ║  g.g↑ ━━•━━ g.g↑  ║     ║
pair     [       ║       s.sd↓       ║     ║ ]  # M1 M2
           a.sd↓ •             b.sd↓ •     ║
s        [───────────── s ───────────────]─•
                                           ║
bottom                                     ↓
"""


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
    """The transistors side by side, sharing their source, above its tap,
    routed from `ROUTING`; on gf180mcuD, a's and b's vias one cut, where the
    lowering finds no room for a second (its subject is the known
    failures, not the cuts)."""
    if layout.pdk.name == "gf180mcuD":
        layout.state(
            single_cuts(
                ("a", "b"),
                why="the lowering finds no room for a second cut at their vias",
            )
        )
    native = layout.place_rows(row("M1 M2", name="pair", sd="down"), tap("s", name="s"))
    draw(layout, expand(parse(ROUTING), native, name="mismatched"), native)
