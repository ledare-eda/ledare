"""Two capacitors of two units each, 5 um wide and 8 um long, a precise
group, drawn from rows of capacitor units by a script, units.stk.star, every
unit turned a quarter: CA and CB, their top plates on top and their bottom
plates on ba and bb; and vss, the substrate under them, which the layout
ties by a tap row and no device of the schematic joins (`no_connect`). For
testing that LVS, comparing each capacitor's width and length swapped, and
the matching test read units turned a quarter (proposals/done/expressivity_gaps.md,
"Turned units")."""

from __future__ import annotations

from ledare.pdk.pdk import Pdk
from ledare.schematic.intents import precise_match
from ledare.schematic.schematic import Netlist, generator, ground, inout
from ledare.tests.capacitor_units_test.units_pb2 import UnitsParameters


@generator(
    parameters=UnitsParameters,
    ports=[inout("top"), inout("ba"), inout("bb"), ground("vss", no_connect=True)],
)
def turned(p: UnitsParameters, pdk: Pdk, netlist: Netlist) -> None:
    mim = pdk.capacitor_class("mim")
    for name, bottom in (("CA", "ba"), ("CB", "bb")):
        part = mim.capacitor(w=p.unit_width, l=p.unit_length, multiplier=2)
        netlist.add(name, part, a="top", b=bottom)
    netlist.add_intents(*precise_match(("CA", "CB")))
