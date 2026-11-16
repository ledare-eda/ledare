"""A specimen of the notches that one net's pads leave nearer than their
layer's space: two m3 rails either side of an axis, the layer's space
apart, each landing on one m2 run by a via2 of two cuts one above the
other, over the two cuts of a via1 at an m1 pin on the axis between them.
The via2s' m2 pads, wider than their m3 pads, stand nearer each other than
m2's space where the PDK's enclosures make them so (gf180mcuD, 0.18 um,
not sky130A), and the m2 between them, the run's and the via1's, is less
tall than they are, so that m2 leaves a notch above it and one below,
which the lowering fills (realization.rs's `joined_gaps`) and `Layout.finish`
finds where nothing fills them (`connectivity.notches`)."""

from __future__ import annotations

from dataclasses import dataclass

from ic.ledare import units
from ic.ledare.layout.cell import Cell, Shape
from ic.ledare.layout.devices import primitives
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import Layout, two_cuts
from ic.ledare.layout.routing.graph import Graph, Pin, Segment, Via
from ic.ledare.layout.routing.lowered import DrawnGraph, apply_lowering
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.schematic import Block, Netlist, ground, inout

# The net of the pads, the rails and the pin on the axis.
NET = "n"


@dataclass(frozen=True)
class Case:
    block: Block
    cell: Cell
    graph: Graph
    drawn: DrawnGraph
    # The rails, left and right, and the m1 window on the axis that the
    # via1 stands in.
    rails: tuple[Rect, Rect]
    window: Rect


def pad(tech: Tech, bottom: str, top: str, along: str, layer: str) -> Rect:
    """The pad on ``layer`` of a via of two cuts side by side along
    ``along`` from ``bottom`` to ``top`` about the origin, as the lowering
    draws one."""
    shapes = primitives.via(
        tech,
        bottom,
        top,
        0,
        0,
        NET,
        landed={bottom, top},
        regions=primitives.row_regions(tech, bottom, top, 2, along),
    )
    return next(s.rect for s in shapes if s.layer == layer)


def graph() -> Graph:
    """The via1 at the pin on the axis, the via2s at the rails, and the m2
    run from the left via2 through the via1 to the right one."""
    return Graph(
        (
            Pin("axis", "axis"),
            Pin("west", "west"),
            Pin("east", "east"),
            Via("lift", "m1", "m2", at="axis"),
            Via("left", "m2", "m3", at="west"),
            Via("right", "m2", "m3", at="east"),
        ),
        (
            Segment("run.west", "m2", "left", "lift", "right"),
            Segment("run.east", "m2", "lift", "right", "right"),
        ),
    )


def build(pdk: Pdk) -> Case:
    """The specimen above a resistor whose head the pin on the axis
    reaches, lowered and finished."""
    nets = Netlist()
    resistor = pdk.resistor_class("poly_high").resistor(l=units.um(6))
    nets.add("R0", resistor, a=NET, b="m", body="vss")
    block = nets.build("facing_pads", [inout(NET), inout("m"), ground("vss")])
    layout = Layout(block, pdk)
    tech = layout.tech
    device = layout.resistors("R0")
    device.place(left=0, bottom=0)
    # The body, to a column of vss left of the resistor, and m's pin.
    tap = device.terminal("R0", "body")
    stack = primitives.via(
        tech, tap.layer, "m2", tap.rect.cx, tap.rect.cy, "vss", landed=(tap.layer,)
    )
    for shape in stack:
        layout.add(shape.layer, shape.rect, shape.net)
    landing = next(s for s in stack if s.layer == "m2")
    ground_x = tech.snap_down(device.bbox.x0 - 4 * layout.column_pitch("m3"))
    layout.route("vss", landing, ground_x, "m3")
    layout.column("vss", ground_x, "m3")
    b = device.terminal("R0", "b")
    layout.cell.pin(b.net, b.layer, b.rect)
    # The m1 from the resistor's head up to the window on the axis, which
    # holds the via1's m1 pad, two cuts along x, with its cuts' end
    # enclosure all round, as the lowering asks of a pin's window.
    head = device.terminal("R0", "a")
    x = tech.snap_down(head.rect.cx)
    y = tech.snap_down(head.rect.y1 + 2000)
    cut = tech.cut_between("m1", "m2")
    ends = tech.enclosure("m1", cut.name).ends
    window = Rect.centered(
        x, y, 2 * cut.size_nm + cut.space_nm + 2 * ends, cut.size_nm + 2 * ends
    )
    half = -(-tech.width("m1") // (2 * tech.grid)) * tech.grid
    layout.add("m1", Rect(x - half, head.rect.y0, x + half, window.y0), NET)
    layout.add("m1", window, NET)
    # The rails, as wide as the via2s' m3 pads, two cuts along y, and the
    # space of m3 apart.
    wide = pad(tech, "m2", "m3", "y", "m3").width
    centre = tech.snap_up(-(-(wide + tech.space("m3")) // 2))
    tall = 2000
    rails = tuple(
        Rect(
            x + side * centre - wide // 2,
            y - tall,
            x + side * centre - wide // 2 + wide,
            y + tall,
        )
        for side in (-1, 1)
    )
    left, right = rails
    for rail in rails:
        layout.add("m3", rail, NET)
    layout.cell.pin(NET, "m3", left)
    pins = {
        "axis": Shape("m1", window, NET),
        "west": Shape("m3", left, NET),
        "east": Shape("m3", right, NET),
    }
    # The via2s' cuts one above the other, as the solve would otherwise
    # choose them.
    layout.state(two_cuts(("left", "right"), along="y"))
    routing = graph()
    drawn = apply_lowering(layout, routing, pins)
    return Case(block, layout.finish(), routing, drawn, (left, right), window)
