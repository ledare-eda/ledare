"""Two diodes on g, each a block of its own: a parent's tracks join the
children's diodes, which LVS finds and the extraction names. Its layout is
its stick diagram, two_diodes.stk."""

from __future__ import annotations

from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Netlist, generator, ground, inout
from ledare.tests.passives_fixture.diode import diode
from ledare.tests.passives_fixture.passives_fixture_pb2 import TwoDiodesParameters


@generator(parameters=TwoDiodesParameters, ports=[inout("g"), ground("vss")])
def two_diodes(p: TwoDiodesParameters, pdk: Pdk, netlist: Netlist) -> None:
    netlist.add("X1", diode(p.first, pdk), g="g", vss="vss")
    netlist.add("X2", diode(p.second, pdk), g="g", vss="vss")
