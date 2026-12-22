# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Ledare's own blocks of diodes, which the diode bias check's fixtures
(diode_bias_fixtures.py) and the sweep's tests draw: an inverter whose
input two diodes protect, a chain of two, an input of diodes alone, and an
NMOS that a P+ diode protects. A library that judges nothing, so that a
fixtures' generator, an action's program, may draw them."""

from __future__ import annotations

from ledare import units, units_pb2
from ledare.pdk.pdk import Pdk
from ledare.schematic.procedural.testing import schematic_script


def _least_diode_dims(pdk: Pdk, of: str) -> tuple[int, int]:
    """`(min_width_nm, min_length_nm)` of diode class `of`."""
    least = pdk.diode_class(of).descriptor
    return least.min_width_nm, least.min_length_nm


@schematic_script(parameters=units_pb2.Length)
def protected_inverter(p: units_pb2.Length, pdk: Pdk) -> str:
    """The electromigration tests' inverter (inverters.py's `inverter`), its
    input, the gates' net, protected by two diodes of their classes' least
    sides: an N+ diode in the substrate, D1, from vss, and a P+ diode in an
    n-well, D2, to vdd, each reverse-biased while the input stays within
    the supplies."""
    width = units.length_nm(p)
    length = pdk.device_class("core").min_length_nm
    nw, nl = _least_diode_dims(pdk, "ndiode")
    pw, pl = _least_diode_dims(pdk, "pdiode")
    return f"""
    ports([inp("a"), out("y"), supply("vdd"), ground("vss")])
    pmos("MP", "core", d = net("y"), g = net("a"), s = net("vdd"), b = net("vdd"), w = {2 * width}, l = {length})
    nmos("MN", "core", d = net("y"), g = net("a"), s = net("vss"), b = net("vss"), w = {width}, l = {length})
    diode("D1", "ndiode", a = net("vss"), c = net("a"), w = {nw}, l = {nl})
    diode("D2", "pdiode", a = net("a"), c = net("vdd"), w = {pw}, l = {pl})
    """


protected_chain = schematic_script(
    "protected_chain",
    """
    ports([inp("a"), out("y"), supply("vdd"), ground("vss")])
    instance("X1", child("inv"), a = net("a"), y = net("mid"), vdd = net("vdd"), vss = net("vss"))
    instance("X2", child("inv"), a = net("mid"), y = net("y"), vdd = net("vdd"), vss = net("vss"))
    """,
    parameters=units_pb2.Length,
    children={"inv": protected_inverter},
    module=__name__,
)


@schematic_script(parameters=units_pb2.Length)
def protected_input(p: units_pb2.Length, pdk: Pdk) -> str:
    """An input's diodes alone, `protected_inverter`'s without its
    MOSFETs: D1, N+ in the substrate, from vss, and D2, P+ in an n-well, to
    vdd."""
    del p
    nw, nl = _least_diode_dims(pdk, "ndiode")
    pw, pl = _least_diode_dims(pdk, "pdiode")
    return f"""
    ports([inp("a"), supply("vdd"), ground("vss")])
    diode("D1", "ndiode", a = net("vss"), c = net("a"), w = {nw}, l = {nl})
    diode("D2", "pdiode", a = net("a"), c = net("vdd"), w = {pw}, l = {pl})
    """


@schematic_script(parameters=units_pb2.Length)
def protected_nmos(p: units_pb2.Length, pdk: Pdk) -> str:
    """An NMOS `p` wide from y to vss, its gate a, which a P+ diode in an
    n-well, D1, protects to vdd: so that no PMOS has the diode's
    junction."""
    width = units.length_nm(p)
    length = pdk.device_class("core").min_length_nm
    pw, pl = _least_diode_dims(pdk, "pdiode")
    return f"""
    ports([inp("a"), out("y"), supply("vdd"), ground("vss")])
    nmos("MN", "core", d = net("y"), g = net("a"), s = net("vss"), b = net("vss"), w = {width}, l = {length})
    diode("D1", "pdiode", a = net("a"), c = net("vdd"), w = {pw}, l = {pl})
    """
