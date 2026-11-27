"""Ledare's own blocks of diodes, which the diode bias check's fixtures
(diode_bias_fixtures.py) and the sweep's tests draw: an inverter whose
input two diodes protect, a chain of two, an input of diodes alone, and an
NMOS that a P+ diode protects. A library that judges nothing, so that a
fixtures' generator, an action's program, may draw them."""

from __future__ import annotations

from ledare import units, units_pb2
from ledare.pdk.pdk import Pdk
from ledare.schematic.parts import Part
from ledare.schematic.schematic import Netlist, generator, ground, inp, out, supply


def _least_diode(pdk: Pdk, of: str) -> Part:
    """A diode of class `of`, at its class's least sides."""
    least = pdk.diode_class(of)
    return least.diode(
        w=least.descriptor.min_width_nm, l=least.descriptor.min_length_nm
    )


@generator(
    parameters=units_pb2.Length,
    ports=[inp("a"), out("y"), supply("vdd"), ground("vss")],
)
def protected_inverter(p: units_pb2.Length, pdk: Pdk, netlist: Netlist) -> None:
    """The electromigration tests' inverter (inverters.py's `inverter`), its
    input, the gates' net, protected by two diodes of their classes' least
    sides: an N+ diode in the substrate, D1, from vss, and a P+ diode in an
    n-well, D2, to vdd, each reverse-biased while the input stays within
    the supplies."""
    core = pdk.device_class("core")
    width, length = units.length_nm(p), core.min_length_nm
    netlist.add("MP", core.pmos(w=2 * width, l=length), d="y", g="a", s="vdd", b="vdd")
    netlist.add("MN", core.nmos(w=width, l=length), d="y", g="a", s="vss", b="vss")
    netlist.add("D1", _least_diode(pdk, "ndiode"), a="vss", c="a")
    netlist.add("D2", _least_diode(pdk, "pdiode"), a="a", c="vdd")


@generator(
    parameters=units_pb2.Length,
    ports=[inp("a"), out("y"), supply("vdd"), ground("vss")],
)
def protected_chain(p: units_pb2.Length, pdk: Pdk, netlist: Netlist) -> None:
    """Two protected inverters (`protected_inverter`), X1 driving X2
    through mid, so that the diodes are in its children."""
    netlist.add("X1", protected_inverter(p, pdk), a="a", y="mid", vdd="vdd", vss="vss")
    netlist.add("X2", protected_inverter(p, pdk), a="mid", y="y", vdd="vdd", vss="vss")


@generator(
    parameters=units_pb2.Length,
    ports=[inp("a"), supply("vdd"), ground("vss")],
)
def protected_input(p: units_pb2.Length, pdk: Pdk, netlist: Netlist) -> None:
    """An input's diodes alone, `protected_inverter`'s without its
    MOSFETs: D1, N+ in the substrate, from vss, and D2, P+ in an n-well, to
    vdd."""
    del p
    netlist.add("D1", _least_diode(pdk, "ndiode"), a="vss", c="a")
    netlist.add("D2", _least_diode(pdk, "pdiode"), a="a", c="vdd")


@generator(
    parameters=units_pb2.Length,
    ports=[inp("a"), out("y"), supply("vdd"), ground("vss")],
)
def protected_nmos(p: units_pb2.Length, pdk: Pdk, netlist: Netlist) -> None:
    """An NMOS `p` wide from y to vss, its gate a, which a P+ diode in an
    n-well, D1, protects to vdd: so that no PMOS has the diode's
    junction."""
    core = pdk.device_class("core")
    width = units.length_nm(p)
    netlist.add(
        "MN", core.nmos(w=width, l=core.min_length_nm), d="y", g="a", s="vss", b="vss"
    )
    netlist.add("D1", _least_diode(pdk, "pdiode"), a="a", c="vdd")
