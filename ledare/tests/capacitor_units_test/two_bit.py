"""Two bits of a binary-weighted capacitor array, as the capacitor array's
are, drawn from rows of capacitor units by a script, units.stk.star: C0, of
one unit, C1, of two, and a dummy LSB, CD, of one, their top plates on top
and their bottom plates on b0, b1 and bd, a precise group, as the array's
bits are; and vss, the substrate under them, which the layout ties by a tap
row and no device of the schematic joins (`no_connect`). Ledare's fixture of
proposals/done/expressivity_gaps.md's step 3."""

from __future__ import annotations

from ledare.pdk.pdk import Pdk
from ledare.schematic.intents import precise_match
from ledare.schematic.schematic import Netlist, generator, ground, inout
from ledare.tests.capacitor_units_test.units_pb2 import UnitsParameters


@generator(
    parameters=UnitsParameters,
    ports=[
        inout("top"),
        inout("b0"),
        inout("b1"),
        inout("bd"),
        ground("vss", no_connect=True),
    ],
)
def two_bit(p: UnitsParameters, pdk: Pdk, netlist: Netlist) -> None:
    mim = pdk.capacitor_class("mim")
    for name, bottom, units in (("C0", "b0", 1), ("C1", "b1", 2), ("CD", "bd", 1)):
        part = mim.capacitor(w=p.unit_width, l=p.unit_length, multiplier=units)
        netlist.add(name, part, a="top", b=bottom)
    netlist.add_intents(*precise_match(("C0", "C1", "CD")))
