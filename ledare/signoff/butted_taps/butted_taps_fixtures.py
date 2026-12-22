# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The butted taps' fixtures (fixture_files.py), the cells that its tests
read, drawn with the rows on both PDKs: the devices at a row's outer ends
whose sources are on their bodies, NMOS and PMOS, butted (`row(...,
butted=True)`) and not, turned up and down; a mirrored row's devices of
one finger, whose sources the rows share at the axis unless they butt
them; a source that isn't on its body; and a placed block's devices, which
are its own.

- `unbutted_up`, `unbutted_down`: MP's row, MS's, MD's and MA and MB's
  mirrored row, none butted, turned up or the other way, unrouted.
- `butted_up`, `butted_down`: the same, all but MD's butted.
- `framed`: two frames side by side whose rows overlap in y, exercising a
  tall bridging row beside a butted PMOS row over a dummied NMOS row and
  interior frame row ends.
- `placed`: a parent that places `unbutted_up`'s block as X1.
"""

from __future__ import annotations

from ledare.circuit import circuit_pb2
from ledare.layout.cell import Cell, Shape
from ledare.layout.geometry import Rect
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.schematic.intents import ParasiticSymmetry, Symmetric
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

_PORTS = ("y", "g", "z", "h", "s", "w", "k", "a", "ga", "b", "gb")


def _block(pdk: pdk_lib.Pdk) -> Block:
    """MOSFETs of two fingers 1 um wide: MS, an NMOS from y to vss, its
    sources on its body, at both ends of its diffusion; MD, an NMOS from s
    to z, neither on it; MP, a PMOS from w to vdd, its sources on its body;
    and MA and MB, NMOS of one finger, mirror images, from a and b to vss."""
    core = pdk.device_class("core")
    netlist = Netlist()
    two = core.nmos(w=2000, l=core.min_length_nm, fingers=2)
    one = core.nmos(w=1000, l=core.min_length_nm)
    netlist.add("MS", two, d="y", g="g", s="vss", b="vss")
    netlist.add("MD", two, d="z", g="h", s="s", b="vss")
    netlist.add(
        "MP",
        core.pmos(w=2000, l=core.min_length_nm, fingers=2),
        d="w",
        g="k",
        s="vdd",
        b="vdd",
    )
    netlist.add("MA", one, d="a", g="ga", s="vss", b="vss")
    netlist.add("MB", one, d="b", g="gb", s="vss", b="vss")
    netlist.add_intents(Symmetric(("MA", "MB")), ParasiticSymmetry())
    ports = [inout(n) for n in _PORTS]
    return netlist.build("butted_check", [*ports, supply("vdd"), ground("vss")])


def _drawn(pdk: pdk_lib.Pdk, butted: bool, up: bool) -> tuple[Block, Cell]:
    """MP's row, MS's, MD's and MA and MB's mirrored row, all but MD's
    butted or not, each between tap rows of its bulk, turned `up` or the
    other way, unrouted, as the sign-off checks read a cell: placed from a
    diagram of rows alone."""
    block = _block(pdk)
    sd, other = ("up", "down") if up else ("down", "up")
    butt = f", butted = {butted}"
    placed = placed_rows.rows(
        block,
        "butted.stk",
        pdk,
        placed_rows.frame_of(
            'power := rail(net("vdd"))',
            f'mp := row("MP", sd = "{sd}"{butt})',
            'well := rail(net("vdd"))',
            'top := rail(net("vss"))',
            f'ms := row("MS", sd = "{other}"{butt})',
            'middle := rail(net("vss"))',
            f'md := row("MD", sd = "{sd}")',
            'lower := rail(net("vss"))',
            f'pair := row("MA | MB", sd = "{other}"{butt})',
            'bottom := rail(net("vss"))',
        ),
    )
    placed.cell.transistor_rows = placed.transistor_rows
    placed.cell.freeze()
    return block, placed.cell


def _framed(name: str) -> Fixture:
    """Two frames side by side whose rows overlap in y: frame `left` has an
    unbutted pair `MA | MB` above a tall source-off-body bridge `MD`; frame
    `right` has a butted PMOS `MP` above an unbutted dummied NMOS `MS`. Both
    `MA | MB`'s right end and `MS`'s left end face the frame gap, and `MD`
    spans the y between `MS` and `MP`."""
    pdk = pdk_testing.load(name)
    core = pdk.device_class("core")
    netlist = Netlist()
    netlist.add(
        "MP",
        core.pmos(w=4000, l=core.min_length_nm, fingers=2),
        d="w",
        g="k",
        s="vdd",
        b="vdd",
    )
    netlist.add(
        "MS",
        core.nmos(w=4000, l=core.min_length_nm, fingers=4),
        d="y",
        g="g",
        s="vss",
        b="vss",
    )
    netlist.add(
        "MD",
        core.nmos(w=20000, l=core.min_length_nm, fingers=2),
        d="z",
        g="h",
        s="s",
        b="vss",
    )
    one = core.nmos(w=1000, l=core.min_length_nm)
    netlist.add("MA", one, d="a", g="ga", s="vss", b="vss")
    netlist.add("MB", one, d="b", g="gb", s="vss", b="vss")
    netlist.add_intents(Symmetric(("MA", "MB")), ParasiticSymmetry())
    ports = [inout(n) for n in _PORTS]
    block = netlist.build("butted_framed", [*ports, supply("vdd"), ground("vss")])
    text = """
