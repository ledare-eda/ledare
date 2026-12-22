# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The contact coverage's fixtures (fixture_files.py): the inverter of
Ledare's layout tests drawn on both PDKs, shapes made up for the check, and
DMF.4's layouts of a transistor's contacts on gf180mcuD, each cell of
shapes made up with a circuit of no module.

- `inverter`: the inverter, each row beside the tap of its bulk; `placed`,
  it placed as X1 in a parent that joins its ports to in, mid, vdd and vss.
- `l_of_li`: the review's L of li, 8 squares along x, an mcon at its start,
  and 9 along y from its far end.
- `region_<contacts>_<width>`: a transistor's source and drain, each
  `width` nm along its gate, beside its channel, with their contacts drawn
  as DMF.4's layouts draw them (`_region`): "corner", "centre", "column" or
  "pinned".
- `columns`: every width from 0.36 um to 6 um, a grid step apart, a column
  of contacts each, centred, in one cell, each region far from the others,
  its source's and drain's nets named by its width, `s_<width>` and
  `d_<width>`.
"""

from __future__ import annotations

from ledare.circuit import circuit_pb2
from ledare.layout.cell import Cell, Shape
from ledare.layout.devices import primitives
from ledare.layout.geometry import Rect
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.schematic.intents import Mirrored, ParasiticSymmetry
from ledare.schematic.schematic import (
    Block,
    Netlist,
    ground,
    inout,
    inp,
    out,
    supply,
)
from ledare.signoff import finish_placed, fixture_files, placed_rows
from ledare.signoff.fixture_files import Fixture

# The widths of the regions of `columns`, in nm.
COLUMN_WIDTHS = range(360, 6000, 5)
# How far apart the regions of `columns` stand, in nm.
COLUMN_PITCH = 3000


def _inverter_block(pdk: pdk_lib.Pdk) -> Block:
    core = pdk.device_class("core")
    netlist = Netlist()
    w, l = 1000, core.min_length_nm
    netlist.add("MP", core.pmos(w=2 * w, l=l), d="y", g="a", s="vdd", b="vdd")
    netlist.add("MN", core.nmos(w=w, l=l), d="y", g="a", s="vss", b="vss")
    return netlist.build("inverter", [inp("a"), out("y"), supply("vdd"), ground("vss")])


def _inverter(name: str) -> Fixture:
    pdk = pdk_testing.load(name)
    block = _inverter_block(pdk)
    cell = placed_rows.of_block(block, "inverter.stk", pdk)
    return Fixture(cell.library(pdk.name), block.package, pdk)


def _placed(name: str) -> Fixture:
    """The inverter placed as X1 in a parent."""
    pdk = pdk_testing.load(name)
    child = _inverter_block(pdk)
    cell = placed_rows.of_block(child, "inverter.stk", pdk)
    netlist = Netlist()
    netlist.add("X1", child, a="in", y="mid", vdd="vdd", vss="vss")
    parent = netlist.build(
        "parent", [inp("in"), out("mid"), supply("vdd"), ground("vss")]
    )
    top = Cell(parent.name)
    top.place("X1", cell)
    top.freeze()
    return Fixture(top.library(pdk.name), parent.package, pdk)


def _l_of_li(name: str) -> Fixture:
    pdk = pdk_testing.load(name)
    w = 170
    cell = Cell("l_of_li")
    cell.add("li", Rect(0, 0, 8 * w, w), "a")
    cell.add("li", Rect(7 * w, 0, 8 * w, 9 * w), "a")
    cell.add("mcon", Rect(0, 0, w, w), "a")
    cell.freeze()
    return Fixture(cell.library(pdk.name), circuit_pb2.Package(), pdk)


def _draw_region(
    cell: Cell, tech: Tech, contacts: str, width: int, x: int = 0, suffix: str = ""
) -> None:
    """A transistor's source and drain, each `width` along its gate, beside
    its channel, from `x`, their nets `s` and `d` with `suffix`, with their
    contacts drawn as DMF.4's layouts draw them: "corner", one at a corner
    of each, diagonally opposite, as layout-a and DFM.10's T1; "centre", one
    in the middle of each, as layout-b; "column", a column across each at
    CO.2a's space, centred, as layout-c and the rows (`primitives.cuts`); or
    "pinned", the same column from the region's bottom end."""
    size = tech.cut("contact").size_nm
    end = tech.enclosure("diff", "contact").ends
    side = 500
    channel = Rect(x + side, 0, x + side + 280, width)
    cell.add("diff", channel, "")
    for net, x0 in (("s", x), ("d", channel.x1)):
        net = net + suffix
        region = Rect(x0, 0, x0 + side, width)
        cell.add("diff", region, net)
        cx = region.cx - size // 2
        if contacts == "corner":
            y = width - end - size if net.startswith("s") else end
            cell.add("contact", Rect(cx, y, cx + size, y + size), net)
        elif contacts == "centre":
            y = width // 2 - size // 2
            cell.add("contact", Rect(cx, y, cx + size, y + size), net)
        elif contacts == "column":
            inner = Rect(cx, end, cx + size, width - end)
            for cut in primitives.cuts(tech, "contact", inner, net):
                cell.add(cut.layer, cut.rect, cut.net)
        else:
            pitch = size + tech.cut("contact").space_nm
            for i in range((width - 2 * end - size) // pitch + 1):
                y = end + i * pitch
                cell.add("contact", Rect(cx, y, cx + size, y + size), net)


def _region(contacts: str, width: int) -> fixture_files.Case:
    def case(name: str) -> Fixture:
        pdk = pdk_testing.load(name)
        cell = Cell(f"dmf4_{contacts}")
        _draw_region(cell, Tech(pdk), contacts, width)
        cell.freeze()
        return Fixture(cell.library(pdk.name), circuit_pb2.Package(), pdk)

    return case


def _columns(name: str) -> Fixture:
    pdk = pdk_testing.load(name)
    tech = Tech(pdk)
    cell = Cell("dmf4_columns")
    for k, width in enumerate(COLUMN_WIDTHS):
        _draw_region(cell, tech, "column", width, k * COLUMN_PITCH, f"_{width}")
    cell.freeze()
    return Fixture(cell.library(pdk.name), circuit_pb2.Package(), pdk)


def _finish_flared(drawing: finish_placed.PlacedDrawing) -> Cell:
    """Connects supply straps to adjacent rails, bridges multi-pin signals on
    m2, pins all ports, and runs production `finish` (`draw_finishing`)."""
    tech = drawing.tech
    w_m1 = tech.width("m1")
    row_active = {r.name: r.active for r in drawing.rows}
    rails_by_net: dict[str, list[Rect]] = {}
    for key, shape in drawing.pins.items():
        if key.endswith(".rail"):
            rails_by_net.setdefault(shape.net, []).append(shape.rect)
    for rects in rails_by_net.values():
        rects.sort(key=lambda r: r.y0)

    extra: list[Shape] = []
    signal_pins: dict[str, list[Shape]] = {}
    for key, shape in drawing.pins.items():
        if key.endswith(".rail"):
            continue
        net = shape.net
        if net in rails_by_net:
            active = row_active[key.split(".")[0]]
            rails = rails_by_net[net]
            if shape.rect.cy >= active.cy:
                above = [r for r in rails if r.y0 >= active.y1]
                rail = min(above, key=lambda r: r.y0) if above else rails[-1]
            else:
                below = [r for r in rails if r.y1 <= active.y0]
                rail = max(below, key=lambda r: r.y1) if below else rails[0]
            x = shape.rect.cx
            extra += finish_placed.wire(
                tech, net, "m1", (x, shape.rect.cy), (x, rail.cy)
            )
            if x < rail.x0:
                extra += finish_placed.wire(
                    tech, net, "m1", (x, rail.cy), (rail.x0 + w_m1 // 2, rail.cy)
                )
            elif x > rail.x1:
                extra += finish_placed.wire(
                    tech, net, "m1", (rail.x1 - w_m1 // 2, rail.cy), (x, rail.cy)
                )
        else:
            signal_pins.setdefault(net, []).append(shape)

    x_base = max(s.rect.x1 for s in (*drawing.shapes, *extra)) + 1000
    for idx, net in enumerate(sorted(rails_by_net)):
        rails = rails_by_net[net]
        x_join = x_base + idx * 1000
        if len(rails) > 1:
            for r in rails:
                extra += finish_placed.wire(
                    tech, net, "m1", (r.x1 - w_m1 // 2, r.cy), (x_join, r.cy)
                )
            extra += finish_placed.wire(
                tech, net, "m1", (x_join, rails[0].cy), (x_join, rails[-1].cy)
            )
        drawing.pin(net, "m1", rails[0])

    for net, pins in signal_pins.items():
        if len(pins) > 1:
            y_bus = pins[0].rect.cy
            xs = [p.rect.cx for p in pins]
            for p in pins:
                extra += finish_placed.via(tech, net, p.rect.cx, p.rect.cy, "m1", "m2")
                if p.rect.cy != y_bus:
                    extra += finish_placed.wire(
                        tech, net, "m2", (p.rect.cx, p.rect.cy), (p.rect.cx, y_bus)
                    )
            extra += finish_placed.wire(
                tech, net, "m2", (min(xs), y_bus), (max(xs), y_bus)
            )
        drawing.pin(net, "m1", pins[0].rect)

    drawing.add_shapes(extra)
    return drawing.finish()


def _flared_within_limit(name: str) -> Fixture:
    """Narrow flared gf180mcuD rows finished through production `finish` that
    all stay within Ledare's 305 nm estimated contact coverage limit
    (ratio <= 1.0): 355 nm ordinary boundary, 415 nm butted boundary, Case B
    flared steps (220 ~ 300 nm ordinary and butted), 2-cut Case A step
    (385 ~ 890 nm butted), and 220 ~ 830 nm butted (exact 305 nm / ratio = 1.0)."""
    pdk = pdk_testing.load(name)
    core = pdk.device_class("core")
    length = core.min_length_nm
    netlist = Netlist()
    netlist.add(
        "M355",
        core.nmos(w=355 * 2, l=length, fingers=2),
        d="d355",
        g="g355",
        s="s355",
        b="vss",
    )
    netlist.add(
        "M415",
        core.nmos(w=415 * 2, l=length, fingers=2),
        d="d415",
        g="g415",
        s="vss",
        b="vss",
    )
    netlist.add(
        "MB1",
        core.nmos(w=220, l=length),
        d="step_220_300",
        g="gb1",
        s="sb1",
        b="vss",
    )
    netlist.add(
        "MB2",
        core.nmos(w=300, l=length),
        d="db2",
        g="gb2",
        s="step_220_300",
        b="vss",
    )
    netlist.add(
        "MBB1",
        core.nmos(w=220, l=length),
        d="bstep_220_300",
        g="gbb1",
        s="vss",
        b="vss",
    )
    netlist.add(
        "MBB2",
        core.nmos(w=300, l=length),
        d="bstep_220_300",
        g="gbb2",
        s="vss",
        b="vss",
    )
    netlist.add(
        "M385",
        core.nmos(w=385, l=length),
        d="step_385_890",
        g="g385",
        s="vss",
        b="vss",
    )
    netlist.add(
        "M890",
        core.nmos(w=890, l=length),
        d="step_385_890",
        g="g890",
        s="vss",
        b="vss",
    )
    netlist.add(
        "M220",
        core.nmos(w=220, l=length),
        d="step_220_830",
        g="g220",
        s="vss",
        b="vss",
    )
    netlist.add(
        "M830",
        core.nmos(w=830, l=length),
        d="step_220_830",
        g="g830",
        s="vss",
        b="vss",
    )
    ports = [inout(n) for n in sorted(set(netlist.nets) - {"vss"})] + [ground("vss")]
    block = netlist.build("flared_within_limit", ports)
    drawing = finish_placed.rows(
        block,
        "flared_within_limit.stk",
        pdk,
        finish_placed.frame_of(
            't0 := rail(net("vss"))',
            'r_355 := row("M355", sd = "up")',
            'r_step_ord := row("MB1 ~ MB2", sd = "down")',
            't1 := rail(net("vss"))',
            'r_415 := row("M415", sd = "up", butted = True)',
            't2 := rail(net("vss"))',
            'r_step_butt := row("MBB1 ~ MBB2", sd = "up", butted = True)',
            't3 := rail(net("vss"))',
            'r_385_890 := row("M385 ~ M890", sd = "up", butted = True)',
            't4 := rail(net("vss"))',
            'r_220_830 := row("M220 ~ M830", sd = "up", butted = True)',
            't5 := rail(net("vss"))',
        ),
    )
    cell = _finish_flared(drawing)
    return Fixture(cell.library(pdk.name), block.package, pdk)


def _flared_mixed_run_385_830(name: str) -> Fixture:
    """Asymmetric mixed-run mirrored 385 385 ~ 830 nm butted row on gf180mcuD
    finished through production `finish`: left half shares `s1` across `L0 L1`
    so it reaches `tail` in a butted run, while right half breaks across `R1 R0`
    (`rb` vs `ra`) so `R1 ~ R2` starts ordinary and inherits butting across the
    shared axis `tail`. Off-axis 385 ~ 830 nm butted steps (`s2` and `rc`)
    report the expected 385 nm > 305 nm estimated_contact_coverage guideline
    finding while the deduplicated centered 830 nm shared-axis `tail` sits at
    305 nm (ratio = 1.0)."""
    pdk = pdk_testing.load(name)
    core = pdk.device_class("core")
    length = core.min_length_nm
    netlist = Netlist()
    netlist.add("L0", core.nmos(w=385, l=length), d="s1", g="gl0", s="vss", b="vss")
    netlist.add("L1", core.nmos(w=385, l=length), d="s2", g="gl1", s="s1", b="vss")
    netlist.add("L2", core.nmos(w=830, l=length), d="tail", g="g2", s="s2", b="vss")
    netlist.add("R2", core.nmos(w=830, l=length), d="tail", g="g2", s="rc", b="vss")
    netlist.add("R1", core.nmos(w=385, l=length), d="rc", g="gr1", s="rb", b="vss")
    netlist.add("R0", core.nmos(w=385, l=length), d="ra", g="gr0", s="vss", b="vss")
    netlist.add_intents(
        Mirrored(("L0", "R0")),
        Mirrored(("L1", "R1")),
        Mirrored(("L2", "R2")),
        ParasiticSymmetry(),
    )
    ports = [inout(n) for n in sorted(set(netlist.nets) - {"vss"})] + [ground("vss")]
    block = netlist.build("flared_mixed_run_385_830", ports)
    drawing = finish_placed.rows(
        block,
        "flared_mixed_run_385_830.stk",
        pdk,
        finish_placed.frame_of(
            't0 := rail(net("vss"))',
            'mid := row("L0 L1 ~ L2 | R2 ~ R1 R0", sd = "up", butted = True)',
            't1 := rail(net("vss"))',
        ),
    )
    cell = _finish_flared(drawing)
    return Fixture(cell.library(pdk.name), block.package, pdk)


def _straight_420_830_butted(name: str) -> Fixture:
    """Unchanged straight 420 ~ 830 nm butted step baseline on gf180mcuD
    finished through production `finish` (reports 420 nm > 305 nm on
    `step_420_830`)."""
    pdk = pdk_testing.load(name)
    core = pdk.device_class("core")
    length = core.min_length_nm
    netlist = Netlist()
    netlist.add(
        "M420",
        core.nmos(w=420, l=length),
        d="step_420_830",
        g="g420",
        s="vss",
        b="vss",
    )
    netlist.add(
        "M830",
        core.nmos(w=830, l=length),
        d="step_420_830",
        g="g830",
        s="vss",
        b="vss",
    )
    ports = [inout(n) for n in sorted(set(netlist.nets) - {"vss"})] + [ground("vss")]
    block = netlist.build("straight_420_830_butted", ports)
    drawing = finish_placed.rows(
        block,
        "straight_420_830_butted.stk",
        pdk,
        finish_placed.frame_of(
            't0 := rail(net("vss"))',
            'mid := row("M420 ~ M830", sd = "up", butted = True)',
            't1 := rail(net("vss"))',
        ),
    )
    cell = _finish_flared(drawing)
    return Fixture(cell.library(pdk.name), block.package, pdk)


CASES: dict[str, fixture_files.Case] = {
    "inverter": _inverter,
    "placed": _placed,
    "l_of_li": _l_of_li,
    "columns": _columns,
    "flared_within_limit": _flared_within_limit,
    "flared_mixed_run_385_830": _flared_mixed_run_385_830,
    "straight_420_830_butted": _straight_420_830_butted,
    **{
        f"region_{contacts}_{width}": _region(contacts, width)
        for contacts, width in (
            ("corner", 1000),
            ("centre", 1000),
            ("column", 1000),
            ("column", 825),
            ("centre", 830),
            ("centre", 840),
            ("pinned", 1290),
            ("column", 1290),
            ("corner", 595),
            ("corner", 600),
        )
    },
}


if __name__ == "__main__":
    fixture_files.main(CASES)
