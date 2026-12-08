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
from ledare.layout.cell import Cell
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
from ledare.signoff import fixture_files, placed_rows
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
            'power := rail("vdd")',
            f'mp := row("MP", sd = "{sd}"{butt})',
            'well := rail("vdd")',
            'top := rail("vss")',
            f'ms := row("MS", sd = "{other}"{butt})',
            'middle := rail("vss")',
            f'md := row("MD", sd = "{sd}")',
            'lower := rail("vss")',
            f'pair := row("MA | MB", sd = "{other}"{butt})',
            'bottom := rail("vss")',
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
                top_l := rail("vss"),
                pair := row("MA | MB", sd = "down"),
                mid_l := rail("vss"),
                bridge := row("MD", sd = "down"),
                bot_l := rail("vss"),
            ],
        ),
        frame(
            columns = [
                left_end(top_r, mp, well_r, sub_r, ms, bot_r),
                right_end(top_r, mp, well_r, sub_r, ms, bot_r),
            ],
            rows = [
                top_r := rail("vdd"),
                mp := row("MP", sd = "up", butted = True),
                well_r := rail("vdd"),
                sub_r := rail("vss"),
                ms := row("MS", sd = "down", dummies = 1),
                bot_r := rail("vss"),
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


CASES: dict[str, fixture_files.Case] = {
    "unbutted_up": _rows(butted=False, up=True),
    "unbutted_down": _rows(butted=False, up=False),
    "butted_up": _rows(butted=True, up=True),
    "butted_down": _rows(butted=True, up=False),
    "framed": _framed,
    "placed": _placed,
}


if __name__ == "__main__":
    fixture_files.main(CASES)