layout(
    frames = [
        frame(
            columns = [
                left_end(top_l, pair, mid_l, bridge, bot_l),
                right_end(top_l, pair, mid_l, bridge, bot_l),
            ],
            rows = [
                top_l := rail(net("vss")),
                pair := row("MA | MB", sd = "down"),
                mid_l := rail(net("vss")),
                bridge := row("MD", sd = "down"),
                bot_l := rail(net("vss")),
            ],
        ),
        frame(
            columns = [
                left_end(top_r, mp, well_r, sub_r, ms, bot_r),
                right_end(top_r, mp, well_r, sub_r, ms, bot_r),
            ],
            rows = [
                top_r := rail(net("vdd")),
                mp := row("MP", sd = "up", butted = True),
                well_r := rail(net("vdd")),
                sub_r := rail(net("vss")),
                ms := row("MS", sd = "down", dummies = 1),
                bot_r := rail(net("vss")),
            ],
        ),
    ],
    align = "bottom",
)
"""
    placed = placed_rows.rows(block, "framed.stk", pdk, text)
    for k, mosfet in enumerate(placed.dummies, start=1):
        placed.cell.dummy(circuit_pb2.Device(name=f"dummy{k}", mosfet=mosfet))
    placed.cell.transistor_rows = placed.transistor_rows
    placed.cell.freeze()
    return Fixture(placed.cell.library(pdk.name), block.package, pdk)


def _rows(butted: bool, up: bool) -> fixture_files.Case:
    def drawn(name: str) -> Fixture:
        pdk = pdk_testing.load(name)
        block, cell = _drawn(pdk, butted, up)
        return Fixture(cell.library(pdk.name), block.package, pdk)

    return drawn


def _placed(name: str) -> Fixture:
    """A parent that places the rows' block, unbutted and turned up, as X1."""
    pdk = pdk_testing.load(name)
    child, cell = _drawn(pdk, butted=False, up=True)
    netlist = Netlist()
    netlist.add("X1", child, **{p: p for p in _PORTS}, vdd="vdd", vss="vss")
    parent = netlist.build(
        "parent",
        [
            *(inp(p) if p.startswith("g") else out(p) for p in _PORTS),
            supply("vdd"),
            ground("vss"),
        ],
    )
    top = Cell(parent.name)
    top.place("X1", cell)
    top.freeze()
    return Fixture(top.library(pdk.name), parent.package, pdk)


