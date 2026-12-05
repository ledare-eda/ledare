# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The well bias's fixtures (fixture_files.py), circuits that its tests read,
built by the schematic API on gf180mcuD, the cells of second rings, and the
inverter of the sign-off tests' diagram drawn on gf180mcuD, whose reports
the program writes.

Circuits of an inverter, its PMOS's source and body and its NMOS's on nets
of the case's (`_inverter`): `inverter`, on the supply and the ground;
`tied`, its PMOS in a well of its own, on its source, fed from vdd by a
tail; `other_roles`, an n-well on a bias port and the substrate on the
supply; `pmos_on_ground`; `divider_vss` and `divider_vdd`, resistors whose
body is on the ground or the supply; `diodes`, P+ and N+ diodes, their
bodies by their junctions, and `diodes_parent`, which places them;
`placed`, a parent of inverters whose supply it joins to a net of its own,
or whose wells are on their own nets, and `placed_grandparent`, which
places it; and `spice`, an inverter of SPICE text.

Cells whose second ring of an n-well's taps, around a ring, is on a net:
`ringed_<net>`, a block's own; `flattened_<net>`, a subcell's that the
cell's drawing flattened; `child_ring_<joined>`, a child's, on its own
supply port, which its parent joins to `joined`.

The inverter's reports: as drawn (`inverter`), by gf180mcuD's catalogue
with sky130A's answer of the well bias (`sky130_answer`); its supply's role
a signal's in the circuit, which the cell doesn't see (`role_signal`); its
circuit of SPICE text (`spice_cells`), and so by an answer that doesn't
run the check (`spice_unchecked`). The circuits' reports: of the inverter
tied and as drawn (`tied`, `inverter`), for the sign-off test's verdicts,
and of SPICE text by gf180mcuD's answer, an unchecked one and a deck's
(`spice`, `spice_unchecked`, `spice_deck`).
"""

from __future__ import annotations

import dataclasses

from ledare.circuit import circuit_pb2
from ledare.layout import subcells
from ledare.layout.cell import Cell, GuardRingStatement
from ledare.layout.geometry import Rect, Transform
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import pdk_pb2, signoff_pb2
from ledare.pdk import signoff as signoff_lib
from ledare.pdk import testing as pdk_testing
from ledare.schematic.schematic import (
    Block,
    Netlist,
    PortSpec,
    bias,
    ground,
    inp,
    out,
    supply,
)
from ledare.signoff import fixture_files, placed_rows
from ledare.signoff.fixture_files import Fixture

# The ports of an inverter, and of every block here but where a case says.
PORTS = (inp("a"), out("y"), supply("vdd"), ground("vss"))


def _inverter(
    pdk: pdk_lib.Pdk,
    name: str = "inverter",
    pmos: tuple[str, str] = ("vdd", "vdd"),
    nmos: tuple[str, str] = ("vss", "vss"),
    ports: tuple[PortSpec, ...] = PORTS,
) -> Block:
    """An inverter from `a` to `y`: its PMOS's source and body on the nets
    `pmos`, its NMOS's on `nmos`; a PMOS's source on another net than vdd
    is fed from vdd by a tail, MT, its body on vdd."""
    core = pdk.device_class("core")
    netlist = Netlist()
    if pmos[0] != "vdd":
        tail = core.pmos(w=1000, l=core.min_length_nm)
        netlist.add("MT", tail, d=pmos[0], g="a", s="vdd", b="vdd")
    netlist.add(
        "MP",
        core.pmos(w=1000, l=core.min_length_nm),
        d="y",
        g="a",
        s=pmos[0],
        b=pmos[1],
    )
    netlist.add(
        "MN",
        core.nmos(w=1000, l=core.min_length_nm),
        d="y",
        g="a",
        s=nmos[0],
        b=nmos[1],
    )
    return netlist.build(name, ports)


def _circuit(
    pmos: tuple[str, str] = ("vdd", "vdd"),
    nmos: tuple[str, str] = ("vss", "vss"),
    ports: tuple[PortSpec, ...] = PORTS,
) -> fixture_files.Case:
    """An inverter of the nets `pmos` and `nmos` and the ports `ports`, a
    circuit alone."""

    def case(name: str) -> Fixture:
        pdk = pdk_testing.load(name)
        block = _inverter(pdk, pmos=pmos, nmos=nmos, ports=ports)
        return Fixture(None, block.package, pdk)

    return case


def _divider(body: str) -> fixture_files.Case:
    """Two resistors from the supply to the ground, the first's body on
    `body`."""

    def case(name: str) -> Fixture:
        pdk = pdk_testing.load(name)
        resistor = pdk.resistor_class("poly_high").resistor(l=10000)
        netlist = Netlist()
        netlist.add("R1", resistor, a="vdd", b="y", body=body)
        netlist.add("R2", resistor, a="y", b="vss", body="vss")
        block = netlist.build("divider", (out("y"), supply("vdd"), ground("vss")))
        return Fixture(None, block.package, pdk)

    return case


def _diodes(pdk: pdk_lib.Pdk) -> Block:
    """A P+ diode reverse-biased from the ground to an internal bias net, its
    well below the supply; an N+ diode whose anode is on the supply; and a
    P+ and an N+ diode on the supply and the ground."""
    pdiode = pdk.diode_class("pdiode").diode(w=1000, l=1000)
    ndiode = pdk.diode_class("ndiode").diode(w=1000, l=1000)
    netlist = Netlist()
    netlist.add("D1", pdiode, a="vss", c="vbias")
    netlist.add("D2", ndiode, a="vdd", c="y")
    netlist.add("D3", pdiode, a="y", c="vdd")
    netlist.add("D4", ndiode, a="vss", c="y")
    netlist.add(
        "R1",
        pdk.resistor_class("poly_high").resistor(l=10000),
        a="vdd",
        b="vbias",
        body="vss",
    )
    return netlist.build("diodes", (out("y"), supply("vdd"), ground("vss")))


def _diodes_case(name: str) -> Fixture:
    pdk = pdk_testing.load(name)
    return Fixture(None, _diodes(pdk).package, pdk)


def _diodes_parent(name: str) -> Fixture:
    pdk = pdk_testing.load(name)
    netlist = Netlist()
    netlist.add("X1", _diodes(pdk), y="y", vdd="vdd", vss="vss")
    parent = netlist.build("parent", (out("y"), supply("vdd"), ground("vss")))
    return Fixture(None, parent.package, pdk)


def _placed_block(pdk: pdk_lib.Pdk) -> Block:
    """A parent of inverters: X1 as drawn, X2 whose supply it joins to a net
    of its own, mid, X3 tied, and a PMOS of its own."""
    child = _inverter(pdk)
    tied = _inverter(pdk, "tied", pmos=("tail", "tail"))
    core = pdk.device_class("core")
    netlist = Netlist()
    netlist.add("X1", child, a="a", y="y", vdd="vdd", vss="vss")
    netlist.add("X2", child, a="a", y="y", vdd="mid", vss="vss")
    netlist.add("X3", tied, a="a", y="y", vdd="vdd", vss="vss")
    netlist.add(
        "M1", core.pmos(w=1000, l=core.min_length_nm), d="mid", g="a", s="vdd", b="vdd"
    )
    return netlist.build("parent", PORTS)


def _placed(name: str) -> Fixture:
    pdk = pdk_testing.load(name)
    return Fixture(None, _placed_block(pdk).package, pdk)


def _placed_grandparent(name: str) -> Fixture:
    pdk = pdk_testing.load(name)
    netlist = Netlist()
    netlist.add("XP", _placed_block(pdk), a="a", y="y", vdd="vdd", vss="vss")
    return Fixture(None, netlist.build("grandparent", PORTS).package, pdk)


def _spiced(package: circuit_pb2.Package) -> circuit_pb2.Package:
    """`package`, its top module of SPICE text."""
    changed = circuit_pb2.Package()
    changed.CopyFrom(package)
    (top,) = [m for m in changed.modules if m.name == changed.top]
    top.external_spice.subckt = top.name
    return changed


def _answered(pdk: pdk_lib.Pdk, answer: signoff_pb2.WellBias) -> signoff_pb2.Signoff:
    """The PDK's catalogue with `answer` of the well bias."""
    answers = signoff_pb2.Signoff()
    answers.CopyFrom(signoff_lib.answers(pdk))
    answers.well_bias.CopyFrom(answer)
    return answers


