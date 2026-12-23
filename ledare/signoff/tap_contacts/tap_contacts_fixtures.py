# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The tap contacts' fixtures (fixture_files.py), the cells that its tests
read: the inverter of Ledare's layout tests drawn on both PDKs, and cells
made for it.

- `inverter`: an inverter of one finger a device, drawn as Ledare's layout
  tests draw it, from the sign-off tests' diagram of one
  (ledare/signoff/testdata/inverter.stk): each row beside the tap of its
  bulk.
- `stripped`: the inverter with its well's taps' contacts left out of the
  cell, so that the well's channels have no tap.
- `placed`: the inverter placed as X1 in a parent.
- `contact_rows_1`, `contact_rows_2`, `contact_rows_3`: the inverter's rows
  placed from a diagram of rows alone, with taps of one, two and three rows
  of contacts (`rail(..., contact_rows = n)`), unrouted.
- `split`: a PMOS whose two fingers stand in two n-wells, each with a tap
  of its own.
- `unrecognised`: the inverter, its circuit with a device that the cell
  doesn't draw, MX.
- `lu7`: the inverter, its report written by the PDK's catalogue held to
  99 % of its channels' area, where both its regions fall short, and its
  butted taps unchecked, a hazard of their own, for the sign-off test's
  verdict on it.
"""

from __future__ import annotations

from ledare.circuit import circuit_pb2
from ledare.layout.cell import Cell
from ledare.layout.geometry import Rect
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import signoff as signoff_lib
from ledare.pdk import signoff_pb2
from ledare.pdk import testing as pdk_testing
from ledare.schematic.schematic import Block, Netlist, ground, inp, out, supply
from ledare.signoff import fixture_files, placed_rows
from ledare.signoff.fixture_files import Fixture


def _inverter(pdk: pdk_lib.Pdk) -> tuple[Block, Cell]:
    """An inverter of one finger a device, drawn from the sign-off tests'
    diagram of one: each row beside the tap of its bulk."""
    core = pdk.device_class("core")
    netlist = Netlist()
    w, l = 1000, core.min_length_nm
    netlist.add("MP", core.pmos(w=2 * w, l=l), d="y", g="a", s="vdd", b="vdd")
    netlist.add("MN", core.nmos(w=w, l=l), d="y", g="a", s="vss", b="vss")
    block = netlist.build(
        "inverter", [inp("a"), out("y"), supply("vdd"), ground("vss")]
    )
    return block, placed_rows.of_block(block, "inverter.stk", pdk)


def inverter(name: str) -> Fixture:
    pdk = pdk_testing.load(name)
    block, cell = _inverter(pdk)
    return Fixture(cell.library(pdk.name), block.package, pdk)


def stripped(name: str) -> Fixture:
    """The inverter with its well's taps' contacts left out of the cell."""
    pdk = pdk_testing.load(name)
    block, cell = _inverter(pdk)
    stripped = Cell(cell.name)
    wells = [s.rect for s in cell.shapes if s.layer == "nwell"]
    for shape in cell.shapes:
        in_well = any(shape.rect.overlaps(w) for w in wells)
        if not (shape.layer == "contact" and in_well and shape.net == "vdd"):
            stripped.add(shape.layer, shape.rect, shape.net)
    stripped.freeze()
    return Fixture(stripped.library(pdk.name), block.package, pdk)


def placed(name: str) -> Fixture:
    """The inverter placed as X1 in a parent."""
    pdk = pdk_testing.load(name)
    child, cell = _inverter(pdk)
    netlist = Netlist()
    netlist.add("X1", child, a="a", y="y", vdd="vdd", vss="vss")
    parent = netlist.build("parent", [inp("a"), out("y"), supply("vdd"), ground("vss")])
    top = Cell(parent.name)
    top.place("X1", cell)
    top.freeze()
    return Fixture(top.library(pdk.name), parent.package, pdk)


def _contact_rows(n: int) -> fixture_files.Case:
    def drawn(name: str) -> Fixture:
        """The inverter's rows placed from a diagram of rows alone, its taps
        of `n` rows of contacts, unrouted."""
        pdk = pdk_testing.load(name)
        block, _ = _inverter(pdk)
        placed = placed_rows.rows(
            block,
            f"contact_rows_{n}.stk",
            pdk,
            placed_rows.frame_of(
                f'vdd := rail(net("vdd"), contact_rows = {n})',
                'pmos := row("MP", sd = "up")',
                'nmos := row("MN", sd = "down")',
                f'vss := rail(net("vss"), contact_rows = {n})',
            ),
        )
        placed.cell.freeze()
        return Fixture(placed.cell.library(pdk.name), block.package, pdk)

    return drawn


def split(name: str) -> Fixture:
    """A PMOS whose two fingers stand in two n-wells, each with a tap of its
    own, so that each well's first device is MP."""
    pdk = pdk_testing.load(name)
    core = pdk.device_class("core")
    netlist = Netlist()
    netlist.add("MP", core.pmos(w=2000, l=500, fingers=2), d="d", g="g", s="s", b="vdd")
    block = netlist.build("split", [inp("g"), out("d"), inp("s"), supply("vdd")])
    cell = Cell(block.name)
    for x, y in ((0, 0), (20_000, 5_000)):
        cell.add("nwell", Rect(x - 2000, y - 2000, x + 4000, y + 4000))
        cell.add("pplus", Rect(x - 500, y - 500, x + 2200, y + 1500))
        cell.add("diff", Rect(x, y, x + 600, y + 1000), "s")
        cell.add("diff", Rect(x + 600, y, x + 1100, y + 1000))
        cell.add("diff", Rect(x + 1100, y, x + 1700, y + 1000), "d")
        cell.add("poly", Rect(x + 600, y - 300, x + 1100, y + 1300), "g")
        tap = Rect(x, y + 2000, x + 1700, y + 2360)
        cell.add("tap", tap, "vdd")
        cell.add("nplus", tap.grown(160))
        cell.add("contact", Rect(x + 70, y + 2070, x + 290, y + 2290), "vdd")
    cell.freeze()
    return Fixture(cell.library(pdk.name), block.package, pdk)


