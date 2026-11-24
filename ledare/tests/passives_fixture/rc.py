"""An RC of Ledare's passives fixture: a resistor 40 um long from a to b,
and a MIM capacitor `size` wide and long from b to vss. Its layout is its
stick diagram, rc.stk: the resistor, the columns of a and b, the capacitor
and the column of vss, left to right, each column a pin over the whole
height, leaving m3 and m4 open for a parent's tracks over it."""

from __future__ import annotations

from ledare import units
from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Netlist, generator, ground, inout
from ledare.tests.passives_fixture.passives_fixture_pb2 import RcParameters


@generator(parameters=RcParameters, ports=[inout("a"), inout("b"), ground("vss")])
def rc(p: RcParameters, pdk: Pdk, netlist: Netlist) -> None:
    resistor = pdk.resistor_class("poly_high").resistor(l=units.um(40))
    netlist.add("R", resistor, a="a", b="b", body="vss")
    capacitor = pdk.capacitor_class("mim").capacitor(w=p.size, l=p.size)
    netlist.add("C", capacitor, a="b", b="vss")
