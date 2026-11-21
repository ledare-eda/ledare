"""Two RCs in a chain, X1's b driving X2's a through n, each a block: a
parent's tracks over blocks with capacitors. Its layout is its stick
diagram, two_rc.stk."""

from __future__ import annotations

from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Netlist, generator, ground, inout
from ledare.tests.passives_fixture.passives_fixture_pb2 import TwoRcParameters
from ledare.tests.passives_fixture.rc import rc


@generator(parameters=TwoRcParameters, ports=[inout("a"), inout("y"), ground("vss")])
def two_rc(p: TwoRcParameters, pdk: Pdk, netlist: Netlist) -> None:
    netlist.add("X1", rc(p.first, pdk), a="a", b="n", vss="vss")
    netlist.add("X2", rc(p.second, pdk), a="n", b="y", vss="vss")