UNCHECKED = signoff_pb2.WellBias(unchecked=pdk_pb2.Unchecked(reason="a test's"))
DECK = signoff_pb2.WellBias(deck=pdk_pb2.DeckRules(deck=pdk_pb2.DeckRules.KLAYOUT_DRC))


def _spice(answer: signoff_pb2.WellBias | None) -> fixture_files.Case:
    """The inverter of SPICE text, a circuit alone, by gf180mcuD's
    catalogue, with `answer` of the well bias where given."""

    def case(name: str) -> Fixture:
        pdk = pdk_testing.load(name)
        package = _spiced(_inverter(pdk).package)
        answers = None if answer is None else _answered(pdk, answer)
        return Fixture(None, package, pdk, answers)

    return case


def _ringed_cell(pdk: pdk_lib.Pdk, net: str) -> tuple[Block, Cell]:
    """An NMOS from vdd to vss, gated by g, and its cell, which records a
    second ring of an n-well's taps on `net` around its ring, as a layout's
    cell records one (cell.proto's `GuardRing.around`)."""
    core = pdk.device_class("core")
    netlist = Netlist()
    netlist.add(
        "M1", core.nmos(w=1000, l=core.min_length_nm), d="vdd", g="g", s="vss", b="vss"
    )
    block = netlist.build("ringed", [supply("vdd"), inp("g"), ground("vss")])
    cell = Cell(block.module.name)
    side = Rect(0, 0, 2000, 2000)
    cell.guard_rings = [
        GuardRingStatement(
            "second", net, True, ("M1",), side, side, side, side, 4, "guard"
        )
    ]
    cell.freeze()
    return block, cell


