# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The tap distance's fixtures (fixture_files.py), the cells that its tests
read: an inverter drawn on both PDKs, read on their rules and on rules at
another tap distance.

- `inverter`: an inverter with an NMOS 1 um wide and a PMOS twice as wide,
  drawn from the sign-off tests' diagram of one
  (ledare/signoff/testdata/inverter.stk), on the PDK's own rules.
- `at_500`: the inverter read on the PDK's rules at a tap distance of
  0.5 um (`at_tap_distance`), which both its devices fall short of.
- `unchecked`: the inverter on rules that answer the tap distance
  unchecked.
- `unrecognised`: the inverter, its circuit with a device that the cell
  doesn't draw, MX.
- `dummies_implanted`, `dummies_unimplanted`: the inverter with an NMOS and
  a PMOS dummy of one size on vss, all four nets, beside it, as a cell that
  flattened two subcells' rows reports them, with the implant over each,
  or with neither implant drawn over them; in a cell that records none of
  its fingers, which reads them by their nets.
- `dummies_recorded`: `dummies_implanted` in a cell that records its
  fingers, the inverter's as its rows drew them and the dummies'.
- `dummies_of_two_classes`: the inverter with a core and a thick-oxide NMOS
  dummy of one size on vss beside it, which only the markers over each tell
  apart, in a cell that records its fingers.
"""

from __future__ import annotations

import dataclasses
from collections.abc import Iterable, Sequence

from ledare import units, units_pb2
from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2
from ledare.layout.cell import Cell
from ledare.layout.rows.taps.tap_distance_testing import at_tap_distance
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import pdk_pb2
from ledare.pdk import testing as pdk_testing
from ledare.schematic.procedural.testing import schematic_script
from ledare.schematic.schematic import Block
from ledare.signoff import fixture_files, placed_rows
from ledare.signoff.fixture_files import Fixture


@schematic_script(parameters=units_pb2.Length)
def inverter(p: units_pb2.Length, pdk: pdk_lib.Pdk) -> str:
    """An inverter with an NMOS `p` wide and a PMOS twice as wide."""
    width = units.length_nm(p)
    length = pdk.device_class("core").min_length_nm
    return f"""
        ports([inp("a"), out("y"), supply("vdd"), ground("vss")])
        pmos("MP", "core", d = net("y"), g = net("a"), s = net("vdd"), b = net("vdd"), w = {2 * width}, l = {length})
        nmos("MN", "core", d = net("y"), g = net("a"), s = net("vss"), b = net("vss"), w = {width}, l = {length})
    """


def _inverter(pdk: pdk_lib.Pdk) -> tuple[Block, Cell]:
    block = inverter(units_pb2.Length(nm=1000), pdk)
    return block, placed_rows.of_block(block, "inverter.stk", pdk)


def _drawn(name: str) -> Fixture:
    pdk = pdk_testing.load(name)
    block, cell = _inverter(pdk)
    return Fixture(cell.library(pdk.name), block.package, pdk)


def _at_500(name: str) -> Fixture:
    """The inverter, read on the PDK's rules at a tap distance of 0.5 um."""
    drawn = _drawn(name)
    return dataclasses.replace(drawn, pdk=at_tap_distance(drawn.pdk, 500))


def _unchecked(name: str) -> Fixture:
    """The inverter, read on rules that answer the tap distance unchecked."""
    drawn = _drawn(name)
    descriptor = pdk_pb2.Pdk()
    descriptor.CopyFrom(drawn.pdk.descriptor)
    descriptor.signoff.tap_distance.unchecked.reason = "a test's"
    return dataclasses.replace(
        drawn, pdk=dataclasses.replace(drawn.pdk, descriptor=descriptor)
    )


def _unrecognised(name: str) -> Fixture:
    """The inverter, its circuit with a device that the cell doesn't draw."""
    drawn = _drawn(name)
    package = circuit_pb2.Package()
    package.CopyFrom(drawn.circuit)
    (top,) = [m for m in package.modules if m.name == package.top]
    extra = top.netlist.devices.add()
    extra.CopyFrom(top.netlist.devices[0])
    extra.name = "MX"
    return dataclasses.replace(drawn, circuit=package)


