# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The matched cuts' fixtures (fixture_files.py): matched transistors and
resistors drawn by the rows and the resistors, as matched_cuts_test drew
them before the check's Python was deleted. Each is read on its PDK's own
descriptor and reported by its own answer, as the test held them to
`Tech(GF180)` and the PDK's catalogue, though the transistors are drawn at
`fixture_pdk`'s tap distance, and "unheld" ones as a PDK that holds no figure
for a matched device's cuts draws them (rows/matched_cuts_testing.py's
`unheld`, as the conformance suite's fixtures draw them).

- `pair`, gf180mcuD: a moderately matched pair of NMOS, M1 and M2, and an
  unmatched M3, in a row over its tap (`_pair`, `_drawn`); `pair_unheld`,
  unheld; `plain_unheld` (both PDKs), the pair unmatched, unheld;
  `pair_strap`, `pair_past`, `pair_apart`, `pair_rail` and `pair_chain`,
  with a via1 as `_drawn` draws it; `plain_strap`, the pair unmatched, with
  the strap's via1;
- `parent`, gf180mcuD: the pair's cell placed as X1, a via1 on its d1 drawn
  in the parent (`parent_cell`);
- `minimal`, sky130A: the pair matched minimally; `minimal_unheld`, unheld;
  `turned`, matched moderately, whose M1 the rows turn; `mirrored`, a
  symmetric pair of two fingers at the least length in a mirrored row;
  `plain`, the pair unmatched; `declined_named`, `declined_all`, the minimal
  pair with its least enclosures stated of M1 and M2, or of every matched
  device;
- `two_pairs`, sky130A: the pair's cell, its least enclosures stated, placed
  twice (`two_pairs_cell`);
- `quad`, gf180mcuD: two matched pairs whose sources one rail joins, a via1
  on the rail; `quad_m1m2`, `quad_m3m4`, `quad_all`, `quad_both`, the same
  with M1 and M2 declined, M3 and M4, every one, or M1 and M2 and M3 and M4
  in two statements;
- `chain` (both PDKs): two matched resistors in a chain (`_resistors`);
  `chain_unheld` (both), unheld; `plain_chain_unheld`, gf180mcuD,
  unmatched, unheld; `chain_via`, gf180mcuD, a via1 on R1's head a;
  `chain_strip`, gf180mcuD, R1's head on a moved to another net, q;
- `critical` (both): the pair unmatched, M3's drain stated
  resistance-critical; `critical_unheld`, unheld; `chain_critical` (both),
  the chain unmatched, R1's end a stated resistance-critical.
