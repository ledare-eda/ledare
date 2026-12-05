# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The MOS capacitors' fixtures (fixture_files.py), circuits that its tests
read, built by the schematic API, each on the PDK of its name: MOSFETs of
square fingers, on a 10 nm grid, wired as capacitors or not.

- `cap_<a>`: a decoupling capacitor of a um^2, its drain, source and body
  on the ground, `estimate_cap` of 100 um^2 too; `estimate_switch`, the
  same device wired as a switch. `cap_81`, `cap_100` and `cap_121` are
  reported by a figure of the tests' own, 100 um^2 (`FIGURE`), which the
  sign-off test's judge reads, as are `fingers`, `copies` and `devices3`.
- `switches`: a switch, its drain and source apart, and a device whose gate
  is on its drain and source's net too.
- `body_apart`: a capacitor between two nets other than its body's.
- `fingers`, `copies`, `devices3`: 36 um^2 three times over, as fingers, a
  multiplier, or devices side by side.
- `placed`: a child of a capacitor and a switch, placed twice, the second
  time with its switch's drain joined to its source.
- `dummies`: a child of one capacitor placed in a parent with a switch of
  its own, whose cells' dummies the tests give.
- `spice_top`, `spice_child`: a block, or a child, of SPICE text.
- `two_caps`: two capacitors, together a tenth over the figure that the
  PDK's answer, filled from Ledare's estimates, holds, for the sign-off
  test's verdicts.
"""

from __future__ import annotations

import math

from ledare.circuit import circuit_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import signoff as signoff_lib
from ledare.pdk import signoff_pb2
from ledare.pdk import testing as pdk_testing
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic.parts import Mosfet
from ledare.schematic.schematic import Block, Netlist, ground, inp, no_connect, supply
from ledare.signoff import fixture_files
from ledare.signoff.fixture_files import Fixture
from ledare.toolbox.signoff.program import measuring

PORTS = (inp("a"), supply("vdd"), ground("vss"))

# A decoupling capacitor, its drain, source and body on the ground.
DECOUPLING = {"d": "vss", "g": "vdd", "s": "vss", "b": "vss"}
# A switch, its drain and source apart.
SWITCH = {"d": "a", "g": "vdd", "s": "vss", "b": "vss"}

# The figure of the tests' own, in um^2, as the Rust tests hold the check to
# it (mos_capacitors_fixtures_test.rs).
FIGURE = 100.0


def _figure(pdk: pdk_lib.Pdk) -> signoff_pb2.Signoff:
    """`pdk`'s catalogue of answers, its MOS capacitors' at most `FIGURE`,
    a guideline, by the tests' own source."""
    answers = signoff_pb2.Signoff()
    answers.CopyFrom(signoff_lib.answers(pdk))
    answers.mos_capacitor_area.Clear()
    answers.mos_capacitor_area.limits.at_most.CopyFrom(
        Quantity(value=FIGURE, unit="um^2")
    )
    answers.mos_capacitor_area.source = "a test's"
    answers.mos_capacitor_area.guideline = True
    return answers


def _side(area_um2: float) -> int:
    """The side of a square gate of at least `area_um2`, in nm, on a 10 nm
    grid, so that a square area's side is exact."""
    return 10 * math.ceil(round(math.sqrt(area_um2) * 100, 6))


def _capacitor(
    pdk: pdk_lib.Pdk, area_um2: float, fingers: int = 1, multiplier: int = 1
) -> Mosfet:
    """A core NMOS of `pdk` of `fingers` square fingers, each `area_um2` of
    gate, `multiplier` times."""
    side = _side(area_um2)
    core = pdk.device_class("core")
    return core.nmos(w=side * fingers, l=side, fingers=fingers, multiplier=multiplier)


def _block(*devices: tuple[str, Mosfet, dict[str, str]], name: str = "caps") -> Block:
    """A block of `devices`, each its name, its part and its terminals'
    nets, its ports those of PORTS that they are on."""
    netlist = Netlist()
    for device, part, nets in devices:
        netlist.add(device, part, **nets)
    on = {net for _, _, nets in devices for net in nets.values()}
    return netlist.build(name, [port for port in PORTS if port.name in on])


def _of(
    *devices: tuple[str, float, dict[str, str]], figure: bool = False, **part: int
) -> fixture_files.Case:
    """A block of `devices`, each its name, its area and its wiring,
    reported by the tests' `FIGURE` if `figure`, else by the PDK's answer
    filled from Ledare's estimates."""

    def case(name: str) -> Fixture:
        pdk = pdk_testing.load(name)
        block = _block(*((d, _capacitor(pdk, a, **part), n) for d, a, n in devices))
        return Fixture(None, block.package, pdk, _figure(pdk) if figure else None)

    return case