def _vss_finger(
    geometry: cell_pb2.Geometry,
    x: int,
    polarity: int,
    implanted: bool,
    markers: Iterable[str],
) -> None:
    """A finger 1 um wide, its gate 0.5 um long along y, at x, its source,
    drain and gate on vss; under `markers`, and, where `implanted`, under the
    implant of `polarity`, and for a PMOS in an n-well."""

    def add(layer: str, x0: int, y0: int, x1: int, y1: int, net: str = "") -> None:
        geometry.shapes.add(
            layer=layer, net=net, rect=cell_pb2.Rect(x0=x0, y0=y0, x1=x1, y1=y1)
        )

    add("diff", x, 0, x + 600, 1000, "vss")
    add("diff", x + 600, 0, x + 1100, 1000)
    add("diff", x + 1100, 0, x + 1700, 1000, "vss")
    add("poly", x + 600, -300, x + 1100, 1300, "vss")
    for marker in markers:
        add(marker, x - 700, -1000, x + 2400, 2000)
    if not implanted:
        return
    pmos = polarity == circuit_pb2.PMOS
    add("pplus" if pmos else "nplus", x - 200, -500, x + 1900, 1500)
    if pmos:
        add("nwell", x - 500, -800, x + 2200, 1800)


def _dummies(
    implanted: bool = True,
    recorded: bool = False,
    of: Sequence[tuple[str, str]] = (("MN", "core"), ("MP", "core")),
) -> fixture_files.Case:
    def drawn(name: str) -> Fixture:
        """The inverter with a dummy on vss of each of `of`, of the polarity
        of a device of the inverter's and of a class, of one size, beside it,
        the implant over each where `implanted`; its fingers, its own and the
        dummies', recorded where `recorded`, and none of them else."""
        fixture = _drawn(name)
        library = cell_pb2.Library()
        library.CopyFrom(fixture.library)
        (geometry,) = [c.geometry for c in library.cells if c.name == library.top]
        devices = {
            d.name: d.mosfet
            for m in fixture.circuit.modules
            if m.name == fixture.circuit.top
            for d in m.netlist.devices
        }
        markers = {
            c.device_class: c.markers for c in fixture.pdk.descriptor.layout.mos_classes
        }
        if not recorded:
            del geometry.fingers[:]
        right = max(s.rect.x1 for s in geometry.shapes) + 5000
        for k, (device, device_class) in enumerate(of):
            x = right + 5000 * k
            polarity = devices[device].polarity
            _vss_finger(geometry, x, polarity, implanted, markers[device_class])
            if recorded:
                channel = cell_pb2.Rect(x0=x + 600, y0=0, x1=x + 1100, y1=1000)
                geometry.fingers.add(rect=channel)
            dummy = geometry.dummies.add(name=f"dummy{k + 1}")
            dummy.mosfet.CopyFrom(devices[device])
            dummy.mosfet.device_class = device_class
            dummy.mosfet.d = dummy.mosfet.g = "vss"
            dummy.mosfet.s = dummy.mosfet.b = "vss"
            dummy.mosfet.finger_width_nm = 1000
            dummy.mosfet.length_nm = 500
            dummy.mosfet.fingers = dummy.mosfet.multiplier = 1
        return dataclasses.replace(fixture, library=library)

    return drawn


CASES: dict[str, fixture_files.Case] = {
    "inverter": _drawn,
    "at_500": _at_500,
    "unchecked": _unchecked,
    "unrecognised": _unrecognised,
    "dummies_implanted": _dummies(implanted=True),
    "dummies_unimplanted": _dummies(implanted=False),
    "dummies_recorded": _dummies(recorded=True),
    "dummies_of_two_classes": _dummies(
        recorded=True, of=(("MN", "core"), ("MN", "thick_oxide"))
    ),
}


if __name__ == "__main__":
    fixture_files.main(CASES)
