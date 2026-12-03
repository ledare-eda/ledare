# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The speed-critical fanout's fixtures (fixture_files.py), circuits that its
tests read, built by the schematic API, each on the PDK of its name.

- `gates_<n>`: a block whose clock `clk` drives the gates of n NMOS, M1 to
  Mn, each between its own output and the ground, stated speed-critical;
  `unstated_<n>`, the same, stating nothing.
- `fingers3_gates_<n>`, `copies3_gates_<n>`: `gates_<n>` of devices of 3
  fingers, or of a multiplier of 3.
- `loads`: a stated net on a drain, a source, a resistor, a capacitor, a
  gate and drain at once, and through a resistor and a channel to gates.
- `middle`: two children of 5 gates and a gate of its own, which its
  stated net drives through their ports; `parent`, which places `middle`
  and states the net that it joins to its clock.
- `own_statement`: a child that states its clock, of 4 gates, placed in a
  parent whose net drives a gate of its own too.
- `spice`: a parent whose stated net drives a child of SPICE text.
"""

from __future__ import annotations

from ledare.circuit import circuit_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.schematic.intents import SpeedCritical
from ledare.schematic.parts import Mosfet
from ledare.schematic.schematic import Block, Netlist, clock, ground, no_connect, out
from ledare.signoff import fixture_files
from ledare.signoff.fixture_files import Fixture


def _nmos(pdk: pdk_lib.Pdk, fingers: int = 1, multiplier: int = 1) -> Mosfet:
    """A core NMOS of `pdk`, of `fingers` fingers, `multiplier` times."""
    core = pdk.device_class("core")
    return core.nmos(w=1000 * fingers, l=500, fingers=fingers, multiplier=multiplier)


def _gates(
    pdk: pdk_lib.Pdk,
    count: int,
    *,
    stated: bool = True,
    name: str = "gates",
    part: Mosfet | None = None,
) -> Block:
    """A block whose clock `clk` drives the gates of `count` NMOS, M1 to
    M`count`, each between its own output and the ground, stated
    speed-critical where `stated`, each of `part`, the least core NMOS by
    default; a module named `name`."""
    netlist = Netlist()
    for k in range(1, count + 1):
        netlist.add(f"M{k}", part or _nmos(pdk), d=f"o{k}", g="clk", s="vss", b="vss")
    netlist.net("clk")
    if stated:
        netlist.add_intents(SpeedCritical("clk"))
    ports = [clock("clk"), *(out(f"o{k}") for k in range(1, count + 1)), ground("vss")]
    return netlist.build(name, ports)


def _circuit(package: circuit_pb2.Package, pdk: pdk_lib.Pdk) -> Fixture:
    return Fixture(None, package, pdk)


def _counted(count: int, stated: bool = True, **part: int) -> fixture_files.Case:
    def case(name: str) -> Fixture:
        pdk = pdk_testing.load(name)
        block = _gates(pdk, count, stated=stated, part=_nmos(pdk, **part))
        return _circuit(block.package, pdk)

    return case


def _loads(name: str) -> Fixture:
    """A device whose drain or source alone is on the net, a resistor and a
    capacitor on it, a MOSFET whose gate and drain are both on it, and the
    gates that the resistor, R1, or a conducting channel, M4's, carry it on
    to, M2's and M5's."""
    pdk = pdk_testing.load(name)
    netlist = Netlist()
    netlist.add("M1", _nmos(pdk), d="o1", g="clk", s="vss", b="vss")
    netlist.add("M2", _nmos(pdk), d="clk", g="o1", s="vss", b="vss")
    resistor = pdk.resistor_class("poly_high").resistor(l=10_000)
    netlist.add("R1", resistor, a="clk", b="o1", body="vss")
    capacitor = pdk.capacitor_class("mim").capacitor(w=10_000, l=10_000)
    netlist.add("C1", capacitor, a="clk", b="vss")
    netlist.add("M3", _nmos(pdk), d="clk", g="clk", s="vss", b="vss")
    netlist.add("M4", _nmos(pdk), d="clk", g="o1", s="o2", b="vss")
    netlist.add("M5", _nmos(pdk), d="o1", g="o2", s="vss", b="vss")
    netlist.add_intents(SpeedCritical("clk"))
    block = netlist.build("loads", [clock("clk"), out("o1"), out("o2"), ground("vss")])
    return _circuit(block.package, pdk)


def _middle(pdk: pdk_lib.Pdk) -> Block:
    """Two children of 5 gates and a gate of its own, which its stated net
    drives through their ports."""
    child = _gates(pdk, 5, stated=False, name="child")
    netlist = Netlist()
    for x in ("X1", "X2"):
        netlist.add(
            x,
            child,
            clk="clk",
            vss="vss",
            **{f"o{k}": no_connect(f"{x.lower()}o{k}") for k in range(1, 6)},
        )
    netlist.add("M1", _nmos(pdk), d="vss", g="clk", s="vss", b="vss")
    netlist.add_intents(SpeedCritical("clk"))
    return netlist.build("middle", [clock("clk"), ground("vss")])


def _middle_case(name: str) -> Fixture:
    pdk = pdk_testing.load(name)
    return _circuit(_middle(pdk).package, pdk)


def _parent(name: str) -> Fixture:
    """`middle` placed in a block that states the net that it joins to its
    clock, through a block that states nothing itself."""
    pdk = pdk_testing.load(name)
    top = Netlist()
    top.add("X3", _middle(pdk), clk="ck", vss="vss")
    top.add_intents(SpeedCritical("ck"))
    return _circuit(top.build("parent", [clock("ck"), ground("vss")]).package, pdk)


def _own_statement(name: str) -> Fixture:
    """A child that states its clock, of 4 gates, placed in a parent whose
    net drives a gate of its own too."""
    pdk = pdk_testing.load(name)
    child = _gates(pdk, 4, name="child")
    netlist = Netlist()
    outputs = {f"o{k}": no_connect(f"o{k}") for k in range(1, 5)}
    netlist.add("X1", child, clk="clk", vss="vss", **outputs)
    netlist.add("M1", _nmos(pdk), d="vss", g="clk", s="vss", b="vss")
    return _circuit(netlist.build("parent", [clock("clk"), ground("vss")]).package, pdk)


def _spice(name: str) -> Fixture:
    """A parent whose stated net drives a child of SPICE text."""
    pdk = pdk_testing.load(name)
    child = _gates(pdk, 2, stated=False, name="child")
    netlist = Netlist()
    netlist.add(
        "X1", child, clk="clk", vss="vss", o1=no_connect("a"), o2=no_connect("b")
    )
    netlist.add_intents(SpeedCritical("clk"))
    parent = netlist.build("parent", [clock("clk"), ground("vss")])
    package = circuit_pb2.Package()
    package.CopyFrom(parent.package)
    (module,) = [m for m in package.modules if m.name == child.name]
    module.external_spice.subckt = module.name
    return _circuit(package, pdk)


CASES: dict[str, fixture_files.Case] = {
    "gates_4": _counted(4),
    "gates_10": _counted(10),
    "gates_11": _counted(11),
    "gates_12": _counted(12),
    "unstated_11": _counted(11, stated=False),
    "unstated_12": _counted(12, stated=False),
    "fingers3_gates_4": _counted(4, fingers=3),
    "fingers3_gates_11": _counted(11, fingers=3),
    "copies3_gates_4": _counted(4, multiplier=3),
    "copies3_gates_11": _counted(11, multiplier=3),
    "loads": _loads,
    "middle": _middle_case,
    "parent": _parent,
    "own_statement": _own_statement,
    "spice": _spice,
}


if __name__ == "__main__":
    fixture_files.main(CASES)
