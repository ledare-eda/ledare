"""A block that places the mismatched block as its own test checks it, for
testing that the matching test leaves that block's shortfalls to its own
test and counts those that the parent's wires add: the wire of `b` runs
across the middle of both transistors' gates, another net's metal over
M1's (b is M2's drain). It names the mismatched block's target as its
child, so the build fills in its parameters from that target's, and its
children test checks that it places it at them."""

from __future__ import annotations

from ic.ledare.known_failure_test.mismatched import mismatched, mismatched_layout
from ic.ledare.known_failure_test.mismatched_parent_pb2 import (
    MismatchedParentParameters,
)
from ic.ledare.layout.layout import Layout, layout, single_cuts
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.schematic import Netlist, generator, ground, inout, inp


@generator(
    parameters=MismatchedParentParameters,
    ports=[inout("a"), inout("b"), inp("g"), ground("s")],
)
def mismatched_parent(
    p: MismatchedParentParameters, pdk: Pdk, netlist: Netlist
) -> None:
    netlist.add("X1", mismatched(p.mismatched, pdk), a="a", b="b", g="g", s="s")


@layout(schematic=mismatched_parent)
def mismatched_parent_layout(p: MismatchedParentParameters, layout: Layout) -> None:
    """The mismatched block, its ports joined by wires across it: b's
    first, across the middle of its transistors' gates (their channels, the
    diffusion that has no net), then the others where they keep clear of
    it. `connect` draws one cut where it joins them, as direct drawing does
    unless it asks for more, which the fixture, whose subject is the known
    failures, states."""
    layout.state(
        single_cuts(
            ("a", "b", "g", "s"),
            why="connect joins the ports by one cut, as the fixture draws it",
        )
    )
    x1 = layout.instance("X1", mismatched_layout)
    channel = next(s.rect for s in x1.cell.shapes if s.layer == "diff" and not s.net)
    layout.connect("b", y=layout.tech.snap_down(channel.cy))
    for net in ("a", "g", "s"):
        layout.connect(net)
