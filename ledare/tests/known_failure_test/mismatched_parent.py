"""A block that places the mismatched block as its own test checks it, for
testing that the matching test leaves that block's shortfalls to its own
test and counts those that the parent's wires add: the wire of `b` runs
across both transistors' gates, another net's metal over M1's (b is M2's
drain), as its stick diagram, mismatched_parent.stk, draws it. It names the
mismatched block's target as its child, so the build fills in its
parameters from that target's, and its children test checks that it places
it at them."""

from __future__ import annotations

from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Netlist, generator, ground, inout, inp
from ledare.tests.known_failure_test.mismatched import mismatched
from ledare.tests.known_failure_test.mismatched_parent_pb2 import (
    MismatchedParentParameters,
)


@generator(
    parameters=MismatchedParentParameters,
    ports=[inout("a"), inout("b"), inp("g"), ground("s")],
)
def mismatched_parent(
    p: MismatchedParentParameters, pdk: Pdk, netlist: Netlist
) -> None:
    netlist.add("X1", mismatched(p.mismatched, pdk), a="a", b="b", g="g", s="s")
