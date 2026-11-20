"""variant_test's block, of which variants are declared: one transistor,
with its source tied to the bulk, at the sizes of its parameters."""

from __future__ import annotations

from ledare.layout.layout import Layout, layout, row, single_cuts, tap
from ledare.layout.routing.pictures import draw, expand, parse
from ledare.pdk.pdk import Pdk
from ledare.schematic.intents import Aggressor, Sensitive
from ledare.schematic.schematic import Netlist, generator, ground, inout, inp
from ledare.tests.variant_test.sized_pb2 import SizedParameters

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


@generator(parameters=SizedParameters, ports=[inout("d"), inp("g"), ground("s")])
def sized(p: SizedParameters, pdk: Pdk, netlist: Netlist) -> None:
    nmos = pdk.device_class("core").nmos(w=p.w, l=p.l, fingers=p.fingers)
    netlist.add("M1", nmos, d="d", g="g", s="s", b="s")
    # The gate's wiring, and the drain's beside it, whose coupling the
    # spec holds to a limit of its use's, 0 where the use asks for what
    # only the schematic meets (sized.spec, `schematic_only`).
    netlist.add_intents(Sensitive("g"), Aggressor("d"))


@layout(schematic=sized)
def sized_layout(p: SizedParameters, layout: Layout) -> None:
    """The transistor below the tap of its source, which is its bulk,
    routed from `ROUTING`, of any fingers. On gf180mcuD, s's vias one cut,
    where the lowering finds no room for a second on the wide variant."""
    if layout.pdk.name == "gf180mcuD":
        layout.state(
            single_cuts(
                "s", why="the lowering finds no room for a second cut at its vias"
            )
        )
    native = layout.place_rows(tap("s", name="s"), row("M1", name="m1", sd="up"))
    draw(layout, expand(parse(ROUTING), native, name="sized"), native)