def unrecognised(name: str) -> Fixture:
    """The inverter, its circuit with a device that the cell doesn't draw."""
    pdk = pdk_testing.load(name)
    block, cell = _inverter(pdk)
    package = circuit_pb2.Package()
    package.CopyFrom(block.package)
    (top,) = [m for m in package.modules if m.name == package.top]
    extra = top.netlist.devices.add()
    extra.CopyFrom(top.netlist.devices[0])
    extra.name = "MX"
    return Fixture(cell.library(pdk.name), package, pdk)


def lu7(name: str) -> Fixture:
    """The inverter, by the PDK's catalogue held to 99 % of its channels'
    area, its butted taps unchecked."""
    pdk = pdk_testing.load(name)
    block, cell = _inverter(pdk)
    answers = signoff_pb2.HazardAnswers()
    answers.CopyFrom(signoff_lib.answers(pdk))
    answers.tap_contacts.limits.at_least_fraction = 0.99
    # The inverter's sources, at its rows' ends, are no butted taps': a
    # hazard of their own, not the test's.
    answers.butted_taps.unchecked.reason = "a test's"
    return Fixture(cell.library(pdk.name), block.package, pdk, answers)


CASES: dict[str, fixture_files.Case] = {
    "inverter": inverter,
    "stripped": stripped,
    "placed": placed,
    "contact_rows_1": _contact_rows(1),
    "contact_rows_2": _contact_rows(2),
    "contact_rows_3": _contact_rows(3),
    "split": split,
    "unrecognised": unrecognised,
    "lu7": lu7,
}


if __name__ == "__main__":
    fixture_files.main(CASES)
