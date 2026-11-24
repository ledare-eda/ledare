"""The conformance suite's fixtures (conformance_test.py): for a hazard of the
catalogue (`Signoff` in ledare/pdk/signoff.proto), a layout that breaks it,
drawn from a PDK's rules, so that one fixture serves every PDK: its rows
placed from a stick diagram of rows alone (testdata/*.stk, diagrams.py), as
the drawing step places them, and its wires and pins, which break a rule on
purpose or stand where no diagram puts them, written into the cell
(`Cell.add`, `Cell.pin`) before it is finished; a passive device as the
PDK's device library draws it. The well bias's fixture alone still draws
through Python's `Layout`, as its diodes are read as Ledare's cells and no
diagram draws a diode yet. Each is a function of the PDK that returns the
finished cell with its circuit (`Fixture`), in `FIXTURES` by the hazard's
field; a step of docs/proposals/done/signoff.md that builds a check adds
its hazard's. The voltage check, which reads no layout, has a fixture of
its own (`voltage_fixture`): devices and their DC states' voltages, and
their activities' periods, beyond each figure that the check holds, the
descriptor's and Ledare's estimates of what it leaves out; and so has the
resistor current check (`resistor_fixture`), a resistor of each class and
its DC states' currents beyond each figure; the high-voltage wells' check
(`high_voltage_well`), a well that a tap ties to a net, drawn without the
marker, and a DC state that puts the net above the rule's voltage; and the
electromigration check (`electromigration_fixture`), an inverter of
Ledare's own drawn on the PDK and a DC state whose current from vdd to vss,
at every column of the limits, the PDK's and Ledare's estimates' of those
that it leaves out, puts a wire or a cut over its limit, and each layer
whose figure an estimate gives there; and the poly checks (`poly_fixture`),
a run of poly at its least width, the one link between two pieces of a
net's metal, and a DC state whose current through it is over the PDK's
figure per um, and which is narrower than Ledare's estimate of the width
below which a run is narrow. The antenna fixture repaired by a diode on its
long wire's net (`repaired_antenna`), in its cell or in a cell of its own,
breaks no rule, which shows that the decks credit a diode that a block
adds. The diode bias check, which reads no layout, has an inverter whose
input two diodes protect (`protected_inverter`), a chain of two, whose
diodes are in its children (`protected_chain`), an input of diodes alone
(`protected_input`), and an NMOS whose gate a P+ diode protects
(`protected_nmos`), each junction's figure held by diodes alone.
"""

from __future__ import annotations

import math
from collections.abc import Callable, Iterable, Mapping
from dataclasses import dataclass
from typing import assert_never

import numpy as np

from ledare import units, units_pb2
from ledare.circuit import circuit_pb2
from ledare.circuit import devices as circuit_devices
from ledare.layout import cell_pb2
from ledare.layout.cell import Cell, OpenLayersStatement, Shape
from ledare.layout.devices import mos, passives, primitives
from ledare.layout.geometry import Rect, Transform
from ledare.layout.layout import Layout, NativeRows, row, tap
from ledare.layout.taps.tap_distance_testing import fixture_pdk
from ledare.layout.tech import Tech
from ledare.pdk import high_voltage_well_rule_pb2, model_bins, pdk_pb2, signoff_pb2
from ledare.pdk.pdk import Pdk
from ledare.quantity.quantity import value_in
from ledare.schematic.intents import SpeedCritical, moderate_match
from ledare.schematic.parts import Mosfet, Part
from ledare.schematic.schematic import (
    Block,
    Netlist,
    bias,
    generator,
    ground,
    inout,
    inp,
    out,
    supply,
)
from ledare.schematic.testing import fragment
from ledare.signoff import diagrams
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.entering import Currents, Entering
from ledare.signoff.electromigration.simulation import Voltages, VoltageWaveforms
from ledare.signoff.electromigration.testing import inverter_layout, through_inverter
from ledare.signoff.resistor_currents import resistor_currents
from ledare.signoff.symmetry import operating_point
from ledare.signoff.voltages import voltages

# The antenna's wire: long enough that a least gate on it is far over every
# PDK's limit for m1, by its sidewall: on sky130A, 8.6 of Magic's 400; on
# gf180mcuD, whose least gate that the rows draw is 0.36 by 0.28 um, about
# 8 of ANT.2's 400.
ANTENNA_WIRE_NM = 300_000


# The antenna fixture's second gate, in a cell of its own: how far to the
# left of the first it is, far beyond any rule between their shapes; how far
# along the first's long wire the m3 that joins them comes down to it, just
# beyond the wire's corner, as an m3 run to the wire's far end would break
# m3's own limit and the second gate's rail would have to run as far back;
# and its width, in least widths, so wide that the long wire over both
# gates is under every PDK's m1 limit, about 0.7 of it, so that a check that
# counts it over both misses it.
SECOND_GATE_NM = 10_000
JOIN_NM = 2_000
SECOND_GATE_WIDTHS = 11


@dataclass(frozen=True)
class Fixture:
    """A fixture's finished cell, and the circuit of its modules."""

    cell: Cell
    circuit: circuit_pb2.Package


def _least(pdk: Pdk, pmos: bool = False, widths: int = 1) -> Mosfet:
    """A MOSFET of one finger of the least length of the PDK's core devices,
    an NMOS or a PMOS, and `widths` times the least width that the PDK
    allows and Ledare's rows draw, with a contact in its source and drain."""
    core = pdk.device_class("core")
    least = core.descriptor.pmos if pmos else core.descriptor.nmos
    tech = Tech(pdk)
    rows = mos.dimensions(tech, least.min_length_nm)
    contacted = tech.snap_up(rows.contact + 2 * rows.diff_ends)
    width = max(least.min_finger_width_nm, contacted)
    make = core.pmos if pmos else core.nmos
    return make(w=widths * width, l=least.min_length_nm)


def _add(layout: Layout, shapes: Iterable[Shape]) -> None:
    """Writes `shapes` into `layout`'s cell, as the fixture draws them."""
    for shape in shapes:
        layout.cell.add(shape.layer, shape.rect, shape.net, shape.source)


