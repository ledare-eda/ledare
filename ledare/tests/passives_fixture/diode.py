"""A diode of Ledare's passives fixture: an N+ diode `size` square from
vss, the substrate, to g. Its layout is its stick diagram, diode.stk: the
diode over its tap and its terminals' columns to its right, each a pin over
the whole height, leaving m3 and m4 open for a parent's tracks over it."""

from __future__ import annotations

from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Netlist, generator, ground, inout
from ledare.tests.passives_fixture.passives_fixture_pb2 import DiodeParameters


@generator(parameters=DiodeParameters, ports=[inout("g"), ground("vss")])
def diode(p: DiodeParameters, pdk: Pdk, netlist: Netlist) -> None:
    netlist.add(
        "D", pdk.diode_class("ndiode").diode(w=p.size, l=p.size), a="vss", c="g"
    )
