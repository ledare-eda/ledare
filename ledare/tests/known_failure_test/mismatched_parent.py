"""A block that places the mismatched block as its own test checks it, for
testing that the matching test leaves that block's shortfalls to its own
test and counts those that the parent's wires add: the wire of `b` runs
across the middle of both transistors' gates, another net's metal over
M1's (b is M2's drain). It names the mismatched block's target as its
child, so the build fills in its parameters from that target's, and its
children test checks that it places it at them."""

from __future__ import annotations

from ledare.layout.layout import Layout, LayoutError, Rect, layout, single_cuts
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


@layout(schematic=mismatched_parent)
def mismatched_parent_layout(p: MismatchedParentParameters, layout: Layout) -> None:
    """The mismatched block, the cell that its own layout drew placed at the
    origin (`Cell.place`), its ports joined by m4 wires across it, each with
    a via down to each of its pins, and each its port's pin: b's first,
    across the middle of its transistors' gates (their channels, the
    diffusion that has no net); g's as high as its pin holds it, a's a
    pitch below, and s's a pitch below b's, where the pins hold each. The
    vias draw one cut, as direct drawing does unless it asks for more,
    which the fixture, whose subject is the known failures, states."""
    layout.state(
        single_cuts(
            ("a", "b", "g", "s"),
            why="the parent joins the ports by one cut, as the fixture draws it",
        )
    )
    child = layout.children.cell("X1", layout.schematic.instance("X1"), layout.pdk)
    x1 = layout.cell.place("X1", child)
    tech = layout.tech
    channel = next(s.rect for s in x1.cell.shapes if s.layer == "diff" and not s.net)
    pitch = layout.column_pitch("m4")
    heights = {"b": tech.snap_down(channel.cy)}
    heights["g"] = tech.snap_down(min(pin.rect.y1 for pin in x1.pins("g")) - pitch // 2)
    heights["a"] = heights["g"] - pitch
    heights["s"] = heights["b"] - pitch
    if heights["a"] - pitch < heights["b"]:
        raise LayoutError(
            f"a's wire at {heights['a']} nm stands within a pitch of b's at "
            f"{heights['b']} nm"
        )
    box = x1.bbox
    half = tech.width("m4") // 2
    for net, y in heights.items():
        for pin in x1.pins(net):
            if not pin.rect.y0 + pitch // 2 <= y <= pin.rect.y1 - pitch // 2:
                raise LayoutError(
                    f"{net}'s pin at {pin.rect} doesn't hold a wire at {y} nm"
                )
            layout.via(net, tech.snap_down(pin.rect.cx), y, pin.layer, "m4")
        layout.wire(net, "m4", (box.x0 + half, y), (box.x1 - half, y))
        layout.pin(net, "m4", Rect(box.x0, y - half, box.x1, y + half))
