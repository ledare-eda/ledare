"""A specimen of the notches that one net's pads leave nearer than their
layer's space: two m3 rails either side of an axis, the layer's space
apart, each landing on one m2 run by a via2 of two cuts one above the
other, over the two cuts of a via1 at an m1 pin on the axis between them.
The via2s' m2 pads, wider than their m3 pads, stand nearer each other than
m2's space where the PDK's enclosures make them so (gf180mcuD, 0.18 um,
not sky130A), and the m2 between them, the run's and the via1's, is less
tall than they are, so that m2 leaves a notch above it and one below,
which the lowering fills (realization.rs's `joined_gaps`) and `Layout.finish`
finds where nothing fills them (`connectivity.notches`). The resistor is a
row of the rows' own placement, its declaration given as data
(`Layout.place_declarations`), and what the specimen draws stands about its
head as it stood about the head that `Layout`'s own `resistors`, since
deleted, drew."""

from __future__ import annotations

from dataclasses import dataclass

from ledare import units
from ledare.layout import cell_pb2
from ledare.layout.cell import Cell, Shape
from ledare.layout.devices import primitives
from ledare.layout.geometry import Rect
from ledare.layout.layout import Layout, two_cuts
from ledare.layout.routing import segment_cases
from ledare.layout.routing.graph import Graph, Pin, Segment, Via
from ledare.layout.routing.lowered import DrawnGraph, apply_lowering
from ledare.layout.stick.cases import case_drawing
from ledare.layout.tech import Tech
from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Block, Netlist, ground, inout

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
    native = layout.place_declarations(
        case_drawing.declarations(case_drawing.resistors("r0", "R0"))
    )
    # The body, the row's tap, to a column of vss left of the resistor, and
    # m's pin.
    tap = native.pins["r0.rail"]
    stack = primitives.via(
        tech, tap.layer, "m2", tap.rect.cx, tap.rect.cy, "vss", landed=(tap.layer,)
    )
    for shape in stack:
        layout.cell.add(shape.layer, shape.rect, shape.net, cell_pb2.Shape.BLOCK)
    landing = next(s for s in stack if s.layer == "m2")
    box = native.row("r0").envelope
    ground_x = tech.snap_down(box.x0 - 4 * layout.column_pitch("m3"))
    segment_cases.route(layout, landing, ground_x)
    b = native.pins["r0.R0.b"]
    layout.cell.pin(b.net, b.layer, b.rect)
    # The m1 from the resistor's head up to the window on the axis, which
    # holds the via1's m1 pad, two cuts along x, with its cuts' end
    # enclosure all round, as the lowering asks of a pin's window.
    head = native.pins["r0.R0.a"]
    x = tech.snap_down(head.rect.cx)
    y = tech.snap_down(head.rect.y1 + 2000)
    cut = tech.cut_between("m1", "m2")
    ends = tech.enclosure("m1", cut.name).ends
    window = Rect.centered(
        x, y, 2 * cut.size_nm + cut.space_nm + 2 * ends, cut.size_nm + 2 * ends
    )
    half = -(-tech.width("m1") // (2 * tech.grid)) * tech.grid
    strap = Rect(x - half, head.rect.y0, x + half, window.y0)
    layout.cell.add("m1", strap, NET, cell_pb2.Shape.BLOCK)
    layout.cell.add("m1", window, NET, cell_pb2.Shape.BLOCK)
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
        layout.cell.add("m3", rail, NET, cell_pb2.Shape.BLOCK)
    layout.cell.pin(NET, "m3", left)
    # vss's column, over the height that the rest gives the cell.
    column = segment_cases.column(layout, "vss", ground_x)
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
    segment_cases.ended(layout, "vss", column)
    return Case(block, layout.finish(), routing, drawn, (left, right), window)
