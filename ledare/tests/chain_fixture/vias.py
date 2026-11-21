"""The schematic of the shared fixture's via stacks: a stage placed by a
parent, which joins its ports by stacks of vias up to m5. Its layout is its
stick diagram, vias.stk: the stage's ground rail continued on m1 out beside
it to a stack up to an m5 column, its output's pin continued on m3 up above
it to a stack up to an m5 wire, and its input's pin passed through."""

from __future__ import annotations

from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Netlist, generator, ground, inp, out
from ledare.tests.chain_fixture.chain_fixture_pb2 import ViasParameters
from ledare.tests.chain_fixture.stage import stage


@generator(parameters=ViasParameters, ports=[inp("a"), out("y"), ground("vss")])
def vias(p: ViasParameters, pdk: Pdk, netlist: Netlist) -> None:
    netlist.add("X1", stage(p.stage, pdk), a="a", y="y", vss="vss")
