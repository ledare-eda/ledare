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
from ledare.layout.cell import Cell
from ledare.layout.devices import primitives
from ledare.layout.geometry import Rect
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.schematic.schematic import Block, Netlist, ground, inp, out, supply
from ledare.signoff import fixture_files, placed_rows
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


CASES: dict[str, fixture_files.Case] = {
    "inverter": _inverter,
    "placed": _placed,
    "l_of_li": _l_of_li,
    "columns": _columns,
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