def _ringed(net: str) -> fixture_files.Case:
    def case(name: str) -> Fixture:
        pdk = pdk_testing.load(name)
        block, cell = _ringed_cell(pdk, net)
        return Fixture(cell.library(pdk.name), block.package, pdk)

    return case


def _flattened(net: str) -> fixture_files.Case:
    """A second ring of a subcell that the cell's drawing flattened, on the
    cell's nets, turned and moved."""

    def case(name: str) -> Fixture:
        pdk = pdk_testing.load(name)
        block, cell = _ringed_cell(pdk, net)
        sub = Cell(cell.name)
        sub.add("m1", Rect(0, 0, 2000, 2000), "vdd")
        sub.guard_rings = list(cell.guard_rings)
        sub.subcell = True
        sub.freeze()
        top = Cell(cell.name)
        top.place("first", sub).transform = Transform(5000, 0, 180, False)
        subcells.flatten(top, block.module)
        top.freeze()
        return Fixture(top.library(pdk.name), block.package, pdk)

    return case


def _child_ring(joined: str) -> fixture_files.Case:
    """The child's ring on its own supply port, which its parent joins to
    `joined`."""

    def case(name: str) -> Fixture:
        pdk = pdk_testing.load(name)
        child, child_cell = _ringed_cell(pdk, "vdd")
        core = pdk.device_class("core")
        netlist = Netlist()
        netlist.add("X1", child, vdd=joined, g="a", vss="vss")
        netlist.add(
            "MP",
            core.pmos(w=1000, l=core.min_length_nm),
            d="a",
            g="a",
            s="vdd",
            b="vdd",
        )
        parent = netlist.build("parent", [inp("a"), supply("vdd"), ground("vss")])
        cell = Cell(parent.module.name)
        cell.place("X1", child_cell)
        cell.freeze()
        return Fixture(cell.library(pdk.name), parent.package, pdk)

    return case