def _wire(tech: Tech, net: str, layer: str, *points: tuple[int, int]) -> list[Shape]:
    """A wire of `net` on `layer` through `points`, each step horizontal or
    vertical, at the layer's least width, rounded up to an even number of
    grid steps so that it is centred on the points, reaching half its width
    past its ends: each step a rectangle that the drawing generated."""
    wide = -(-tech.width(layer) // (2 * tech.grid)) * 2 * tech.grid
    half = wide // 2
    return [
        Shape(
            layer,
            Rect(
                min(x0, x1) - half,
                min(y0, y1) - half,
                max(x0, x1) + half,
                max(y0, y1) + half,
            ),
            net,
            cell_pb2.Shape.GENERATED,
        )
        for (x0, y0), (x1, y1) in zip(points, points[1:])
    ]


def _via(
    tech: Tech,
    net: str,
    x: int,
    y: int,
    bottom: str,
    top: str,
    horizontal: dict[str, bool] | None = None,
    landed: tuple[str, ...] = (),
) -> list[Shape]:
    """A stack of single cuts at (x, y) from `bottom` up to `top`, with
    their pads, as the PDK's rules draw it (`primitives.via`): pads on the
    conductors in `landed` are on wires of the net, which hold their area;
    `horizontal` says, by conductor, whether a pad's long side runs along
    x."""
    return [
        Shape(s.layer, s.rect, s.net, cell_pb2.Shape.GENERATED)
        for s in primitives.via(tech, bottom, top, x, y, net, horizontal, landed)
    ]


def _strapped(
    layout: Layout, native: NativeRows, net: str, rows: str, tap: str
) -> Rect:
    """Straps each of the row `rows`' contacts of `net` on m1 to the rail of
    the tap row `tap`, from the contact's end that faces the rail, written
    into the layout's cell. Returns the rail."""
    width = layout.tech.width("m1")
    rail = native.pins[f"{tap}.rail"].rect
    for key, region in native.pins.items():
        if key.startswith(f"{rows}.{net}.sd."):
            x, end = region.rect.cx, region.rect
            y = end.y0 + width // 2 if rail.cy > end.cy else end.y1 - width // 2
            _add(layout, _wire(layout.tech, net, "m1", (x, y), (x, rail.cy)))
    return rail


def _pinned(layout: Layout, native: NativeRows, net: str, prefix: str) -> None:
    """Pins port `net` on m1 at each of the rows' terminals whose names
    start with `prefix` ("nmos.g."), a gate strap's or a contact's metal,
    written into the layout's cell."""
    for key, shape in native.pins.items():
        if key.startswith(prefix):
            layout.cell.pin(net, "m1", shape.rect)


def _over_tap_rows(
    block: Block, pdk: Pdk, diagram: str = "over_tap.stk"
) -> tuple[Layout, NativeRows]:
    """`block`'s NMOS, M1, a row over its substrate tap's, placed from the
    diagram `diagram` of the two rows alone, its source and drain, on b,
    strapped down to the tap's rail."""
    layout, native = diagrams.rows(block, diagram, pdk)
    _strapped(layout, native, "b", "nmos", "ground")
    return layout, native


def _gate_strap(layout: Layout, native: NativeRows) -> tuple[int, int]:
    """Draws the gate's strap of `layout`'s NMOS (`_over_tap_rows`) on m1,
    continued up beyond everything that the rows draw. Returns the point
    where that wire ends."""
    tech = layout.tech
    width = tech.width("m1")
    (gate,) = [shape for key, shape in native.pins.items() if key.startswith("nmos.g.")]
    x = gate.rect.cx
    # Beyond the rows' wells and implants, and so their metal too.
    y = tech.snap_up(native.bbox.y1 + tech.space("m1") + width)
    _add(layout, _wire(tech, "g", "m1", (x, gate.rect.y1 - width // 2), (x, y)))
    return x, y


def _second_gate(pdk: Pdk) -> tuple[Block, Cell, tuple[int, int], Rect]:
    """The antenna fixture's second gate, a module of its own, and its
    layout: an NMOS SECOND_GATE_WIDTHS times the least's width over its
    substrate tap, drawn as the first is (`_over_tap_rows`, `_gate_strap`),
    its strap's wire ending in a stack of vias up to its gate's pin, `g`,
    on m3, and its tap's rail the pin of its source, drain and body, `b`,
    leaving m1 and m3 open to the wires over it. With where the stack and
    the rail are."""
    netlist = Netlist()
    nmos = _least(pdk, widths=SECOND_GATE_WIDTHS)
    netlist.add("M1", nmos, d="b", g="g", s="b", b="b")
    block = netlist.build("antenna_gate", [inp("g"), ground("b")])
    layout, native = _over_tap_rows(block, pdk)
    layout.leave_open(
        "m1", "m3", why="the fixture's long wire and its join run over it"
    )
    rail = native.pins["ground.rail"].rect
    x, y = _gate_strap(layout, native)
    tech = layout.tech
    _add(layout, _via(tech, "g", x, y, "m1", "m3", landed=("m1",)))
    half = tech.snap_up(tech.width("m3") // 2)
    layout.cell.pin("g", "m3", Rect(x - half, y - half, x + half, y + half))
    layout.cell.pin("b", "m1", rail)
    return block, layout.finish(), (x, y), rail


def antenna(pdk: Pdk) -> Cell:
    """A least gate on a long m1 wire, joined to a wide gate only on m3,
    through stacked vias. Each is an NMOS over its substrate tap, its source
    and drain joined to the tap's rail on m1. The first, of the least size,
    has its gate strap on m1 continued up beyond everything that the rows
    draw, then ANTENNA_WIRE_NM to the right, to the gate's pin at its end.
    The second, SECOND_GATE_WIDTHS times as wide, in a cell of its own,
    `X1`, SECOND_GATE_NM to the left, has the same wire end in a stack of
    vias up to m3, which runs to a stack down to the first's long wire,
    JOIN_NM beyond its corner. So up to m2 the long wire is the first
    gate's alone, at 8.6 of m1's limit on sky130A, where over both gates it
    is about 0.7. A deck misses it that checks the node from the second gate
    alone, or the node whole, or that lets stacked vias join a plane to
    those above it, as Magic's `antennacheck` did, starting from the second
    gate, which it visits first as it visits a cell's subcells' devices
    before its own, until the former Magic antenna patch, retired in D10. The node
    reaches no diffusion, which a deck could credit as a diode."""
    return _antenna(pdk).cell


def repaired_antenna(pdk: Pdk, in_child: bool = False) -> Fixture:
    """The antenna fixture (`antenna`) with an N+ diode in the substrate,
    the PDK's "ndiode", REPAIR_DIODE_NM square, from b, its tap's net, to
    the long wire's net, g, beside the first gate, its cathode's wire up to
    the long wire and its tap's rail joined to the first gate's on m1:
    which the decks credit by its area, so that the long wire is within
    every PDK's limit. With `in_child`, the diode is in a cell of its own,
    `X2`, whose pins are its terminals. The diode's shapes are those that
    the PDK's device library draws (`passives.diode`), written into the
    cell, as no diagram draws a diode yet."""
    return _antenna(pdk, "child" if in_child else "cell")


# The repaired antenna fixture's diode: a side long enough that it credits
# the long wire within every PDK's limit for m1: on sky130A, by Table Ig's
# K of 400 a um^2 and its bonus of 2200, 3800 off the wire's EGAR of about
# 3350, against met1's 400; on gf180mcuD, by ANT.16's MF of 2, 8 um^2
# beside the least gate's 0.1, from a ratio of about 3230 to about 40,
# against ANT.2's 400.
REPAIR_DIODE_NM = 2_000


@generator(parameters=units_pb2.Length, ports=[inout("g"), ground("b")])
def repair_diode(p: units_pb2.Length, pdk: Pdk, netlist: Netlist) -> None:
    """An N+ diode `p` square from b to g, a cell of the repaired antenna
    fixture's own."""
    diode = pdk.diode_class("ndiode").diode(w=p, l=p)
    netlist.add("D1", diode, a="b", c="g")


def _repair_diode_cell(p: units_pb2.Length, pdk: Pdk) -> Cell:
    """The repaired antenna's diode in a cell of its own: `repair_diode`'s
    diode, its terminals its pins, leaving m1 to m3 open to the fixture's
    wires and vias over it."""
    block = repair_diode(p, pdk)
    (device,) = [d for d in block.module.netlist.devices if d.name == "D1"]
    cell = diagrams.devices(
        block.module.name,
        passives.diode(Tech(pdk), "D1", device.pdk_diode),
        pins={("D1", "a"): "b", ("D1", "c"): "g"},
        open_layers=OpenLayersStatement(
            _opened(pdk, {"m1", "m2", "m3"}),
            "the fixture's long wire, its join and its vias run over it",
        ),
    )
    return diagrams.connected(cell, block, pdk)


def _opened(pdk: Pdk, layers: set[str]) -> tuple[str, ...]:
    """`layers` and every layer that a fill mark keeps out with one of them,
    in the PDK's order, as a cell that leaves them open records them
    (`Layout.leave_open`): SKY130's waffle drop of m1 keeps li1's too."""
    opened = set(layers)
    marks = pdk.descriptor.verification.fill.marks
    while True:
        more = {k for m in marks if opened & set(m.keeps) for k in m.keeps}
        if more <= opened:
            break
        opened |= more
    ordered = [layer.name for layer in pdk.descriptor.layout.layers]
    return tuple(sorted(opened, key=ordered.index))


def _antenna(pdk: Pdk, repair: str = "") -> Fixture:
    second, cell, (xs, ys), second_rail = _second_gate(pdk)
    netlist = Netlist()
    netlist.add("M1", _least(pdk), d="b", g="g", s="b", b="b")
    netlist.add("X1", second, g="g", b="b")
    size = units.nm(REPAIR_DIODE_NM)
    if repair == "cell":
        diode = pdk.diode_class("ndiode").diode(w=size, l=size)
        netlist.add("D1", diode, a="b", c="g")
    elif repair == "child":
        netlist.add("X2", repair_diode(size, pdk), g="g", b="b")
    block = netlist.build("antenna", [inp("g")])
    # A diode in the cell is drawn on the cell finished, as `finish` holds
    # every device of its module to Layout's own drawing of it.
    drawing = Netlist()
    drawing.add("M1", _least(pdk), d="b", g="g", s="b", b="b")
    drawing.add("X1", second, g="g", b="b")
    if repair == "child":
        drawing.add("X2", repair_diode(size, pdk), g="g", b="b")
    layout, native = _over_tap_rows(drawing.build("antenna", [inp("g")]), pdk)
    rail = native.pins["ground.rail"].rect
    x, y = _gate_strap(layout, native)
    tech = layout.tech
    diode: list[Shape] = []
    if repair:
        diode = _repaired(layout, block, y, rail)
    end = x + ANTENNA_WIRE_NM
    _add(layout, _wire(tech, "g", "m1", (x, y), (end, y)))
    half = tech.snap_up(tech.width("m1") // 2)
    layout.cell.pin("g", "m1", Rect(end - half, y - half, end + half, y + half))
    layout.cell.place("X1", cell).move(-SECOND_GATE_NM, 0)
    xs -= SECOND_GATE_NM
    # The rails, whose rows' taps are level, joined on m1.
    if (second_rail.y0, second_rail.y1) != (rail.y0, rail.y1):
        raise ValueError(f"{pdk.name}: the antenna fixture's taps aren't level")
    joined = Rect(second_rail.x1 - SECOND_GATE_NM, rail.y0, rail.x0, rail.y1)
    layout.cell.add("m1", joined, "b", cell_pb2.Shape.BLOCK)
    _add(layout, _wire(tech, "g", "m3", (xs, ys), (xs, y), (x + JOIN_NM, y)))
    _add(
        layout,
        _via(
            tech,
            "g",
            x + JOIN_NM,
            y,
            "m1",
            "m3",
            horizontal={"m1": True, "m3": True},
            landed=("m1", "m3"),
        ),
    )
    finished = layout.finish()
    if diode:
        finished = diagrams.with_shapes(
            finished, pdk.name, diode, name=block.module.name
        )
        # Checked as `finish` checked the rest, with the diode.
        diagrams.connected(finished, block, pdk)
    return Fixture(finished, block.package)


def _repaired(layout: Layout, block: Block, y: int, rail: Rect) -> list[Shape]:
    """Draws the repaired antenna fixture's diode, `D1` of the cell or the
    cell of `X2`, to the right of what the cell draws so far, the first
    gate and its strap, whose long wire is to be at `y`, beyond the space
    of every implant and diffusion: its tap's rail level with the gate's
    tap's `rail`, joined to it on m1, and its cathode's wire up to the long
    wire. The diode's shapes are the PDK's device library's
    (`passives.diode`): the child's cell, placed, or, for `D1` of `block`'s
    cell, the shapes that it returns, for the finished cell."""
    tech = layout.tech
    drawn = Rect.bounding(shape.rect for shape in layout.cell.shapes)
    margin = max(tech.space(layer) for layer in ("nplus", "pplus", "diff", "tap"))
    module = block.module
    diode: list[Shape] = []
    if any(i.name == "X2" for i in module.netlist.instances):
        cell = _repair_diode_cell(units.nm(REPAIR_DIODE_NM), layout.pdk)
        (b,) = [pin.rect for pin in cell.pins if pin.net == "b"]
        (g,) = [pin.rect for pin in cell.pins if pin.net == "g"]
        dy = tech.snap_down(rail.cy - b.cy)
        dx = tech.snap_up(drawn.x1 + margin) - cell.bbox.x0
        layout.cell.place("X2", cell).move(dx, dy)
        anode, cathode = b.moved(dx, dy), g.moved(dx, dy)
    else:
        (device,) = [d for d in module.netlist.devices if d.name == "D1"]
        drawing = passives.diode(tech, "D1", device.pdk_diode)
        (a,) = [t.shape.rect for t in drawing.terminals if t.name == "a"]
        (c,) = [t.shape.rect for t in drawing.terminals if t.name == "c"]
        dy = tech.snap_down(rail.cy - a.cy)
        left = tech.snap_up(drawn.x1 + max(margin, drawing.clearance))
        dx = left - drawing.bbox.x0
        moved = Transform(dx, dy)
        diode = [
            Shape(s.layer, s.rect, s.net, cell_pb2.Shape.GENERATED)
            for s in (shape.transformed(moved) for shape in drawing.shapes)
        ]
        anode, cathode = a.moved(dx, dy), c.moved(dx, dy)
    half = tech.snap_down(min(rail.height, anode.height) // 2)
    layout.cell.add(
        "m1",
        Rect(rail.x1, rail.cy - half, anode.x0, rail.cy + half),
        "b",
        cell_pb2.Shape.BLOCK,
    )
    column = tech.snap_down(cathode.cx)
    _add(
        layout,
        _wire(tech, "g", "m1", (column, tech.snap_down(cathode.cy)), (column, y)),
    )
    return diode


# How far the tap distance's fixture puts its NMOS's furthest point from its
# tap, around the well, as a share of the least distance that any step of
# the PDK's rules allows its core devices: on gf180mcuD 15 um, so about
# 17.5 um, within DF.13 and DF.14's 20 um, which only LU.3's 15 um, by the
# well beside it, holds it to; on sky130A 6 um, so about 7 um.
TAP_REACH = 1.17

# The tap distance's well: its space to the NMOS's diffusion, under the 1 um
# below which LU.3 allows 15 um, and to the tap's.
TAP_WELL_SPACE_NM = 600
TAP_WELL_TO_TAP_NM = 1000


def tap_distance(pdk: Pdk) -> Fixture:
    """An NMOS beyond the tap distance, beside an n-well: the least gate's
    row over its substrate tap's, a few microns apart, as the rows place it
    within their reach, and then an n-well between them, under the 1 um from
    the NMOS's diffusion below which GF180MCU's LU.3 allows 15 um, reaching
    out past both rows' ends so far that the path from the NMOS's furthest
    point to the tap's contacts around it is TAP_REACH of the least distance
    that the PDK's rules allow. A well that a later shape adds, which the
    rows never saw, so that only the check of the finished cell can find
    it. Its source and drain are strapped down to the tap's rail across the
    well, and its gate is its port. The rows are placed from their diagram
    (testdata/over_tap_apart.stk), 3 um apart."""
    netlist = Netlist()
    netlist.add("M1", _least(pdk), d="b", g="g", s="b", b="b")
    block = netlist.build("tap_distance", [inp("g")])
    layout, native = _over_tap_rows(block, pdk, "over_tap_apart.stk")
    _pinned(layout, native, "g", "nmos.g.")
    tech = Tech(pdk)
    nmos, ground = native.rows
    bottom = tech.snap_up(ground.active.y1 + TAP_WELL_TO_TAP_NM)
    top = tech.snap_down(nmos.active.y0 - TAP_WELL_SPACE_NM)
    # The path from the middle of the top of the NMOS's diffusion, its
    # furthest point, to the well's corner `out` beyond the rows' left end,
    # down its side, and to the tap's leftmost contact, the nearest: what the
    # check finds, to within a few percent, as the path that it takes may
    # leave by either corner.
    target = tech.tap_distance("core", lambda _: 0) * TAP_REACH
    contacts = [
        shape.rect
        for shape in native.shapes
        if shape.layer == "contact" and ground.active.contains(shape.rect)
    ]
    nearest = min(contacts, key=lambda rect: rect.x0)
    end = min(nmos.active.x0, ground.active.x0)
    out = 0
    while (
        math.hypot(nmos.active.cx - (end - out), nmos.active.y1 - top)
        + (top - bottom)
        + math.hypot(nearest.cx - (end - out), bottom - nearest.cy)
        < target
    ):
        out += tech.grid
    left = end - out
    right = max(nmos.active.x1, ground.active.x1) + out
    layout.cell.add("nwell", Rect(left, bottom, right, top), "", cell_pb2.Shape.BLOCK)
    return Fixture(layout.finish(), block.package)


def well_bias(pdk: Pdk) -> Fixture:
    """Each body on a net of a port of another role than its rule asks for:
    the least PMOS in an n-well of its own, on its source and drain, `w`, a
    signal port, as a source-tied pair's is; the least NMOS over the
    substrate on the supply port, `vdd`; a P+ diode in an n-well, its
    cathode the well, on a bias port, `vb`, its anode on `da`; and an N+
    diode, its anode the substrate, so on `vdd` too, its cathode on `dc`.
    Each row's tap ties its body to its source and drain, strapped on m1 to
    the tap's rail, the port's pin; each gate is a port of its own, its pin
    on its strap. The diodes stand to the right of the rows, the N+ diode's
    tap's rail level with the substrate's and joined to it on m1, each of
    their other terminals a port's pin."""
    netlist = Netlist()
    netlist.add("M1", _least(pdk, pmos=True), d="w", g="gp", s="w", b="w")
    netlist.add("M2", _least(pdk), d="vdd", g="gn", s="vdd", b="vdd")
    least = {
        name: pdk.diode_class(name).diode(
            w=pdk.diode_class(name).descriptor.min_width_nm,
            l=pdk.diode_class(name).descriptor.min_length_nm,
        )
        for name in ("pdiode", "ndiode")
    }
    netlist.add("D1", least["pdiode"], a="da", c="vb")
    netlist.add("D2", least["ndiode"], a="vdd", c="dc")
    block = netlist.build(
        "well_bias",
        [
            inp("gp"),
            inp("gn"),
            inp("w"),
            inp("da"),
            inp("dc"),
            bias("vb"),
            supply("vdd"),
        ],
    )
    layout = Layout(block, pdk)
    native = layout.place_rows(
        tap("w", name="well"),
        row("M1", name="pmos", sd="up"),
        row("M2", name="nmos", sd="down"),
        tap("vdd", name="substrate"),
    )
    tech = Tech(pdk)
    width = tech.width("m1")
    for net, rows, tap_row in (("w", "pmos", "well"), ("vdd", "nmos", "substrate")):
        rail = native.pins[f"{tap_row}.rail"].rect
        layout.pin(net, "m1", rail)
        for key, region in native.pins.items():
            if key.startswith(f"{rows}.{net}.sd."):
                x, end = region.rect.cx, region.rect
                y = end.y0 + width // 2 if rail.cy > end.cy else end.y1 - width // 2
                layout.wire(net, "m1", (x, y), (x, rail.cy))
    for gate, rows in (("gp", "pmos"), ("gn", "nmos")):
        (strap,) = [
            s for k, s in native.pins.items() if k.startswith(f"{rows}.{gate}.")
        ]
        layout.pin(gate, "m1", strap.rect)
    # Beyond the rows' wells, and each diode beyond the other's.
    apart = 2 * tech.space("nwell")
    substrate = native.pins["substrate.rail"].rect
    n_plus = layout.diode("D2")
    n_plus.move(0, tech.snap_down(substrate.cy - n_plus.terminal("D2", "a").rect.cy))
    n_plus.move(tech.snap_up(native.bbox.x1 + apart) - n_plus.bbox.x0, 0)
    rail = n_plus.terminal("D2", "a").rect
    half = tech.snap_down(min(rail.height, substrate.height) // 2)
    layout.add(
        "m1",
        Rect(substrate.x1, substrate.cy - half, rail.x0, substrate.cy + half),
        "vdd",
    )
    cathode = n_plus.terminal("D2", "c")
    layout.pin("dc", cathode.layer, cathode.rect)
    p_plus = layout.diode("D1")
    p_plus.move(tech.snap_up(n_plus.bbox.x1 + apart) - p_plus.bbox.x0, 0)
    p_plus.move(0, n_plus.bbox.y0 - p_plus.bbox.y0)
    for terminal, net in (("a", "da"), ("c", "vb")):
        shape = p_plus.terminal("D1", terminal)
        layout.pin(net, shape.layer, shape.rect)
    return Fixture(layout.finish(), block.package)


# The tap contacts' NMOS, in least widths and least lengths: so wide and so
# long that the contacts of the tap beside it, which runs as far as its row,
# are about 1 % of its channel's area, a third of GF180MCU's 3 %.
TAP_CONTACT_WIDTHS = 30
TAP_CONTACT_LENGTHS = 30


def tap_contacts(pdk: Pdk) -> Fixture:
    """A channel far larger than its tap's contacts: an NMOS of one finger,
    TAP_CONTACT_WIDTHS least widths wide and TAP_CONTACT_LENGTHS least
    lengths long, over its substrate tap, which runs as far as its row, as
    the rows draw it, its source and drain strapped down to the tap's rail
    and its gate its port. A tap's contacts are a row of cuts along it, a
    few for each micron of the row, where the channel's area grows with its
    width too. Drawn at `fixture_pdk`'s tap distance, as sky130A's 6 um
    refuses the NMOS's width and the tap distance isn't its subject
    (decisions/rows.md, "A fixture of Ledare's whose subject isn't the tap
    distance draws sky130A at Magic's 15 um, ..."); sky130A answers the
    hazard unchecked."""
    pdk = fixture_pdk(pdk.name)
    least = _least(pdk)
    nmos = pdk.device_class("core").nmos(
        w=TAP_CONTACT_WIDTHS * least.finger_width_nm,
        l=TAP_CONTACT_LENGTHS * least.length_nm,
    )
    return _over_tap(pdk, nmos, "tap_contacts")


def _over_tap(pdk: Pdk, nmos: Mosfet, name: str) -> Fixture:
    """`nmos`, M1, over its substrate tap, which runs as far as its row, as
    the rows draw it, placed from their diagram (testdata/over_tap.stk),
    its source and drain strapped down to the tap's rail and its gate its
    port, its pin on its strap; a module named `name`."""
    layout, _ = _over_tap_drawn(pdk, nmos, name)
    return Fixture(layout.finish(), layout.schematic.package)


def _over_tap_drawn(pdk: Pdk, nmos: Mosfet, name: str) -> tuple[Layout, NativeRows]:
    """`_over_tap`'s layout, unfinished, and its rows, for a fixture that
    draws more."""
    netlist = Netlist()
    netlist.add("M1", nmos, d="b", g="g", s="b", b="b")
    block = netlist.build(name, [inp("g")])
    layout, native = _over_tap_rows(block, pdk)
    _pinned(layout, native, "g", "nmos.g.")
    return layout, native


def device_sizes(pdk: Pdk) -> Fixture:
    """A transistor whose sizes its class doesn't allow: the least NMOS of
    the PDK's core devices (`_least`), but one grid step longer than the
    longest that its cell's models' bins hold, over its substrate tap, as
    the tap contacts' NMOS is drawn, at `fixture_pdk`'s tap distance, as
    their fixture's is."""
    least = _least(pdk)
    (bins,) = [c for c in model_bins.load(pdk.name).cells if c.cell == least.cell]
    longest = max(b.max_length_nm for b in bins.bins)
    longer = longest - longest % pdk.grid_nm + pdk.grid_nm
    pdk = fixture_pdk(pdk.name)
    nmos = pdk.device_class("core").nmos(w=least.finger_width_nm, l=longer)
    return _over_tap(pdk, nmos, "device_sizes")


# The MOS capacitors' NMOS: MOS_CAPACITOR_FINGERS fingers, each
# MOS_CAPACITOR_WIDTH_NM wide, narrow enough that the tap beside its row
# reaches it, and MOS_CAPACITOR_LENGTH_NM long, 12000 um^2 together, 1.2
# times Ledare's estimate of the figure on both PDKs.
MOS_CAPACITOR_FINGERS = 24
MOS_CAPACITOR_WIDTH_NM = 10_000
MOS_CAPACITOR_LENGTH_NM = 50_000


def mos_capacitors(pdk: Pdk) -> Fixture:
    """A MOSFET wired as a capacitor whose gate area is over the figure: an
    NMOS of MOS_CAPACITOR_FINGERS fingers, its source, drain and body on
    one net and its gate its port, over its substrate tap, as the tap
    contacts' fixture draws its NMOS, at `fixture_pdk`'s tap distance too,
    as the tap distance isn't its subject. Neither PDK gives a figure:
    Ledare's estimate holds it on both."""
    pdk = fixture_pdk(pdk.name)
    nmos = pdk.device_class("core").nmos(
        w=MOS_CAPACITOR_FINGERS * MOS_CAPACITOR_WIDTH_NM,
        l=MOS_CAPACITOR_LENGTH_NM,
        fingers=MOS_CAPACITOR_FINGERS,
    )
    return _over_tap(pdk, nmos, "mos_capacitors")


# The speed-critical fanout's devices, one more than GF180MCU's 10: as many
# as its diagram's row names (testdata/fanout.stk).
FANOUT_DEVICES = 11


def speed_critical_fanout(pdk: Pdk) -> Fixture:
    """A speed-critical net that drives one device's gate more than the
    figure: FANOUT_DEVICES of the least NMOS (`_least`) in series in one
    row over their substrate tap, placed from their diagram
    (testdata/fanout.stk), as a NAND gate's are, so that no two are in
    parallel, whose fingers the checks couldn't tell apart, the stack's
    ends and the bodies on one net, strapped down to the tap's rail, and
    their gates on the port `g`, which the module states speed-critical,
    joined on m1 across the gate heads, the port's pin. gf180mcuD gives the
    figure, 10; sky130A gives none, and Ledare's estimate of it, GF180MCU's,
    holds it there. Drawn at `fixture_pdk`'s tap distance, as the tap
    distance isn't its subject."""
    pdk = fixture_pdk(pdk.name)
    names = [f"M{k}" for k in range(1, FANOUT_DEVICES + 1)]
    nets = ["b", *(f"n{k}" for k in range(1, FANOUT_DEVICES)), "b"]
    netlist = Netlist()
    for k, name in enumerate(names):
        netlist.add(name, _least(pdk), d=nets[k + 1], g="g", s=nets[k], b="b")
    netlist.add_intents(SpeedCritical("g"))
    block = netlist.build("speed_critical_fanout", [inp("g")])
    layout, native = diagrams.rows(block, "fanout.stk", pdk)
    _strapped(layout, native, "b", "nmos", "ground")
    gates = sorted(
        (s.rect for k, s in native.pins.items() if k.startswith("nmos.g.")),
        key=lambda rect: rect.cx,
    )
    if len(gates) > 1:
        y = gates[0].cy
        _add(layout, _wire(layout.tech, "g", "m1", (gates[0].cx, y), (gates[-1].cx, y)))
    layout.cell.pin("g", "m1", gates[0])
    return Fixture(layout.finish(), block.package)


# How far the contact coverage's fixture runs a source on beyond its
# contacts, and a stub of the lowest conductor beyond its tap's cuts: well
# beyond SKY130's 5.7 um of licon.12, and, in the conductor's least widths,
# twice its li.2's 10.
UNCONTACTED_NM = 10_000
STUB_WIDTHS = 20


def contact_coverage(pdk: Pdk) -> Fixture:
    """A source and a conductor that no contact reaches: the least NMOS
    over its substrate tap, as the tap contacts' fixture draws it, its
    source's diffusion run on UNCONTACTED_NM beyond its end, along its gate,
    at its least width, where the rows draw no contact, and a stub of the
    lowest conductor, the
    one that the diffusion's contacts land on, STUB_WIDTHS of its least
    widths long, from its tap's strip on past the tap's end, which no cut
    reaches. Both are of the tap's net, so that nothing floats."""
    layout, native = _over_tap_drawn(pdk, _least(pdk), "contact_coverage")
    tech = Tech(pdk)
    rail = native.pins["ground.rail"].rect
    # The rows draw gates along y: the source's diffusion, the leftmost
    # shape of it, run on above the row at its least width, along its outer
    # edge, clear of the gate's contact above the channel.
    source = min(
        (s.rect for s in layout.cell.shapes if s.layer == "diff" and s.net == "b"),
        key=lambda r: (r.x0, r.y0),
    )
    run_on = Rect(
        source.x0,
        source.y1,
        source.x0 + tech.width("diff"),
        source.y1 + UNCONTACTED_NM,
    )
    layout.cell.add("diff", run_on, "b", cell_pb2.Shape.BLOCK)
    lowest = tech.cut("contact").above
    stub = tech.width(lowest)
    strip = [
        s.rect
        for s in layout.cell.shapes
        if s.layer == lowest and s.net == "b" and s.rect.overlaps(rail)
    ]
    end = max(strip, key=lambda r: r.x1)
    y = end.cy
    _add(
        layout,
        _wire(tech, "b", lowest, (end.x1 - stub, y), (end.x1 + STUB_WIDTHS * stub, y)),
    )
    return Fixture(layout.finish(), layout.schematic.package)


# How long the redundant cuts' fixture draws its pad of m1 and m2, beyond
# the one cut that joins them and its ends' enclosures, in pitches of that
# cut: room for as many more, which the check holds the one cut to as it
# would without it.
PAD_PITCHES = 3


def redundant_cuts(pdk: Pdk) -> Fixture:
    """Connections by one cut: the least NMOS over its substrate tap, as
    the tap contacts' fixture draws it, whose source and drain each join
    their straps' m1 by one cut (a contact on gf180mcuD, an mcon on
    sky130A), and its tap's rail run on beyond the tap's end on m1 as a
    pad, under a pad of m2 as long, the two joined by one cut at the far
    end, the pads as tall as the rail, which holds a via's pad either way,
    and as long as the cut, its ends' enclosures and PAD_PITCHES of its
    pitches, room for more. All of the tap's net, so that nothing
    floats."""
    layout, native = _over_tap_drawn(pdk, _least(pdk), "redundant_cuts")
    tech = Tech(pdk)
    rail = native.pins["ground.rail"].rect
    via = tech.cut_between("m1", "m2")
    ends = max(tech.enclosure(layer, via.name).ends for layer in ("m1", "m2"))
    size, pitch = via.size_nm, via.size_nm + via.space_nm
    end = tech.snap_up(rail.x1 + 2 * ends + size + PAD_PITCHES * pitch)
    pad = Rect(rail.x1, rail.y0, end, rail.y1)
    layout.cell.add("m1", pad, "b", cell_pb2.Shape.BLOCK)
    layout.cell.add("m2", pad, "b", cell_pb2.Shape.BLOCK)
    x = end - ends - size
    y = tech.snap_down(rail.cy - size // 2)
    layout.cell.add(via.name, Rect(x, y, x + size, y + size), "b", cell_pb2.Shape.BLOCK)
    return Fixture(layout.finish(), layout.schematic.package)


def matched_sizes(pdk: Pdk) -> Fixture:
    """A matched group from moderate up of devices shorter than twice the
    least, which the matching test's non-minimum size finds where the PDK
    states GF180MCU's MP.9 (`MatchingFigures.sizes`): two of the least NMOS
    (`_least`), each a row of its own either side of the substrate's tap,
    placed from their diagram (testdata/matched_sizes.stk), a moderate
    group, their sources strapped to the tap's rail, their drains and gates
    ports of their own."""
    netlist = Netlist()
    for name, n in (("M1", "1"), ("M2", "2")):
        netlist.add(name, _least(pdk), d=f"d{n}", g=f"g{n}", s="b", b="b")
    netlist.add_intents(*moderate_match(("M1", "M2")))
    block = netlist.build("matched_sizes", [inp("g1"), inp("g2"), out("d1"), out("d2")])
    layout, native = diagrams.rows(block, "matched_sizes.stk", pdk)
    for rows, n in (("first", "1"), ("second", "2")):
        _strapped(layout, native, "b", rows, "ground")
        for net in (f"d{n}", f"g{n}"):
            _pinned(layout, native, net, f"{rows}.{net}.")
    return Fixture(layout.finish(), block.package)


def _unheld(pdk: Pdk) -> Pdk:
    """A copy of `pdk` whose descriptor answers the matched cuts as
    unchecked, so that the rows draw a matched transistor's cuts as any
    other's: a PDK of the same name."""
    descriptor = pdk_pb2.Pdk()
    descriptor.CopyFrom(pdk.descriptor)
    descriptor.signoff.matched_cuts.Clear()
    descriptor.signoff.matched_cuts.unchecked.reason = "drawn as any other's"
    return Pdk(descriptor)


def matched_cuts(pdk: Pdk, matched: bool = True) -> Fixture:
    """A pair of the least NMOS (`_least`) in one row over their substrate
    tap, M1 and M2, placed from their diagram (testdata/matched_pair.stk),
    moderately matched where `matched`, their sources and the tap's rail on
    one net, their drains and gates ports; drawn as a PDK that holds no
    figure for a matched transistor's cuts draws them, so that the metal
    over their cuts is the descriptor's own enclosure, 5 nm on gf180mcuD's
    narrowest side, at a gate head's lower contact, and none of li past an
    mcon on sky130A, ct.4's 0. Both PDKs draw it at `fixture_pdk`'s tap
    distance, as the tap distance isn't its subject."""
    drawn = _unheld(fixture_pdk(pdk.name))
    netlist = Netlist()
    netlist.add("M1", _least(drawn), d="d1", g="g1", s="b", b="b")
    netlist.add("M2", _least(drawn), d="d2", g="g2", s="b", b="b")
    if matched:
        netlist.add_intents(*moderate_match(("M1", "M2")))
    block = netlist.build(
        "matched_cuts" if matched else "unmatched_cuts",
        [inp("g1"), inp("g2"), out("d1"), out("d2")],
    )
    layout, native = _over_tap_rows(block, drawn, "matched_pair.stk")
    for key, shape in native.pins.items():
        net = key.split(".")[1]
        if net in ("d1", "d2", "g1", "g2"):
            layout.cell.pin(net, "m1", shape.rect)
    return Fixture(layout.finish(), block.package)


# How long the routing over resistors' resistors are, and how far its wire
# runs past R's strip.
ROUTED_RESISTOR_NM = 10_000
ROUTED_WIRE_NM = 2_000


def routing_over_resistors(pdk: Pdk) -> Fixture:
    """Two resistors of the descriptor's poly_high class side by side over
    their substrate tap, as the PDK's device library draws them
    (`passives.resistors`): R, from a to b, under another net's wire, and
    R2, from x to c, whose column of x on m3 over its own strip, a stack of
    vias of two cuts up to it from its terminal, feeds that wire, an m3 run
    across the
    middle of R's strip; a, b, c and the tap's net each a port, its pin on
    its terminal, and x's pin its column. Shapes alone, written into a cell,
    as no diagram runs a wire over a passive row."""
    netlist = Netlist()
    resistor = pdk.resistor_class("poly_high").resistor(l=ROUTED_RESISTOR_NM)
    netlist.add("R", resistor, a="a", b="b", body="vss")
    netlist.add("R2", resistor, a="x", b="c", body="vss")
    block = netlist.build(
        "routing_over_resistors",
        [inp("a"), out("b"), inp("x"), out("c"), ground("vss")],
    )
    tech = Tech(pdk)
    devices = {d.name: d.pdk_resistor for d in block.module.netlist.devices}
    drawing = passives.matched_heads(
        tech, passives.resistors(tech, [(n, devices[n]) for n in ("R", "R2")])
    )
    pins = {("R", "a"): "a", ("R", "b"): "b", ("R2", "b"): "c", ("R", "body"): "vss"}
    resistors = diagrams.devices(block.module.name, drawing, pins=pins)

    def terminal(device: str, name: str) -> Shape:
        (found,) = {
            t.shape for t in drawing.terminals if (t.device, t.name) == (device, name)
        }
        return found

    top, bottom = terminal("R", "a").rect, terminal("R", "b").rect
    feed = terminal("R2", "a")
    # Two cuts a via, along the strip, up to the column at the terminal's
    # middle, as wide as the pads of vias along it.
    x = feed.rect.cx
    stack = [
        Shape(s.layer, s.rect, s.net, cell_pb2.Shape.GENERATED)
        for s in primitives.via(
            tech,
            feed.layer,
            "m3",
            x,
            tech.snap_down(feed.rect.cy),
            "x",
            regions=primitives.row_regions(tech, feed.layer, "m3", 2, "y"),
        )
    ]
    wide = tech.width("m3")
    for cut in tech.rules.cuts:
        if cut.above == "m3" or "m3" in cut.below:
            pad = primitives.via_pad(tech, "m3", cut.name, horizontal=False)
            wide = max(wide, pad.width)
    wide = -(-wide // (2 * tech.grid)) * 2 * tech.grid
    box = Rect.bounding([resistors.bbox, *(s.rect for s in stack)])
    column = Rect(x - wide // 2, box.y0, x - wide // 2 + wide, box.y1)
    y = tech.snap_down((top.y0 + bottom.y1) // 2)
    added = [
        *stack,
        Shape("m3", column, "x", cell_pb2.Shape.GENERATED),
        *_wire(tech, "x", "m3", (top.x0 - ROUTED_WIRE_NM, y), (x, y)),
    ]
    pin = Shape("m3", column, "x")
    cell = diagrams.with_shapes(resistors, pdk.name, added, [pin])
    return Fixture(diagrams.connected(cell, block, pdk), block.package)


# The fixture of each hazard that has one, by its field of `Signoff`.
FIXTURES: Mapping[str, Callable[[Pdk], Fixture]] = {
    "antenna": _antenna,
    "tap_distance": tap_distance,
    "well_bias": well_bias,
    "tap_contacts": tap_contacts,
    "contact_coverage": contact_coverage,
    "redundant_cuts": redundant_cuts,
    "matched_cuts": matched_cuts,
    "device_sizes": device_sizes,
    "mos_capacitor_area": mos_capacitors,
    "speed_critical_fanout": speed_critical_fanout,
    "routing_over_resistors": routing_over_resistors,
}


@dataclass(frozen=True)
class VoltageFixture:
    """The voltage check's fixture on a PDK (`voltage_fixture`): a block of
    devices, the DC states of their terminals' voltages and the periods of
    their activities, as the electromigration check's pool gives them, and
    the use's highest supply."""

    block: Block
    states: Mapping[At, Voltages]
    periods: Mapping[At, VoltageWaveforms]
    supply_v: float


# How far beyond a figure the voltage fixture puts its quantity: a tenth of
# it and 10 mV more, so that a figure of 0 is exceeded too.
_BEYOND = 1.1
_BEYOND_V = 0.01

# The times of the fixture's activities' periods, in seconds: a quantity
# beyond its figure at the middle one alone, as an excursion is.
_TIMES = np.array([0.0, 1e-9, 2e-9])


def _beyond(
    device: circuit_pb2.Device, quantity: str, volts: float
) -> dict[str, float]:
    """`device`'s terminals' voltages that put `quantity` at `volts`, the
    others at 0."""
    kind = circuit_devices.which(device)
    match kind:
        case "pdk_diode":
            return {"a": volts, "c": 0.0}
        case "mosfet":
            pass
        case (
            "pdk_resistor"
            | "pdk_capacitor"
            | "ideal_resistor"
            | "ideal_capacitor"
            | "ideal_inductor"
            | "voltage_source"
            | "current_source"
            | "vcvs"
            | "vccs"
            | None
        ):
            return {"a": volts, "b": 0.0, "body": 0.0}
        case _:
            assert_never(kind)
    nmos = device.mosfet.polarity == circuit_pb2.NMOS
    raised = {
        "V_GS": "g",
        "V_GD": "g",
        "V_GB": "g",
        "V_DS": "d",
        "forward V_SB": "b" if nmos else "s",
        "forward V_DB": "b" if nmos else "d",
        "reverse V_SB": "s" if nmos else "b",
        "reverse V_DB": "d" if nmos else "b",
    }[quantity]
    terminals = {"d": 0.0, "g": 0.0, "s": 0.0, "b": 0.0}
    terminals[raised] = volts
    return terminals


def voltage_fixture(pdk: Pdk, held: pdk_pb2.VoltageFigures) -> VoltageFixture:
    """A device of the least size of each class of the PDK, an NMOS and a
    PMOS of each device class, a resistor, a capacitor and a diode of each
    of theirs; for each figure that the check holds a quantity of one of them
    to (`voltages.figures`), `held`, the descriptor's figures with what it
    leaves out filled from Ledare's estimates as the check's program fills
    them (ledare/pdk/check_estimates.py), a DC state that
    puts that quantity beyond it, `_BEYOND`, the other terminals at 0, and
    an activity's period that puts it beyond it at one time, within it
    before and after; and a supply beyond the least figure of the
    descriptor's that it bounds of any class, as the check holds the use's
    highest supply to the PDK's figures alone. Drawn from the figures, as
    the other fixtures from the PDK's rules, so that it serves every PDK
    whose descriptor answers the hazard by them, and Ledare's check finds
    each of them exceeded."""
    netlist = Netlist()
    for k, device_class in enumerate(pdk.descriptor.device_classes):
        cls = pdk.device_class(device_class.name)
        size = {"w": cls.min_width_nm, "l": cls.min_length_nm}
        netlist.add(
            f"MN{k}", cls.nmos(**size), d=f"dn{k}", g=f"gn{k}", s=f"sn{k}", b=f"bn{k}"
        )
        netlist.add(
            f"MP{k}", cls.pmos(**size), d=f"dp{k}", g=f"gp{k}", s=f"sp{k}", b=f"bp{k}"
        )
    for k, resistor_class in enumerate(pdk.descriptor.resistor_classes):
        resistor = pdk.resistor_class(resistor_class.name).resistor(
            l=resistor_class.min_length_nm
        )
        netlist.add(f"R{k}", resistor, a=f"ra{k}", b=f"rb{k}", body=f"rbody{k}")
    for k, capacitor_class in enumerate(pdk.descriptor.capacitor_classes):
        capacitor = pdk.capacitor_class(capacitor_class.name).capacitor(
            w=capacitor_class.min_width_nm, l=capacitor_class.min_length_nm
        )
        netlist.add(f"C{k}", capacitor, a=f"ca{k}", b=f"cb{k}")
    for k, diode_class in enumerate(pdk.descriptor.diode_classes):
        diode = pdk.diode_class(diode_class.name).diode(
            w=diode_class.min_width_nm, l=diode_class.min_length_nm
        )
        netlist.add(f"D{k}", diode, a=f"da{k}", c=f"dc{k}")
    # Every terminal on a port of its own, which a DC state may hold at any
    # voltage, so that no gate floats.
    block = fragment(netlist, "voltages", inp)
    devices = operating_point.flat_devices(block)
    limits = pdk.descriptor.signoff.voltages.limits
    rest = {name: _beyond(device, "V_GS", 0.0) for name, _, device in devices}
    states: dict[At, Voltages] = {}
    periods: dict[At, VoltageWaveforms] = {}
    for name, _, device in devices:
        for quantity, figure in voltages.figures(held, device).items():
            if figure.HasField("at_most"):
                volts = _BEYOND * value_in(figure.at_most, "V") + _BEYOND_V
                at = At(f"{name}: {quantity}", pdk.name)
                states[at] = {**rest, name: _beyond(device, quantity, volts)}
                periods[at] = VoltageWaveforms(
                    _TIMES,
                    {
                        other: {
                            terminal: np.array([0.0, v, 0.0])
                            for terminal, v in terminals.items()
                        }
                        for other, terminals in states[at].items()
                    },
                )
    bounded = [
        finding.limit_v
        for finding in voltages.supply_findings(limits, [d for _, _, d in devices], 0.0)
        if not finding.unchecked
    ]
    return VoltageFixture(
        block, states, periods, _BEYOND * max(bounded, default=0.0) + _BEYOND_V
    )


# How far beyond a resistor's figure the resistor fixture puts its current,
# beside `_BEYOND`, so that a figure of 0 is exceeded too: 10 uA per um.
_BEYOND_MA_PER_UM = 0.01


@dataclass(frozen=True)
class ResistorFixture:
    """The resistor current check's fixture on a PDK (`resistor_fixture`): a
    block of resistors, and the DC states of their terminals' currents, as
    the electromigration check's pool gives them."""

    block: Block
    states: Mapping[At, Currents]


def resistor_fixture(
    pdk: Pdk, limits: signoff_pb2.ResistorCurrentFigures, hazard: str
) -> ResistorFixture:
    """A resistor of the least length of each resistor class of the PDK,
    each on ports of its own, and for each that `limits`, the PDK's answer
    to `hazard`, give a figure of,
    a DC state that puts its current beyond it, `_BEYOND`, every other's at
    0. Drawn from the figures, as the other fixtures from the PDK's rules, so
    that it serves every PDK whose answer gives them, and Ledare's check
    finds each of them exceeded."""
    netlist = Netlist()
    for k, resistor_class in enumerate(pdk.descriptor.resistor_classes):
        resistor = pdk.resistor_class(resistor_class.name).resistor(
            l=resistor_class.min_length_nm
        )
        netlist.add(f"R{k}", resistor, a=f"ra{k}", b=f"rb{k}", body=f"rbody{k}")
    block = fragment(netlist, "resistor_currents", inp)
    devices = resistor_currents.resistors(operating_point.flat_devices(block))
    rest = {flat: {"a": 0.0, "b": 0.0, "body": 0.0} for flat, _, _ in devices}
    states: dict[At, Currents] = {}
    for flat, item, device in devices:
        held = resistor_currents.figure(
            limits, device.pdk_resistor.device_class, hazard
        )
        if held.WhichOneof("figure") != "at_most":
            continue
        width = resistor_currents.width_um(device.pdk_resistor)
        ma_per_um = _BEYOND * value_in(held.at_most, "mA/um") + _BEYOND_MA_PER_UM
        amperes = ma_per_um * width * 1e-3
        states[At(item, pdk.name)] = {
            **rest,
            flat: {"a": amperes, "b": -amperes, "body": 0.0},
        }
    return ResistorFixture(block, states)


@dataclass(frozen=True)
class HighVoltageWellFixture:
    """The high-voltage wells' check's fixture on a PDK
    (`high_voltage_well`): a drawn cell and its circuit, and the DC state of
    the voltage of the net that its well is on."""

    cell: Cell
    package: circuit_pb2.Package
    states: Mapping[At, Mapping[str, float]]


def high_voltage_well(
    pdk: Pdk, rule: high_voltage_well_rule_pb2.HighVoltageWellRule
) -> HighVoltageWellFixture:
    """A PMOS of the least size of the PDK's core devices over its well's
    tap, its source, drain and body `w`, which the tap ties the well to,
    joined to the tap's rail on m1, and its gate the module's one port, `g`,
    drawn with the rows from the PDK's rules and without the marker
    (`high_voltage_well_layout`); and a DC state that puts `w` beyond
    `rule`'s voltage, `_BEYOND`, so that Ledare's check finds the well
    uncovered above it."""
    layout = high_voltage_well_layout(pdk)
    cell = layout.finish()
    volts = _BEYOND * value_in(rule.above, "V") + _BEYOND_V
    return HighVoltageWellFixture(
        cell,
        layout.schematic.package,
        {At("w above its rule", pdk.name): {"w": volts}},
    )


def high_voltage_well_layout(pdk: Pdk) -> Layout:
    """The high-voltage wells' fixture's layout, unfinished: its PMOS's row
    over its well's tap, placed from their diagram
    (testdata/well_over_tap.stk), its source and drain strapped to the tap's
    rail on m1, and its gate's pin on its strap, for a test that adds to it
    before it finishes it."""
    core = pdk.device_class("core")
    netlist = Netlist()
    pmos = core.pmos(w=core.min_width_nm, l=core.min_length_nm)
    netlist.add("MP", pmos, d="w", g="g", s="w", b="w")
    block = netlist.build("high_voltage_well", [inp("g")])
    layout, native = diagrams.rows(block, "well_over_tap.stk", pdk)
    _strapped(layout, native, "w", "pmos", "well")
    tech = Tech(pdk)
    width = tech.width("m1")
    (gate,) = [shape for key, shape in native.pins.items() if key.startswith("pmos.g.")]
    half = tech.snap_up(width // 2)
    x, y = gate.rect.cx, gate.rect.y1 - width // 2
    layout.cell.pin("g", "m1", Rect(x - half, y - half, x + half, y + half))
    return layout


# The electromigration fixture's current from vdd to vss: 20 mA, far beyond
# the limits of the wires and cuts that it crosses on either PDK, the
# coolest column's among them: gf180mcuD's 2.09 mA per um of m1 at 85 C, of
# rails a few microns wide at most, and 0.58 mA a contact, of which its
# MOSFETs have a few each.
THROUGH_A = 20e-3


@dataclass(frozen=True)
class ElectromigrationFixture:
    """The electromigration check's fixture on a PDK
    (`electromigration_fixture`): an inverter's cell, its circuit, and a DC
    state of its devices' currents, as the check's pool gives them."""

    cell: Cell
    package: circuit_pb2.Package
    states: Mapping[At, Currents]


def electromigration_fixture(pdk: Pdk) -> ElectromigrationFixture:
    """The electromigration check's inverter of Ledare's own
    (ledare/signoff/electromigration/testing.py), 2 um wide, drawn on
    `pdk` from its rules, as the other fixtures are, and a DC state that
    puts `THROUGH_A` from vdd through both MOSFETs to vss, so that at each
    column of the limits, the PDK's and Ledare's estimates', Ledare's check
    finds a wire or a cut over its limit, and each layer whose figure an
    estimate gives there, as a contact's, as the conformance test holds
    it."""
    drawn = inverter_layout.draw(units.um(2), pdk)
    return ElectromigrationFixture(
        drawn.cell,
        drawn.schematic.package,
        {At("on", pdk.name): through_inverter(THROUGH_A)},
    )


# What the poly checks' fixture puts through its run of poly, in amperes:
# far over every figure per um of a least width that a PDK gives.
THROUGH_POLY_A = 2e-3


@dataclass(frozen=True)
class PolyFixture:
    """The poly checks' fixture on a PDK (`poly_fixture`): a cell of net a
    alone, and a DC state of what enters its diffusion, as `Inlets` gives
    it."""

    cell: Cell
    states: Mapping[At, Entering]


def poly_fixture(pdk: Pdk) -> PolyFixture:
    """A run of net a's poly at the poly layer's least width, 40 times as
    long, with a contact up to m1 at each end: the left one's m1 joined to
    a contacted diffusion, where `THROUGH_POLY_A` enters at a DC state, and
    the right one's m1 a pin, so that the run carries it all, drawn on
    `pdk` from its rules."""
    tech = Tech(pdk)
    cell = Cell("poly_run")
    width = tech.layer("poly").min_width_nm
    length = 40 * width
    pads: list[Rect] = []
    for x in (0, length):
        stack = primitives.via(tech, "poly", "m1", x, 0, "a")
        cut = next(s for s in stack if tech.is_cut(s.layer))
        cell.add("poly", primitives.enclose(tech, "poly", [cut]), "a")
        for shape in stack:
            cell.add(shape.layer, shape.rect, shape.net)
        pads.append(next(s.rect for s in stack if s.layer == "m1"))
    cell.add("poly", Rect(0, -(width // 2), length, width - width // 2), "a")
    # The diffusion, left of the run, whose contact's m1 joins the left
    # end's.
    left = -10 * width
    stack = primitives.via(tech, "diff", "m1", left, 0, "a")
    cut = next(s for s in stack if tech.is_cut(s.layer))
    region = len(cell.shapes)
    diffusion = primitives.enclose(tech, "diff", [cut])
    cell.add("diff", diffusion, "a")
    cell.add("nplus", diffusion.grown(tech.enclosure("nplus", "diff").sides))
    for shape in stack:
        cell.add(shape.layer, shape.rect, shape.net)
    landing = next(s.rect for s in stack if s.layer == "m1")
    cell.add("m1", Rect.bounding([landing, pads[0]]), "a")
    cell.pin("a", "m1", pads[1])
    cell.freeze()
    amperes = THROUGH_POLY_A
    return PolyFixture(
        cell, {At("on", pdk.name): Entering({region: amperes}, {region: amperes})}
    )


@generator(
    parameters=units_pb2.Length,
    ports=[inp("a"), out("y"), supply("vdd"), ground("vss")],
)
def protected_inverter(p: units_pb2.Length, pdk: Pdk, netlist: Netlist) -> None:
    """The electromigration tests' inverter (testing.py's `inverter`), its
    input, the gates' net, protected by two diodes of their classes' least
    sides: an N+ diode in the substrate, D1, from vss, and a P+ diode in an
    n-well, D2, to vdd, each reverse-biased while the input stays within
    the supplies."""
    core = pdk.device_class("core")
    width, length = units.length_nm(p), core.min_length_nm
    netlist.add("MP", core.pmos(w=2 * width, l=length), d="y", g="a", s="vdd", b="vdd")
    netlist.add("MN", core.nmos(w=width, l=length), d="y", g="a", s="vss", b="vss")
    netlist.add("D1", _least_diode(pdk, "ndiode"), a="vss", c="a")
    netlist.add("D2", _least_diode(pdk, "pdiode"), a="a", c="vdd")


@generator(
    parameters=units_pb2.Length,
    ports=[inp("a"), out("y"), supply("vdd"), ground("vss")],
)
def protected_chain(p: units_pb2.Length, pdk: Pdk, netlist: Netlist) -> None:
    """Two protected inverters (`protected_inverter`), X1 driving X2
    through mid, so that the diodes are in its children."""
    netlist.add("X1", protected_inverter(p, pdk), a="a", y="mid", vdd="vdd", vss="vss")
    netlist.add("X2", protected_inverter(p, pdk), a="mid", y="y", vdd="vdd", vss="vss")


def _least_diode(pdk: Pdk, of: str) -> Part:
    """A diode of class `of`, at its class's least sides."""
    least = pdk.diode_class(of)
    return least.diode(
        w=least.descriptor.min_width_nm, l=least.descriptor.min_length_nm
    )


@generator(
    parameters=units_pb2.Length,
    ports=[inp("a"), supply("vdd"), ground("vss")],
)
def protected_input(p: units_pb2.Length, pdk: Pdk, netlist: Netlist) -> None:
    """An input's diodes alone, `protected_inverter`'s without its
    MOSFETs: D1, N+ in the substrate, from vss, and D2, P+ in an n-well, to
    vdd."""
    del p
    netlist.add("D1", _least_diode(pdk, "ndiode"), a="vss", c="a")
    netlist.add("D2", _least_diode(pdk, "pdiode"), a="a", c="vdd")


@generator(
    parameters=units_pb2.Length,
    ports=[inp("a"), out("y"), supply("vdd"), ground("vss")],
)
def protected_nmos(p: units_pb2.Length, pdk: Pdk, netlist: Netlist) -> None:
    """An NMOS `p` wide from y to vss, its gate a, which a P+ diode in an
    n-well, D1, protects to vdd: so that no PMOS has the diode's
    junction."""
    core = pdk.device_class("core")
    width = units.length_nm(p)
    netlist.add(
        "MN", core.nmos(w=width, l=core.min_length_nm), d="y", g="a", s="vss", b="vss"
    )
    netlist.add("D1", _least_diode(pdk, "pdiode"), a="a", c="vdd")