def _placed(name: str) -> Fixture:
    """A child of a capacitor and a switch, placed twice, the second time
    with its switch's drain joined to its source."""
    pdk = pdk_testing.load(name)
    child = _block(
        ("M1", _capacitor(pdk, 36), DECOUPLING),
        ("M2", _capacitor(pdk, 25), SWITCH),
        name="child",
    )
    netlist = Netlist()
    netlist.add("X1", child, a=no_connect("n1"), vdd="vdd", vss="vss")
    netlist.add("X2", child, a="vss", vdd="vdd", vss="vss")
    parent = netlist.build("parent", [supply("vdd"), ground("vss")])
    return Fixture(None, parent.package, pdk)


def _dummies(name: str) -> Fixture:
    """A child of one capacitor placed in a parent with a switch of its own,
    of 4 um^2, whose drain is on no net."""
    pdk = pdk_testing.load(name)
    child = _block(("M1", _capacitor(pdk, 36), DECOUPLING), name="child")
    netlist = Netlist()
    netlist.add("X1", child, vdd="vdd", vss="vss")
    netlist.add("M2", _capacitor(pdk, 4), d=no_connect("n1"), g="vdd", s="vss", b="vss")
    parent = netlist.build("parent", [supply("vdd"), ground("vss")])
    return Fixture(None, parent.package, pdk)


def _spice_top(name: str) -> Fixture:
    pdk = pdk_testing.load(name)
    package = circuit_pb2.Package()
    package.CopyFrom(_block(("M1", _capacitor(pdk, 4), DECOUPLING)).package)
    (top,) = [m for m in package.modules if m.name == package.top]
    top.external_spice.subckt = top.name
    return Fixture(None, package, pdk)


def _spice_child(name: str) -> Fixture:
    pdk = pdk_testing.load(name)
    child = _block(("M1", _capacitor(pdk, 4), DECOUPLING), name="child")
    netlist = Netlist()
    netlist.add("X1", child, vdd="vdd", vss="vss")
    parent = netlist.build("parent", [supply("vdd"), ground("vss")])
    package = circuit_pb2.Package()
    package.CopyFrom(parent.package)
    (module,) = [m for m in package.modules if m.name == child.name]
    module.external_spice.subckt = module.name
    return Fixture(None, package, pdk)


def _two_caps(name: str) -> Fixture:
    """Two capacitors, together a tenth over the figure that the PDK's
    answer, filled from Ledare's estimates, holds."""
    pdk = pdk_testing.load(name)
    figure = measuring.checked_answers(pdk).answers.mos_capacitor_area
    part = _capacitor(pdk, value_in(figure.limits.at_most, "um^2") * 0.55)
    block = _block(("M1", part, DECOUPLING), ("M2", part, DECOUPLING))
    return Fixture(None, block.package, pdk)


CASES: dict[str, fixture_files.Case] = {
    "cap_121": _of(("M1", 121, DECOUPLING), figure=True),
    "cap_81": _of(("M1", 81, DECOUPLING), figure=True),
    "cap_100": _of(("M1", 100.0, DECOUPLING), figure=True),
    "cap_400": _of(("M1", 400, DECOUPLING)),
    "cap_1e6": _of(("M1", 1e6, DECOUPLING)),
    "estimate_cap": _of(("M1", 100, DECOUPLING)),
    "estimate_switch": _of(("M1", 100, SWITCH)),
    "switches": _of(
        ("M1", 400, SWITCH),
        ("M2", 400, {"d": "vss", "g": "vss", "s": "vss", "b": "vss"}),
    ),
    "body_apart": _of(("M1", 121, {"d": "a", "g": "vdd", "s": "a", "b": "vss"})),
    "fingers": _of(("M1", 36, DECOUPLING), figure=True, fingers=3),
    "copies": _of(("M1", 36, DECOUPLING), figure=True, multiplier=3),
    "devices3": _of(
        ("M1", 36, DECOUPLING),
        ("M2", 36, DECOUPLING),
        ("M3", 36, DECOUPLING),
        figure=True,
    ),
    "placed": _placed,
    "dummies": _dummies,
    "spice_top": _spice_top,
    "spice_child": _spice_child,
    "two_caps": _two_caps,
}


if __name__ == "__main__":
    fixture_files.main(CASES)
