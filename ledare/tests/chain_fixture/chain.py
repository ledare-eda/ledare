"""The schematic of Ledare's shared chain fixture: two stages, X1 driving
X2 through mid, each placed at the parameters of its target. Its layout is
its stick diagram, chain.stk: a row of the two stages' cells, the second
mirrored, its ground their rails continued on m1, and its other nets
tracks on m4 over them, mid's where X1's output's pin and X2's input's
overlap."""

from __future__ import annotations

from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Netlist, generator, ground, inp, out
from ledare.tests.chain_fixture.chain_fixture_pb2 import ChainParameters
from ledare.tests.chain_fixture.stage import stage


@generator(parameters=ChainParameters, ports=[inp("a"), out("y"), ground("vss")])
def chain(p: ChainParameters, pdk: Pdk, netlist: Netlist) -> None:
    netlist.add("X1", stage(p.first, pdk), a="a", y="mid", vss="vss")
    netlist.add("X2", stage(p.second, pdk), a="mid", y="y", vss="vss")
