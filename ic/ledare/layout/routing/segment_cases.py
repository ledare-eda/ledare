"""Physical specimens for the segment graph, using native resistor terminals."""

from __future__ import annotations

from dataclasses import dataclass
from typing import Literal

from ic.ledare import units
from ic.ledare.layout.cell import Cell, Shape
from ic.ledare.layout.devices import primitives
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import Layout
from ic.ledare.layout.routing.graph import (
    Correspondence,
    Export,
    Graph,
    Junction,
    Leg,
    Pin,
    Segment,
    Via,
    path,
)
from ic.ledare.layout.routing.lowered import DrawnGraph, apply_lowering
from ic.ledare.layout.routing.lowering import Object
from ic.ledare.layout.routing.orders import left_to_right
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.schematic import Block, Netlist, ground, inout

Kind = Literal["bend", "transition", "branch", "dogleg"]


@dataclass(frozen=True)
class Prepared:
    block: Block
    layout: Layout
    pins: dict[str, Shape]
    objects: dict[str, Object]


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
        {name: Object(d.bbox) for name, d in devices.items()},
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
    drawn = apply_lowering(fixture.layout, graph, fixture.pins, fixture.objects)
    return Case(fixture.block, fixture.layout.finish(), graph, drawn)


def three_vias(pdk: Pdk, *, mirrored: bool = False) -> tuple[Prepared, Graph]:
    """The bend's resistors, with two square pads of m1 on link drawn
    directly, each as wide as one via1's pad either way, at the height of
    R1's a, far to the left of both, one beyond the other, or, ``mirrored``,
    either side of x = 0 at the same distance: the layout, with the pads
    among its pins ("p" and "q"), and a graph that joins R0's a to R1's a on
    m1 through a via up to m2 at its corner ("vj"), which takes two cuts,
    and a via on each pad ("vp", "vq"), which a second cut's pad fits
    neither way, on m2 to it, the two paired as mirror images where
    ``mirrored``. Each via makes a connection of its own (decisions/
    verification.md, "The redundant cuts hold every connection to two cuts
    ...")."""
    fixture = prepare(pdk, "bend")
    layout = fixture.layout
    tech = layout.tech
    grid = tech.grid
    via1 = tech.cut_between("m1", "m2")
    m1 = tech.enclosure("m1", via1.name)
    # A pad's enclosure of its cut, as the pin's window holds it, the PDK's
    # figure for a matched device's cuts at least.
    enclosure = max(
        m1.sides, m1.ends, tech.snap_up(tech.matched_enclosure("m1", via1.name))
    )
    across = -(-(via1.size_nm + 2 * enclosure) // (2 * grid)) * 2 * grid
    y = fixture.pins["R1.a"].rect.cy
    far = max(o.rect.x1 for o in fixture.objects.values()) + 4000
    far = -(-far // (2 * grid)) * 2 * grid
    pads = {
        "p": Shape("m1", Rect.centered(-far, y, across, across), "link"),
        "q": Shape(
            "m1",
            Rect.centered(far if mirrored else -2 * far, y, across, across),
            "link",
        ),
    }
    for pad in pads.values():
        layout.add(pad.layer, pad.rect, pad.net)
    if mirrored:
        wires = (
            Segment("p-j", "m2", "vp", "vj", "right"),
            Segment("j-q", "m2", "vj", "vq", "right"),
        )
    else:
        wires = (
            Segment("q-p", "m2", "vq", "vp", "right"),
            Segment("p-j", "m2", "vp", "vj", "right"),
        )
    graph = Graph(
        (
            Pin("a", "R0.a"),
            Pin("b", "R1.a"),
            Pin("p", "p"),
            Pin("q", "q"),
            Via("vj", "m1", "m2"),
            Via("vp", "m1", "m2", at="p"),
            Via("vq", "m1", "m2", at="q"),
        ),
        (
            Segment("link.rise", "m1", "a", "vj", "up"),
            Segment("link.across", "m1", "vj", "b", "right"),
            *wires,
        ),
        exports=(Export("link", "link.rise"),),
        correspondences=(
            (Correspondence("pads", (("vp", "vq"),), ("p", "q"), "mirror_x"),)
            if mirrored
            else ()
        ),
    )
    return Prepared(
        fixture.block, layout, {**fixture.pins, **pads}, fixture.objects
    ), graph