def _drawn(pdk: pdk_lib.Pdk) -> Fixture:
    """The inverter of the sign-off tests' diagram, drawn on `pdk`."""
    block = _inverter(pdk)
    cells = placed_rows.of_block(block, "inverter.stk", pdk).library(pdk.name)
    return Fixture(cells, block.package, pdk)


def _inverter_case(name: str) -> Fixture:
    """The inverter, its cells drawn, or its circuit alone."""
    return _drawn(pdk_testing.load(name))


def _sky130_answer(name: str) -> Fixture:
    """The drawn inverter, by the PDK's catalogue with sky130A's answer of
    the well bias."""
    pdk = pdk_testing.load(name)
    answer = signoff_lib.answers(pdk_testing.load("sky130A")).well_bias
    return dataclasses.replace(_drawn(pdk), answers=_answered(pdk, answer))


def _role_signal(name: str) -> Fixture:
    """The drawn inverter, its supply's role a signal's in the circuit,
    which the cell doesn't see."""
    drawn = _drawn(pdk_testing.load(name))
    package = circuit_pb2.Package()
    package.CopyFrom(drawn.circuit)
    (top,) = [m for m in package.modules if m.name == package.top]
    (vdd,) = [p for p in top.ports if p.name == "vdd"]
    vdd.role = circuit_pb2.Port.SIGNAL
    return dataclasses.replace(drawn, circuit=package)


def _spice_cells(answer: signoff_pb2.WellBias | None) -> fixture_files.Case:
    """The drawn inverter's cells, its circuit of SPICE text, by the PDK's
    catalogue, with `answer` of the well bias where given."""

    def case(name: str) -> Fixture:
        pdk = pdk_testing.load(name)
        drawn = _drawn(pdk)
        answers = None if answer is None else _answered(pdk, answer)
        return dataclasses.replace(
            drawn, circuit=_spiced(drawn.circuit), answers=answers
        )

    return case


def _tied(name: str) -> Fixture:
    pdk = pdk_testing.load(name)
    return Fixture(None, _inverter(pdk, pmos=("tail", "tail")).package, pdk)


CASES: dict[str, fixture_files.Case] = {
    "inverter": _inverter_case,
    "tied": _tied,
    "other_roles": _circuit(
        pmos=("vdd", "vb"), nmos=("vss", "vdd"), ports=(*PORTS, bias("vb"))
    ),
    "pmos_on_ground": _circuit(pmos=("vdd", "vss")),
    "divider_vss": _divider("vss"),
    "divider_vdd": _divider("vdd"),
    "diodes": _diodes_case,
    "diodes_parent": _diodes_parent,
    "placed": _placed,
    "placed_grandparent": _placed_grandparent,
    "spice": _spice(None),
    "spice_unchecked": _spice(UNCHECKED),
    "spice_deck": _spice(DECK),
    "ringed_vdd": _ringed("vdd"),
    "ringed_g": _ringed("g"),
    "ringed_vss": _ringed("vss"),
    "ringed_mid": _ringed("mid"),
    "flattened_mid": _flattened("mid"),
    "flattened_vdd": _flattened("vdd"),
    "child_ring_vdd": _child_ring("vdd"),
    "child_ring_a": _child_ring("a"),
    "sky130_answer": _sky130_answer,
    "role_signal": _role_signal,
    "spice_cells": _spice_cells(None),
    "spice_cells_unchecked": _spice_cells(UNCHECKED),
}


if __name__ == "__main__":
    fixture_files.main(CASES)
