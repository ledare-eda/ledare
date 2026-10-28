"""A block that is known to fail post-layout, for testing `ledare_block`:
one transistor, with its source tied to the bulk."""

from __future__ import annotations

from ic.ledare.layout.layout import Layout, layout, row, tap
from ic.ledare.layout.routing.pictures import draw, expand, parse
from ic.ledare.parameters_pb2 import NoParameters
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.schematic import Netlist, generator, ground, inout, inp

# The drains collect on a track below the tap, from whose last contact the
# drains' column (D) rises across the rail to the top edge, and the gates
# on a track below the row, from whose last contact the gates' column (G)
# falls to the bottom edge. The sources strap to the rail, and s's column
# (S), beside the transistor, lands on the rail beyond its end and spans
# the cell. The ports' pins are in the schematic's order, d, g and s, read
# from the top down.
ROUTING = """
                  D   G     S
top               ↑         ↑
                  ║@d       ║
s        [────────║── s ──]─•
         d.sd↑ ━━━•         ║
m1       [   s.sd↑          ║ ]  # M1
          g.g↓ ━━━━━━━•     ║
                      ║@g   ║
                      ║     ║@s↕
bottom                ↓     ↓
"""


@generator(parameters=NoParameters, ports=[inout("d"), inp("g"), ground("s")])
def unfinished(p: NoParameters, pdk: Pdk, netlist: Netlist) -> None:
    core = pdk.device_class("core")
    nmos = core.nmos(w=2 * core.min_length_nm, l=core.min_length_nm)
    netlist.add("M1", nmos, d="d", g="g", s="s", b="s")


@layout(schematic=unfinished)
def unfinished_layout(p: NoParameters, layout: Layout) -> None:
    """The transistor below the tap of its source, which is its bulk,
    routed from `ROUTING`."""
    native = layout.place_rows(tap("s", name="s"), row("M1", name="m1", sd="up"))
    draw(layout, expand(parse(ROUTING), native, name="unfinished"), native)
