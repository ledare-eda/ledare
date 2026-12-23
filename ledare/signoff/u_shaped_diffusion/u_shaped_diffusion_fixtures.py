# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The U-shaped diffusion's fixtures (fixture_files.py): cells drawn with the
rows on both PDKs, and rectangles drawn by hand.

- `rows_u_up`, `rows_u_down`: NMOS switches M1 and M2 of one finger 1 um
  wide, and MD1 between them, a dummy switch half as wide, a "~" on each
  side, above the taps of vss, turned up or down, unrouted: a U, shallow,
  its floor MD1's diffusion.
- `rows_step`: the same with one "~", a step between two widths.
- Rectangles of COMP drawn by hand in a cell named `hand`, whose circuit has
  no device: `hand_u`, a U of three rectangles on a net, its walls 600 and
  200 nm deep; `hand_ring`, the same closed into a ring; `hand_letter`, an
  L; `hand_hole`, a ring of taps, its hole 1 um square, with a notch on the
  outside of its top; `hand_one` and `hand_two`, one U on a net, and two;
  `hand_order`, three Us on nets drawn z, a and aa.
"""

from __future__ import annotations

from ledare.circuit import circuit_pb2
from ledare.layout.cell import Cell, Shape
from ledare.layout.geometry import Rect
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.schematic.schematic import Block, Netlist, ground, inout
from ledare.signoff import finish_placed, fixture_files, placed_rows
from ledare.signoff.fixture_files import Fixture


def _block(pdk: pdk_lib.Pdk) -> Block:
    """NMOS switches of one finger 1 um wide, M1 from a to y and M2 from y
    to b, and MD1 between them, a dummy switch on y half as wide."""
    core = pdk.device_class("core")
    netlist = Netlist()
    switch = core.nmos(w=1000, l=core.min_length_nm)
    netlist.add("M1", switch, d="y", g="g1", s="a", b="vss")
    netlist.add(
        "MD1", core.nmos(w=500, l=core.min_length_nm), d="y", g="gd", s="y", b="vss"
    )
    netlist.add("M2", switch, d="y", g="g2", s="b", b="vss")
    ports = [inout(n) for n in ("a", "b", "y", "g1", "g2", "gd")]
    return netlist.build("u_check", [*ports, ground("vss")])


def _rows(names: str, up: bool) -> fixture_files.Case:
    """The row `names` above the taps of vss, turned `up` or the other way,
    unrouted, as the sign-off checks read a cell: placed from a diagram of
    rows alone."""

    def case(name: str) -> Fixture:
        pdk = pdk_testing.load(name)
        block = _block(pdk)
        sd = "up" if up else "down"
        placed = placed_rows.rows(
            block,
            "u_shaped.stk",
            pdk,
            placed_rows.frame_of(
                f'row := row("{names}", sd = "{sd}")', 'vss := rail(net("vss"))'
            ),
        )
        placed.cell.freeze()
        return Fixture(placed.cell.library(pdk.name), block.package, pdk)

    return case


def _hand(shapes: list[Shape]) -> fixture_files.Case:
    """`shapes` in a cell named `hand`, whose circuit has no device."""

    def case(name: str) -> Fixture:
        pdk = pdk_testing.load(name)
        cell = Cell("hand")
        cell.shapes = list(shapes)
        cell.freeze()
        package = circuit_pb2.Package(top="hand")
        package.modules.add(name="hand").netlist.SetInParent()
        return Fixture(cell.library(pdk.name), package, pdk)

    return case


U = [
    Shape("diff", Rect(0, 0, 3000, 1000), "n"),
    Shape("diff", Rect(0, 1000, 1000, 1200), "n"),
    Shape("tap", Rect(2000, 1000, 3000, 1600), "m"),
]
ONE = [
    Shape("diff", Rect(0, 0, 3000, 1000), "n"),
    Shape("diff", Rect(0, 1000, 1000, 1200), "n"),
    Shape("diff", Rect(2000, 1000, 3000, 1200), "n"),
]
HOLE = [
    Shape("tap", Rect(0, 0, 4000, 1000), "n"),
    Shape("tap", Rect(0, 1000, 1000, 2000), "n"),
    Shape("tap", Rect(2000, 1000, 4000, 2000), "n"),
    Shape("tap", Rect(0, 2000, 4000, 2800), "n"),
    Shape("tap", Rect(0, 2800, 1500, 3000), "n"),
    Shape("tap", Rect(2500, 2800, 4000, 3000), "n"),
]


def _finish_flared(drawing: finish_placed.PlacedDrawing) -> Cell:
    """Connects supply straps to adjacent rails, bridges any multi-pin signal
    net on m2, pins all ports, and runs production `finish` (`draw_finishing`)."""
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


def _flared_device(name: str) -> Fixture:
    """Standalone 220 nm 3-finger NMOS M1 on gf180mcuD finished through
    production `finish`: three contacted flared fingers, producing 3 Us keyed
    by item 'M1' with devices = ['M1']."""
    pdk = pdk_testing.load(name)
    core = pdk.device_class("core")
    netlist = Netlist()
    netlist.add(
        "M1",
        core.nmos(w=220 * 3, l=core.min_length_nm, fingers=3),
        d="d",
        g="g",
        s="vss",
        b="vss",
    )
    block = netlist.build("flared_device", [inout("d"), inout("g"), ground("vss")])
    drawing = finish_placed.rows(
        block,
        "flared_device.stk",
        pdk,
        finish_placed.frame_of(
            't0 := rail(net("vss"))',
            'row := row("M1", sd = "up")',
            't1 := rail(net("vss"))',
        ),
    )
    cell = _finish_flared(drawing)
    return Fixture(cell.library(pdk.name), block.package, pdk)


def _flared_bare(name: str) -> Fixture:
    """Two 220 nm NMOS fingers M1 and M2 joined by a bare uncontacted internal
    series net `mid` between flared outer pads, finished through production
    `finish`: one combined U spanning both gates, item 'M1+M2', value = 1,
    devices = ['M1', 'M2']."""
    pdk = pdk_testing.load(name)
    core = pdk.device_class("core")
    netlist = Netlist()
    one = core.nmos(w=220, l=core.min_length_nm)
    netlist.add("M1", one, d="mid", g="g1", s="s1", b="vss")
    netlist.add("M2", one, d="d2", g="g2", s="mid", b="vss")
    block = netlist.build(
        "flared_bare",
        [inout("s1"), inout("d2"), inout("g1"), inout("g2"), ground("vss")],
    )
    drawing = finish_placed.rows(
        block,
        "flared_bare.stk",
        pdk,
        finish_placed.frame_of(
            'row := row("M1 M2", sd = "up")', 'vss := rail(net("vss"))'
        ),
    )
    cell = _finish_flared(drawing)
    return Fixture(cell.library(pdk.name), block.package, pdk)


def _flared_dummies(name: str) -> Fixture:
    """Narrow 220 nm 2-finger NMOS M1 with `dummies = 1` on gf180mcuD finished
    through production `finish`: production `finish` emits the generated
    2-finger dummy `dummy1`, producing SH.6 findings for 'M1' (value = 2,
    devices = ['M1']) and 'dummy1' (value = 2, devices = [])."""
    pdk = pdk_testing.load(name)
    core = pdk.device_class("core")
    netlist = Netlist()
    netlist.add(
        "M1",
        core.nmos(w=220 * 2, l=core.min_length_nm, fingers=2),
        d="d",
        g="g",
        s="vss",
        b="vss",
    )
    block = netlist.build("flared_dummies", [inout("d"), inout("g"), ground("vss")])
    drawing = finish_placed.rows(
        block,
        "flared_dummies.stk",
        pdk,
        finish_placed.frame_of(
            't0 := rail(net("vss"))',
            'row := row("M1", sd = "up", dummies = 1)',
            't1 := rail(net("vss"))',
        ),
    )
    cell = _finish_flared(drawing)
    return Fixture(cell.library(pdk.name), block.package, pdk)


CASES: dict[str, fixture_files.Case] = {
    "rows_u_up": _rows("M1 ~ MD1 ~ M2", up=True),
    "rows_u_down": _rows("M1 ~ MD1 ~ M2", up=False),
    "rows_step": _rows("M1 ~ MD1 M2", up=True),
    "flared_device": _flared_device,
    "flared_bare": _flared_bare,
    "flared_dummies": _flared_dummies,
    "hand_u": _hand(U),
    "hand_ring": _hand([*U, Shape("diff", Rect(0, 1200, 3000, 2000), "n")]),
    "hand_letter": _hand([U[0], Shape("diff", Rect(0, 1000, 1000, 1500), "n")]),
    "hand_hole": _hand(HOLE),
    "hand_one": _hand(ONE),
    "hand_two": _hand(
        [*ONE, *(Shape(s.layer, s.rect.moved(5000, 0), s.net) for s in ONE)]
    ),
    "hand_order": _hand(
        [
            Shape(s.layer, s.rect.moved(5000 * k, 0), net)
            for k, net in enumerate(("z", "a", "aa"))
            for s in ONE
        ]
    ),
}


if __name__ == "__main__":
    fixture_files.main(CASES)
