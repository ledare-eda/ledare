"""Physical specimens for the segment graph, using native resistor terminals.

The resistors are rows of the rows' own placement, their declarations given
as data (`Layout.place_declarations`, the drawing step's own entry): R0 in a
frame of its own, R1 in a frame to its right and, in the branch, R2 in one
to its left, each raised by a row of vss's taps below it, so that each
stands one gap beside R0 and one gap above it, where the specimens placed
them before they were rows. Each row's tap, R1's and R2's raising rows'
among them, is joined by a via and a wire on m2 to a column of vss on m3
left of them all."""

from __future__ import annotations

from collections.abc import Sequence
from dataclasses import dataclass
from typing import Literal

from ledare import units
from ledare.layout import cell_pb2
from ledare.layout.cell import Cell, Shape
from ledare.layout.devices import primitives
from ledare.layout.geometry import Rect
from ledare.layout.layout import Layout, Stated
from ledare.layout.routing.graph import (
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
from ledare.layout.routing.lowered import DrawnGraph, apply_lowering
from ledare.layout.routing.lowering import Object
from ledare.layout.routing.orders import left_to_right
from ledare.layout.rows.declarations_pb2 import Declarations, DeclaredFrame
from ledare.layout.stick.cases import case_drawing
from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Block, Netlist, ground, inout

Kind = Literal["bend", "transition", "branch", "dogleg"]


@dataclass(frozen=True)
class Prepared:
    block: Block
    layout: Layout
    pins: dict[str, Shape]
    objects: dict[str, Object]
    # vss's column, which `ended` moves to the ends of the cell's lists.
    column: Rect


def _declared(count: int, gap: int, lift: int) -> Declarations:
    """The resistors' rows: R0's in a frame "r0", R1's in a frame "r1" to
    its right and, where there are three, R2's in a frame "r2" to its left,
    each of those two above a row of vss's taps ("r1_lift", "r2_lift"),
    `lift` nm below it; the frames `gap` nm apart, the rails of R0's row
    and of the raising rows level, so that vss's wires from their taps to
    its column run on one line and their vias there coincide."""

    def raised(row: str, device: str) -> DeclaredFrame:
        return case_drawing.frame(
            row,
            case_drawing.resistors(row, device),
            case_drawing.taps(f"{row}_lift", "vss"),
            gaps=[lift],
        )

    frames = [case_drawing.frame("r0", case_drawing.resistors("r0", "R0"))]
    frames.append(raised("r1", "R1"))
    if count == 3:
        frames.insert(0, raised("r2", "R2"))
    level = ["r0", "r1_lift"] if count == 2 else ["r2_lift", "r0", "r1_lift"]
    return case_drawing.frames(*frames, gaps=[gap] * (len(frames) - 1), align=level)


def route(
    layout: Layout, landing: Shape, x: int, landed: set[int] | None = None
) -> None:
    """vss's `landing` on m2 joined to its column at `x` on m3, as
    `Layout.route` drew it, written into the cell as its routing's: a wire
    on m2 from the landing's centre straight across to x, of m2's least
    width taken up to an even number of grid steps, and a via of one cut
    up to m3 there (`primitives.via`, `row_regions`), unless one stands
    there already: `landed` holds the heights at which this column's vias
    stand, to which it adds, so that two wires on one line land on one
    via, not on one drawn twice."""
    tech = layout.tech
    y, start = tech.snap_down(landing.rect.cy), tech.snap_down(landing.rect.cx)
    if not landing.rect.x0 <= x <= landing.rect.x1:
        half = -(-tech.width("m2") // (2 * tech.grid)) * tech.grid
        wire = Rect(min(start, x) - half, y - half, max(start, x) + half, y + half)
        layout.cell.add("m2", wire, "vss", cell_pb2.Shape.GENERATED)
    if landed is not None:
        if y in landed:
            return
        landed.add(y)
    regions = primitives.row_regions(tech, "m2", "m3", 1, "x")
    for shape in primitives.via(tech, "m2", "m3", x, y, "vss", regions=regions):
        layout.cell.add(shape.layer, shape.rect, shape.net, cell_pb2.Shape.GENERATED)


def column(layout: Layout, net: str, x: int, layer: str = "m3") -> Rect:
    """A column of `net` on `layer` centred on `x` over the height of what
    the cell holds so far, and the pin of `net` on it, written into the cell
    as `Layout.column` drew one: as wide as the layer's least width, or the
    pads of vias to it if they are wider, taken up to an even number of grid
    steps. Written once the rest of the cell is drawn and before the
    routing is lowered, which reads it as an obstacle, it stands where
    `Layout.column` stood it wherever the lowering draws nothing above or
    below what stood before it, as on `build`'s programs; a graph that
    reaches past it, as some of lowered_graphs_test's do, leaves it shorter
    than the cell, which none of those tests finishes. Its rectangle,
    which `ended` reads."""
    tech = layout.tech
    wide = tech.width(layer)
    for cut in tech.rules.cuts:
        if cut.above == layer or layer in cut.below:
            pad = primitives.via_pad(tech, layer, cut.name, horizontal=False)
            wide = max(wide, pad.width)
    wide = -(-wide // (2 * tech.grid)) * 2 * tech.grid
    box = layout.cell.bbox
    rect = Rect(x - wide // 2, box.y0, x - wide // 2 + wide, box.y1)
    layout.cell.add(layer, rect, net, cell_pb2.Shape.GENERATED)
    layout.cell.pin(net, layer, rect)
    return rect


def ended(layout: Layout, net: str, column: Rect, layer: str = "m3") -> None:
    """`net`'s column at `column` on `layer`, and its pin, moved to the
    ends of the cell's shapes and pins, where `Layout.column` drew them as
    `finish` began, after what the lowering drew, so that the finished
    cell's lists stand in the order that its GDS and its extracted
    netlist's ports read, as they stood before; called once the routing is
    lowered, before `finish`. The cell's fingerprint reads no order."""
    cell = layout.cell
    (shape,) = [
        s for s in cell.shapes if (s.layer, s.net, s.rect) == (layer, net, column)
    ]
    cell.shapes.remove(shape)
    cell.shapes.append(shape)
    (pin,) = [p for p in cell.pins if (p.layer, p.net, p.rect) == (layer, net, column)]
    cell.pins.remove(pin)
    cell.pins.append(pin)


def prepare(pdk: Pdk, kind: Kind, statements: Sequence[Stated] = ()) -> Prepared:
    """The specimen of `kind` on `pdk`, its layout stated `statements`
    before its rows are placed, as statements of the rows' heads, such as
    `single_cuts`, are stated before anything but the rows is drawn."""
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
    layout.state(*statements)
    gap = 4 * layout.column_pitch("m3")
    # The specimens placed each raised resistor's box `gap` above R0's, its
    # bottom at R0's top plus `gap`, as R1's at `gap` right of R0's, which
    # the frames' gap keeps, their envelopes being the boxes. A first
    # placement, each raising row `gap` below its resistor, measures how
    # far R1's bottom stands from R0's top plus `gap`; that difference
    # added to the raising row's gap stands it there.
    trial = Layout(block, pdk).place_declarations(_declared(count, gap, gap))
    r0, r1 = trial.row("r0").envelope, trial.row("r1").envelope
    native = layout.place_declarations(_declared(count, gap, gap + r0.y1 + gap - r1.y0))
    names = [f"R{i}" for i in range(count)]
    rows = {name: f"r{name[1:]}" for name in names}
    ground_x = min(native.row(row).envelope.x0 for row in rows.values()) - gap
    for name, row in rows.items():
        b = native.pins[f"{row}.{name}.b"]
        layout.cell.pin(b.net, b.layer, b.rect)
    # Existing body construction is outside the signal graph: each row's
    # tap, a resistor's and a raising row's, landed on m2 and routed to
    # vss's column.
    landed: set[int] = set()
    for placed in native.rows:
        if placed.rail is None:
            continue
        tap = placed.rail.shape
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
            layout.cell.add(shape.layer, shape.rect, shape.net, cell_pb2.Shape.BLOCK)
        landing = next(s for s in pads if s.layer == "m2")
        route(layout, landing, ground_x, landed)
    return Prepared(
        block,
        layout,
        {f"{name}.a": native.pins[f"{row}.{name}.a"] for name, row in rows.items()},
        {name: Object(native.row(row).envelope) for name, row in rows.items()},
        column(layout, "vss", ground_x),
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
    ended(fixture.layout, "vss", fixture.column)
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
        layout.cell.add(pad.layer, pad.rect, pad.net, cell_pb2.Shape.BLOCK)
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
        fixture.block, layout, {**fixture.pins, **pads}, fixture.objects, fixture.column
    ), graph
