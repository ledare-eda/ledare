"""A block that places the resistor that gives its own figure in place of
Ledare's estimate of its mismatch (`resistor_overridden` in BUILD.bazel),
whose own Monte Carlo samples deal the resistor's units by Ledare's
estimate all the same: a parent's spec follows its own declines and
overrides, never its children's (proposals/done/estimates.md, decision 6).
Its spec is the resistor's, resistor.spec."""

from __future__ import annotations

from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Netlist, generator, ground, inout
from ledare.tests.estimates_test.parent_pb2 import ParentParameters
from ledare.tests.estimates_test.resistor import resistor


@generator(parameters=ParentParameters, ports=[inout("a"), ground("b")])
def parent(params: ParentParameters, pdk: Pdk, netlist: Netlist) -> None:
    netlist.add("X1", resistor(params.resistor, pdk), a="a", b="b")