"""

from __future__ import annotations

from collections.abc import Callable, Sequence

from ledare import parameters_pb2, units_pb2
from ledare.layout import cell_pb2
from ledare.layout.cell import Cell, Shape
from ledare.layout.rows.matched_cuts_testing import unheld
from ledare.layout.rows.taps.tap_distance_testing import fixture_pdk
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.pdk.pdk import Pdk
from ledare.schematic.intents import (
    ResistanceCritical,
    Symmetric,
    minimal_match,
    moderate_match,
)
from ledare.schematic.procedural.testing import schematic_script
from ledare.schematic.schematic import Block, Netlist, inp, out
from ledare.signoff import finish_placed, fixture_files
from ledare.signoff.fixture_files import Fixture


def _pair(pdk: Pdk, matched: bool, minimal: bool = False, critical: str = "") -> Block:
    """A pair of NMOS, M1 and M2, and an unmatched M3 beside them, moderately
    matched where `matched`, or minimally where `minimal` too; with
    `critical`, that net stated resistance-critical."""
    core = pdk.device_class("core")
    netlist = Netlist()
    w, length = 1000, 2 * core.min_length_nm
    for name, d in (("M1", "d1"), ("M2", "d2"), ("M3", "d3")):
        netlist.add(name, core.nmos(w=w, l=length), d=d, g="g" + d[1], s="b", b="b")
    if matched:
        preset = minimal_match if minimal else moderate_match
        netlist.add_intents(*preset(("M1", "M2")))
    if critical:
        netlist.add_intents(ResistanceCritical(critical))
    ports = [inp(f"g{i}") for i in (1, 2, 3)] + [out(f"d{i}") for i in (1, 2, 3)]
    return netlist.build("pair" if matched else "unmatched", ports)


def _quad(pdk: Pdk) -> Block:
    """Two moderately matched pairs of NMOS, M1 and M2 and M3 and M4, their
    sources on one net, b."""
    core = pdk.device_class("core")
    netlist = Netlist()
    for i in range(1, 5):
        netlist.add(
            f"M{i}",
            core.nmos(w=1000, l=2 * core.min_length_nm),
            d=f"d{i}",
            g=f"g{i}",
            s="b",
            b="b",
        )
    netlist.add_intents(*moderate_match(("M1", "M2")), *moderate_match(("M3", "M4")))
    ports = [inp(f"g{i}") for i in range(1, 5)] + [out(f"d{i}") for i in range(1, 5)]
    return netlist.build("quad", ports)


def _mirrored(pdk: Pdk) -> Block:
    """A symmetric, moderately matched pair of NMOS of two fingers at the
    least length."""
    core = pdk.device_class("core")
    netlist = Netlist()
    for name, d in (("M1", "d1"), ("M2", "d2")):
        netlist.add(
            name,
            core.nmos(w=1000, l=core.min_length_nm, fingers=2),
            d=d,
            g="g" + d[1],
            s="b",
            b="b",
        )
    netlist.add_intents(Symmetric(("M1", "M2")), *moderate_match(("M1", "M2")))
    return netlist.build("mirrored", [inp("g1"), inp("g2"), out("d1"), out("d2")])


def _drawn(
    pdk: Pdk,
    block: Block,
    via: str = "",
    rows: str = "M1 M2 M3",
    declined: Sequence[str] | None = None,
    declined_too: Sequence[str] = (),
) -> Cell:
    """`block`'s row, `rows`, over its tap, its sources strapped to the rail
    and its other terminals pins; with `declined`, the matched devices that
    it names stated to keep their cuts' least enclosures first, every one
    where it names none (`no_matched_enclosures`), and those of
    `declined_too` in a second statement: the rows placed from a diagram
    of rows alone, the straps, vias and pins written into the cell. With
    `via` "strap", a via1 to m2 stands on M1's drain strap, at its window's
    middle, its pads the layers' own (`primitives.via`): the least metal,
    0.1 um of m1 on its narrowest side and 10 nm of m2. With "past", one at
    the end of an m1 wire that leaves M1's head 1 um beyond the row. With
    "apart", one on M1's head and one 1 um beyond the row, joined by m2
    alone. With "rail", one on the ground's tap rail, which the sources' m1
    joins. With "chain", one at the end of two m1 wires that leave M1's
    head, up and then left."""
    stated: list[parameters_pb2.NoMatchedEnclosures] = []
    if declined is not None:
        stated.append(
            parameters_pb2.NoMatchedEnclosures(devices=list(declined), why="a test's")
        )
    if declined_too:
        stated.append(
            parameters_pb2.NoMatchedEnclosures(
                devices=list(declined_too), why="another test's"
            )
        )
    drawing = finish_placed.rows(
        block,
        "row_over_tap.stk",
        pdk,
        finish_placed.frame_of(
            f'nmos := row("{rows}", sd = "down")', 'ground := rail("b")'
        ),
        stated,
    )
    tech = Tech(pdk)
    width = tech.width("m1")
    rail = drawing.pins["ground.rail"].rect
    drawn: list[Shape] = []
    for key, shape in drawing.pins.items():
        net = key.split(".")[1]
        if key.startswith("nmos.b.sd."):
            x = shape.rect.cx
            drawn += finish_placed.wire(
                tech, "b", "m1", (x, shape.rect.y1 - width // 2), (x, rail.cy)
            )
        elif net != "b" and not key.startswith("ground."):
            drawing.pin(net, "m1", shape.rect)
    if via == "strap":
        (window,) = [
            s.rect for k, s in drawing.pins.items() if k.startswith("nmos.d1.")
        ]
        drawn += finish_placed.via(tech, "d1", window.cx, window.cy, "m1", "m2")
    elif via == "past":
        (window,) = [
            s.rect for k, s in drawing.pins.items() if k.startswith("nmos.g1.")
        ]
        end = window.y1 + 1000
        drawn += finish_placed.wire(
            tech, "g1", "m1", (window.cx, window.y1 - width // 2), (window.cx, end)
        )
        drawn += finish_placed.via(tech, "g1", window.cx, end, "m1", "m2")
    elif via == "rail":
        # Half a um in from the rail's end, clear of the sources' straps: a
        # um in, its m1 pad, taller than the rail, stood 15 nm from M1's
        # source strap, a notch that finish finds (the crate connectivity's notch_sites).
        rail_rect = drawing.pins["ground.rail"].rect
        drawn += finish_placed.via(
            tech, "b", rail_rect.x0 + 500, rail_rect.cy, "m1", "m2"
        )
    elif via == "chain":
        (window,) = [
            s.rect for k, s in drawing.pins.items() if k.startswith("nmos.g1.")
        ]
        up = window.y1 + 1000
        drawn += finish_placed.wire(
            tech, "g1", "m1", (window.cx, window.y1 - width // 2), (window.cx, up)
        )
        drawn += finish_placed.wire(
            tech, "g1", "m1", (window.cx, up), (window.cx - 1500, up)
        )
        drawn += finish_placed.via(tech, "g1", window.cx - 1500, up, "m1", "m2")
    elif via == "apart":
        (window,) = [
            s.rect for k, s in drawing.pins.items() if k.startswith("nmos.g1.")
        ]
        end = window.y1 + 1000
        drawn += finish_placed.via(tech, "g1", window.cx, window.cy, "m1", "m2")
        drawn += finish_placed.wire(
            tech, "g1", "m2", (window.cx, window.cy), (window.cx, end)
        )
        drawn += finish_placed.via(tech, "g1", window.cx, end, "m1", "m2")
    drawing.add_shapes(drawn)
    return drawing.finish()


@schematic_script(parameters=units_pb2.Length)
def pair_block(p: units_pb2.Length, pdk: Pdk) -> str:
    """A moderately matched pair of NMOS, M1 and M2."""
    length = 2 * pdk.device_class("core").min_length_nm
    return f"""
    ports([inp("g1"), inp("g2"), out("d1"), out("d2"), ground("b")])
    nmos("M1", "core", d = "d1", g = "g1", s = "b", b = "b", w = 1000, l = {length})
    nmos("M2", "core", d = "d2", g = "g2", s = "b", b = "b", w = 1000, l = {length})
    intents([moderate_match(["M1", "M2"])])
    """


def pair_cell(p: units_pb2.Length, pdk: Pdk, declined: bool = False) -> Cell:
    """The pair's row over its tap, its sources strapped to the rail and
    its other terminals pins, leaving m1 and m2 open, where its parents
    join its rails on m1 and land vias on its pins; with `declined`, its
    pair stated to keep its cuts' least enclosures."""
    block = pair_block(p, pdk)
    stated = [parameters_pb2.NoMatchedEnclosures(why="a child's")] if declined else []
    drawing = finish_placed.rows(
        block,
        "pair.stk",
        pdk,
        finish_placed.frame_of(
            'nmos := row("M1 M2", sd = "down")', 'ground := rail("b")'
        ),
        stated,
    )
    drawing.leave_open(
        "m1", "m2", why="its parents join its rails and land vias on its pins"
    )
    tech = Tech(pdk)
    width = tech.width("m1")
    rail = drawing.pins["ground.rail"].rect
    for key, shape in drawing.pins.items():
        net = key.split(".")[1]
        if key.startswith("nmos.b.sd."):
            x = shape.rect.cx
            drawing.add_shapes(
                finish_placed.wire(
                    tech, "b", "m1", (x, shape.rect.y1 - width // 2), (x, rail.cy)
                )
            )
        elif net != "b" and not key.startswith("ground."):
            drawing.pin(net, "m1", shape.rect)
    drawing.pin("b", "m1", rail)
    return drawing.finish()


# Each child's nets in the parent that places two (`two_pairs_block`).
_TWO_PAIRS = {
    "X1": {"g1": "g1", "g2": "g2", "d1": "d1", "d2": "d2", "b": "b"},
    "X2": {"g1": "g3", "g2": "g4", "d1": "d3", "d2": "d4", "b": "b"},
}

two_pairs_block = schematic_script(
    "two_pairs_block",
    """
    ports([
        inp("g1"), inp("g2"), inp("g3"), inp("g4"),
        out("d1"), out("d2"), out("d3"), out("d4"),
        ground("b"),
    ])
    instance("X1", child("pair"), g1 = "g1", g2 = "g2", d1 = "d1", d2 = "d2", b = "b")
    instance("X2", child("pair"), g1 = "g3", g2 = "g4", d1 = "d3", d2 = "d4", b = "b")
    """,
    parameters=units_pb2.Length,
    children={"pair": pair_block},
    module=__name__,
)


def two_pairs_cell(p: units_pb2.Length, pdk: Pdk) -> Cell:
    """X1 and X2 side by side, 2 um apart, each the pair's cell stating its
    pair's least enclosures, their pins the parent's, and their rails
    joined on m1: written into the parent's cell, which is finished."""
    child = pair_cell(p, pdk, declined=True)
    drawing = finish_placed.empty(two_pairs_block(p, pdk), pdk)
    tech = Tech(pdk)
    rails = []
    drawn: list[Shape] = []
    x = 0
    for name, nets in _TWO_PAIRS.items():
        placed = drawing.place(name, child)
        placed.move(x - placed.cell.bbox.x0, 0)
        x += placed.cell.bbox.width + 2000
        for pin in placed.cell.pins:
            rect = placed.transform.rect(pin.rect)
            net = nets[pin.net]
            if net == "b":
                rails.append(rect)
                continue
            drawn.append(Shape(pin.layer, rect, net, cell_pb2.Shape.BLOCK))
            drawing.pin(net, pin.layer, rect)
    width = tech.width("m1")
    y = rails[0].y0 + width // 2
    drawn += finish_placed.wire(
        tech, "b", "m1", (rails[0].x1 - width // 2, y), (rails[1].x0 + width // 2, y)
    )
    drawn.append(Shape("m1", rails[0], "b", cell_pb2.Shape.BLOCK))
    drawing.add_shapes(drawn)
    drawing.pin("b", "m1", rails[0])
    return drawing.finish()


parent_block = schematic_script(
    "parent_block",
    """
    ports([inp("g1"), inp("g2"), out("d1"), out("d2"), ground("b")])
    instance("X1", child("pair"), g1 = "g1", g2 = "g2", d1 = "d1", d2 = "d2", b = "b")
    """,
    parameters=units_pb2.Length,
    children={"pair": pair_block},
    module=__name__,
)


def parent_cell(p: units_pb2.Length, pdk: Pdk) -> Cell:
    """X1, the pair's cell, at the origin, its pins the parent's, on metal
    of the parent's over them, and a via1 on X1's d1 drawn in the parent,
    its pads the layers' own: written into the parent's cell, which is
    finished."""
    drawing = finish_placed.empty(parent_block(p, pdk), pdk)
    tech = Tech(pdk)
    x1 = drawing.place("X1", pair_cell(p, pdk))
    for pin in x1.cell.pins:
        rect = x1.transform.rect(pin.rect)
        drawing.add(pin.layer, rect, pin.net, cell_pb2.Shape.BLOCK)
        drawing.pin(pin.net, pin.layer, rect)
        if pin.net == "d1":
            drawing.add_shapes(
                finish_placed.via(tech, "d1", rect.cx, rect.cy, "m1", "m2")
            )
    return drawing.finish()


# The chain's resistor row, R2 turned a half, as a diagram of rows alone.
_CHAIN = """layout(
    frames = [
        frame(
            columns = [left_end(chain, body), right_end(chain, body)],
            rows = [chain := resistors("R1 R2", body := rail("b"), turned = ["R2"])],
        ),
    ],
)
"""


def _resistors(
    pdk: Pdk, matched: bool, via: bool = False, critical: str = ""
) -> tuple[Block, Cell]:
    """Two of the PDK's resistors in a chain, R1 and R2, moderately matched
    where `matched`, drawn in a resistor row placed from a diagram of rows
    alone (`_CHAIN`), R2 turned a half, so that the chain's middle, m, is
    both resistors' bottom heads, which an m1 wire joins; with `via`, a via1
    on R1's head a, its pads the layers' own; with `critical`, that net
    stated resistance-critical."""
    netlist = Netlist()
    unit = pdk.resistor_class("poly_high").resistor(l=5000)
    netlist.add("R1", unit, a="a", b="m", body="b")
    netlist.add("R2", unit, a="m", b="z", body="b")
    if matched:
        netlist.add_intents(*moderate_match(("R1", "R2")))
    if critical:
        netlist.add_intents(ResistanceCritical(critical))
    block = netlist.build(
        "chain" if matched else "plain_chain",
        [inp("a"), out("m"), out("z"), inp("b")],
    )
    drawing = finish_placed.rows(block, "chain.stk", pdk, _CHAIN)
    pins = drawing.pins
    tech = Tech(pdk)
    drawing.pin("a", "m1", pins["chain.R1.a"].rect)
    drawing.pin("z", "m1", pins["chain.R2.b"].rect)
    left, right = pins["chain.R1.b"].rect, pins["chain.R2.a"].rect
    y = (left.y0 + left.y1) // 2
    drawn = finish_placed.wire(tech, "m", "m1", (left.cx, y), (right.cx, y))
    drawing.pin("m", "m1", left)
    drawing.pin("b", "m1", pins["chain.rail"].rect)
    if via:
        head = pins["chain.R1.a"].rect
        drawn += finish_placed.via(tech, "a", head.cx, head.cy, "m1", "m2")
    drawing.add_shapes(drawn)
    return block, drawing.finish()


def _unheld(name: str) -> Pdk:
    """PDK `name` at `fixture_pdk`'s tap distance, drawn as a PDK that holds
    no figure for a matched device's cuts draws them."""
    return unheld(fixture_pdk(name))


def _unheld_resistors(name: str) -> Pdk:
    """PDK `name` drawn as a PDK that holds no figure for a matched device's
    cuts draws them, its resistors as the PDK's own."""
    return unheld(pdk_lib.load(name))


def _of(cell: Cell, block: Block, name: str) -> Fixture:
    """`cell` of `block`, read on PDK `name`'s own descriptor and reported by
    its own answer."""
    return Fixture(cell.library(name), block.package, pdk_lib.load(name))


def _transistors(
    drawing: Callable[[str], Pdk],
    block: Callable[[Pdk], Block],
    via: str = "",
    rows: str = "M1 M2 M3",
    declined: Sequence[str] | None = None,
    declined_too: Sequence[str] = (),
) -> fixture_files.Case:
    """`block` of the PDK that `drawing` gives, drawn by `_drawn`."""

    def case(name: str) -> Fixture:
        pdk = drawing(name)
        made = block(pdk)
        return _of(_drawn(pdk, made, via, rows, declined, declined_too), made, name)

    return case


def _chain(
    drawing: Callable[[str], Pdk],
    matched: bool,
    via: bool = False,
    critical: str = "",
) -> fixture_files.Case:
    """`_resistors` of the PDK that `drawing` gives."""

    def case(name: str) -> Fixture:
        block, cell = _resistors(drawing(name), matched, via, critical)
        return _of(cell, block, name)

    return case


def _chain_strip(name: str) -> Fixture:
    """The matched chain with R1's head on a moved to another net, q, as a
    resistor drawn as strips in series would have a head on their joint."""
    pdk = pdk_lib.load(name)
    block, cell = _resistors(pdk, matched=True)
    (module,) = (m for m in block.package.modules if m.name == block.name)
    (r1,) = (d for d in module.netlist.devices if d.name == "R1")
    (rule,) = (r for r in Tech(pdk).rules.resistors if r.cell == r1.pdk_resistor.cell)
    cell.shapes = [
        shape.replace(net="q")
        if shape.layer == rule.head and shape.net == "a"
        else shape
        for shape in cell.shapes
    ]
    return _of(cell, block, name)


_UM = units_pb2.Length(um=1)


def _parent(name: str) -> Fixture:
    pdk = fixture_pdk(name)
    return _of(parent_cell(_UM, pdk), parent_block(_UM, pdk), name)


def _two_pairs(name: str) -> Fixture:
    pdk = fixture_pdk(name)
    return _of(two_pairs_cell(_UM, pdk), two_pairs_block(_UM, pdk), name)


def _matched(pdk: Pdk) -> Block:
    return _pair(pdk, matched=True)


def _minimal(pdk: Pdk) -> Block:
    return _pair(pdk, matched=True, minimal=True)


def _unmatched(pdk: Pdk) -> Block:
    return _pair(pdk, matched=False)


def _critical(pdk: Pdk) -> Block:
    return _pair(pdk, matched=False, critical="d3")


_QUAD = "M1 M2 M3 M4"

CASES: dict[str, fixture_files.Case] = {
    "pair": _transistors(fixture_pdk, _matched),
    "pair_unheld": _transistors(_unheld, _matched),
    "plain_unheld": _transistors(_unheld, _unmatched),
    "pair_strap": _transistors(fixture_pdk, _matched, via="strap"),
    "plain_strap": _transistors(fixture_pdk, _unmatched, via="strap"),
    "pair_past": _transistors(fixture_pdk, _matched, via="past"),
    "pair_apart": _transistors(fixture_pdk, _matched, via="apart"),
    "pair_rail": _transistors(fixture_pdk, _matched, via="rail"),
    "pair_chain": _transistors(fixture_pdk, _matched, via="chain"),
    "parent": _parent,
    "minimal": _transistors(fixture_pdk, _minimal),
    "minimal_unheld": _transistors(_unheld, _minimal),
    "turned": _transistors(fixture_pdk, _matched),
    "mirrored": _transistors(fixture_pdk, _mirrored, rows="M1 | M2"),
    "plain": _transistors(fixture_pdk, _unmatched),
    "declined_named": _transistors(fixture_pdk, _minimal, declined=("M1", "M2")),
    "declined_all": _transistors(fixture_pdk, _minimal, declined=()),
    "two_pairs": _two_pairs,
    "quad": _transistors(fixture_pdk, _quad, via="rail", rows=_QUAD),
    "quad_m1m2": _transistors(
        fixture_pdk, _quad, via="rail", rows=_QUAD, declined=("M1", "M2")
    ),
    "quad_m3m4": _transistors(
        fixture_pdk, _quad, via="rail", rows=_QUAD, declined=("M3", "M4")
    ),
    "quad_all": _transistors(fixture_pdk, _quad, via="rail", rows=_QUAD, declined=()),
    "quad_both": _transistors(
        fixture_pdk,
        _quad,
        via="rail",
        rows=_QUAD,
        declined=("M1", "M2"),
        declined_too=("M3", "M4"),
    ),
    "chain": _chain(pdk_lib.load, matched=True),
    "chain_unheld": _chain(_unheld_resistors, matched=True),
    "plain_chain_unheld": _chain(_unheld_resistors, matched=False),
    "chain_via": _chain(pdk_lib.load, matched=True, via=True),
    "chain_strip": _chain_strip,
    "critical": _transistors(fixture_pdk, _critical),
    "critical_unheld": _transistors(_unheld, _critical),
    "chain_critical": _chain(pdk_lib.load, matched=False, critical="a"),
}


if __name__ == "__main__":
    fixture_files.main(CASES)