def _flared_block(pdk: pdk_lib.Pdk) -> Block:
    """Narrow flared core MOSFETs on gf180mcuD: MS (220 nm, 2f, s=vss),
    MP (220 nm PMOS, 2f, s=vdd), ML (220 nm, 1f left-only butt, s=vss),
    MD (220 nm, 2f, s off bulk), and mirrored pair MA/MB (355 nm, 1f, s=vss)."""
    core = pdk.device_class("core")
    netlist = Netlist()
    netlist.add(
        "MS",
        core.nmos(w=220 * 2, l=core.min_length_nm, fingers=2),
        d="y",
        g="g",
        s="vss",
        b="vss",
    )
    netlist.add(
        "MD",
        core.nmos(w=220 * 2, l=core.min_length_nm, fingers=2),
        d="z",
        g="h",
        s="s",
        b="vss",
    )
    netlist.add(
        "ML",
        core.nmos(w=220, l=core.min_length_nm, fingers=1),
        d="ml_mid",
        g="gl",
        s="vss",
        b="vss",
    )
    netlist.add(
        "MR",
        core.nmos(w=220, l=core.min_length_nm, fingers=1),
        d="yr",
        g="gr",
        s="ml_mid",
        b="vss",
    )
    netlist.add(
        "MP",
        core.pmos(w=220 * 2, l=core.min_length_nm, fingers=2),
        d="w",
        g="k",
        s="vdd",
        b="vdd",
    )
    one = core.nmos(w=355, l=core.min_length_nm)
    netlist.add("MA", one, d="a", g="ga", s="vss", b="vss")
    netlist.add("MB", one, d="b", g="gb", s="vss", b="vss")
    netlist.add_intents(Symmetric(("MA", "MB")), ParasiticSymmetry())
    ports = [inout(n) for n in (*_PORTS, "ml_mid", "gl", "yr", "gr")]
    return netlist.build("flared_butted_check", [*ports, supply("vdd"), ground("vss")])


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


def _flared_rows(butted: bool, up: bool, dummies: int = 0) -> fixture_files.Case:
    """Narrow flared rows on gf180mcuD finished through production `finish`,
    optionally `butted` and/or with `dummies > 0` for dummy-bridged outer tap
    attribution."""

    def drawn(name: str) -> Fixture:
        pdk = pdk_testing.load(name)
        block = _flared_block(pdk)
        sd, other = ("up", "down") if up else ("down", "up")
        butt = f", butted = {butted}"
        dum = f", dummies = {dummies}" if dummies else ""
        drawing = finish_placed.rows(
            block,
            "flared_butted.stk",
            pdk,
            finish_placed.frame_of(
                'power := rail(net("vdd"))',
                f'mp := row("MP", sd = "{sd}"{butt}{dum})',
                'well := rail(net("vdd"))',
                'top := rail(net("vss"))',
                f'ms := row("MS", sd = "{other}"{butt}{dum})',
                'mid1 := rail(net("vss"))',
                f'ml := row("ML MR", sd = "{sd}"{butt}{dum})',
                'mid2 := rail(net("vss"))',
                f'md := row("MD", sd = "{sd}")',
                'lower := rail(net("vss"))',
                f'pair := row("MA | MB", sd = "{other}"{butt}{dum})',
                'bottom := rail(net("vss"))',
            ),
        )
        cell = _finish_flared(drawing)
        return Fixture(cell.library(pdk.name), block.package, pdk)

    return drawn


CASES: dict[str, fixture_files.Case] = {
    "unbutted_up": _rows(butted=False, up=True),
    "unbutted_down": _rows(butted=False, up=False),
    "butted_up": _rows(butted=True, up=True),
    "butted_down": _rows(butted=True, up=False),
    "framed": _framed,
    "placed": _placed,
    "flared_unbutted_up": _flared_rows(butted=False, up=True),
    "flared_butted_up": _flared_rows(butted=True, up=True),
    "flared_butted_down": _flared_rows(butted=True, up=False),
    "flared_butted_dummies": _flared_rows(butted=True, up=True, dummies=2),
}


if __name__ == "__main__":
    fixture_files.main(CASES)
