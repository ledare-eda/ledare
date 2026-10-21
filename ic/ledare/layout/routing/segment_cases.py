"""Physical specimens for the segment graph, using native resistor terminals."""

from __future__ import annotations

from dataclasses import dataclass
from typing import Literal

from ic.ledare import units
from ic.ledare.layout import primitives
from ic.ledare.layout.cell import Cell, Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import Layout
from ic.ledare.layout.routing.graph import (
    Export,
    Graph,
    Junction,
    Leg,
    Pin,
    Segment,
    Via,
    path,
)
from ic.ledare.layout.routing.lowering import DrawnGraph, lower
from ic.ledare.layout.routing.orders import left_to_right
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.schematic import Block, Netlist, ground, inout

Kind = Literal["bend", "transition", "branch", "dogleg"]


@dataclass(frozen=True)
class Prepared:
    block: Block
    layout: Layout
    pins: dict[str, Shape]
    objects: dict[str, Rect]


def prepare(pdk: Pdk, kind: Kind) -> Prepared:
    nets = Netlist()
    count = 3 if kind == "branch" else 2
    for i in range(count):
        resistor = pdk.resistor_class("poly_high").resistor(l=units.um(6))
        nets.add(f"R{i}", resistor, a="link", b=f"b{i}", body="vss")
    block = nets.build(
        "segment_" + kind,
        [inout("link"), ground("vss"), *(inout(f"b{i}") for i in range(count))],
    )
    layout = Layout(block, pdk)
    devices = {f"R{i}": layout.resistors(f"R{i}") for i in range(count)}
    first = devices["R0"]
    first.place(left=0, bottom=0)
    gap = 4 * layout.column_pitch("m3")
    devices["R1"].place(left=first.bbox.x1 + gap, bottom=first.bbox.y1 + gap)
    if count == 3:
        devices["R2"].place(right=first.bbox.x0 - gap, bottom=first.bbox.y1 + gap)
    ground_x = min(d.bbox.x0 for d in devices.values()) - gap
    for name, device in devices.items():
        b = device.terminal(name, "b")
        layout.cell.pin(b.net, b.layer, b.rect)
        tap = device.terminal(name, "body")
        # Existing body construction is outside the signal graph.
        pads = primitives.via(
            layout.tech,
            tap.layer,
            "m2",
            tap.rect.cx,
            tap.rect.cy,
            "vss",
            landed=(tap.layer,),
        )
        for shape in pads:
            layout.add(shape.layer, shape.rect, shape.net)
        landing = next(s for s in pads if s.layer == "m2")
        layout.route("vss", landing, ground_x, "m3")
    layout.column("vss", ground_x, "m3")
    return Prepared(
        block,
        layout,
        {name + ".a": d.terminal(name, "a") for name, d in devices.items()},
        {name: d.bbox for name, d in devices.items()},
    )


def program(kind: Kind, *, sugar: bool = False) -> Graph:
    pins = (Pin("a", "R0.a"), Pin("b", "R1.a"))
    if kind == "transition":
        nodes = (
            *pins,
            Via("a_lift", "m1", "m3"),
            Via("b_lift", "m1", "m3"),
        )
        start, end, layer = "a_lift", "b_lift", "m3"
    else:
        nodes = pins
        start, end, layer = "a", "b", "m1"
    if kind == "dogleg":
        legs = (Leg("leave", "right"), Leg("spine", "up"), Leg("enter", "right"))
    else:
        legs = (Leg("rise", "up"), Leg("across", "right"))
    # The handwritten and helper-expanded descriptions are deliberately both
    # retained, to test that the helper adds no routing policy.
    if sugar:
        route = path("link", start, end, layer=layer, legs=legs)
        joints, segments = route.nodes, route.segments
    elif kind == "dogleg":
        joints = (
            Junction("link.after_leave", layer),
            Junction("link.after_spine", layer),
        )
        segments = (
            Segment("link.leave", layer, start, "link.after_leave", "right"),
            Segment("link.spine", layer, "link.after_leave", "link.after_spine", "up"),
            Segment("link.enter", layer, "link.after_spine", end, "right"),
        )
    else:
        joints = (Junction("link.after_rise", layer),)
        segments = (
            Segment("link.rise", layer, start, "link.after_rise", "up"),
            Segment("link.across", layer, "link.after_rise", end, "right"),
        )
    if kind == "branch":
        nodes = (*nodes, Pin("c", "R2.a"))
        segments = (*segments, Segment("branch", layer, "link.after_rise", "c", "left"))
    orders = (left_to_right(["R0", "link.spine", "R1"]),) if kind == "dogleg" else ()
    if kind == "transition":
        segments = (
            *segments,
            Segment("native_a", "m1", "a", "a_lift", "right"),
            Segment("native_b", "m1", "b_lift", "b", "right"),
        )
        orders = (left_to_right(["R0", "a_lift", "b_lift", "R1"]),)
    return Graph(
        (*nodes, *joints), segments, orders, (Export("link", segments[0].name),)
    )


@dataclass(frozen=True)
class Case:
    block: Block
    cell: Cell
    graph: Graph
    drawn: DrawnGraph


def build(pdk: Pdk, kind: Kind, *, sugar: bool = False) -> Case:
    fixture = prepare(pdk, kind)
    graph = program(kind, sugar=sugar)
    drawn = lower(fixture.layout, graph, fixture.pins, fixture.objects)
    return Case(fixture.block, fixture.layout.finish(), graph, drawn)
