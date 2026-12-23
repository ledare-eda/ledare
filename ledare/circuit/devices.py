# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The kinds of device, what each kind is in a table (`KINDS`), and
uniform access to the terminals of devices of every kind."""

from __future__ import annotations

from dataclasses import dataclass
from typing import Literal, cast

from ledare.circuit import circuit_pb2
from ledare.literals import spelled

# The kinds of device: the fields of the `kind` oneof of circuit.proto's
# `Device`, which a test holds them to. A site that does something
# different for each kind matches on `kind`, with a case for every kind and
# `typing.assert_never` last, so that ty names each site that a new kind
# must reach; a fact that is a kind's alone, which a site reads as data, is
# in `KINDS`.
Kind = Literal[
    "mosfet",
    "pdk_resistor",
    "pdk_capacitor",
    "pdk_diode",
    "ideal_resistor",
    "ideal_capacitor",
    "ideal_inductor",
    "voltage_source",
    "current_source",
    "vcvs",
    "vccs",
    "switch",
]


@dataclass(frozen=True)
class Facts:
    """What a kind of device is."""

    # Its terminals' field names, in the order of a SPICE card's nodes.
    terminals: tuple[str, ...]
    # The terminals that are the same either way round, or None.
    ends: tuple[str, str] | None
    # Whether it is an ideal element, allowed only in testbenches.
    ideal: bool
    # The PDK descriptor's (pdk.proto's `Pdk`) field of its classes, or None.
    classes: str | None
    # The field of `DeviceSizeLimits` (signoff.proto) of its classes' sizes,
    # or None.
    limits: str | None
    # The field of `VoltageFigures` (pdk.proto) of its classes' voltage
    # figures, or None.
    voltage_figures: str | None
    # The letter of its SPICE name as a SPICE element, "X" where it is
    # always a subcircuit; a PDK's model may make a MOSFET or a diode a
    # subcircuit (spice_writer.spice_name).
    spice_prefix: str
    # The letters that its name begins with in an extracted netlist, as
    # Magic writes it: a subcircuit's, "X", or its element's; none for an
    # ideal element, which no layout draws.
    extracted_prefixes: str
    # Whether it is a PDK passive made of units, its multiplier's, which
    # the layout draws and extraction writes apart: a resistor's strips, a
    # capacitor's plates.
    unit_passive: bool
    # The terminal that ties it to the substrate or a well, which carries no
    # current between its other terminals and enters its net at a tap, or
    # None: a MOSFET's bulk and a PDK resistor's body.
    body: str | None


# What each kind is, in `Kind`'s order, which a test holds it to.
KINDS: dict[Kind, Facts] = {
    "mosfet": Facts(
        terminals=("d", "g", "s", "b"),
        ends=("d", "s"),
        ideal=False,
        classes="device_classes",
        limits="mosfets",
        voltage_figures="mosfets",
        spice_prefix="M",
        extracted_prefixes="XM",
        unit_passive=False,
        body="b",
    ),
    "pdk_resistor": Facts(
        terminals=("a", "b", "body"),
        ends=("a", "b"),
        ideal=False,
        classes="resistor_classes",
        limits="resistors",
        voltage_figures="resistors",
        spice_prefix="X",
        extracted_prefixes="X",
        unit_passive=True,
        body="body",
    ),
    "pdk_capacitor": Facts(
        terminals=("a", "b"),
        ends=("a", "b"),
        ideal=False,
        classes="capacitor_classes",
        limits="capacitors",
        voltage_figures="capacitors",
        spice_prefix="X",
        extracted_prefixes="X",
        unit_passive=True,
        body=None,
    ),
    "pdk_diode": Facts(
        terminals=("a", "c"),
        ends=None,
        ideal=False,
        classes="diode_classes",
        limits="diodes",
        voltage_figures="diodes",
        spice_prefix="D",
        extracted_prefixes="XD",
        unit_passive=False,
        body=None,
    ),
    "ideal_resistor": Facts(
        terminals=("a", "b"),
        ends=("a", "b"),
        ideal=True,
        classes=None,
        limits=None,
        voltage_figures=None,
        spice_prefix="R",
        extracted_prefixes="",
        unit_passive=False,
        body=None,
    ),
    "ideal_capacitor": Facts(
        terminals=("a", "b"),
        ends=("a", "b"),
        ideal=True,
        classes=None,
        limits=None,
        voltage_figures=None,
        spice_prefix="C",
        extracted_prefixes="",
        unit_passive=False,
        body=None,
    ),
    "ideal_inductor": Facts(
        terminals=("a", "b"),
        ends=("a", "b"),
        ideal=True,
        classes=None,
        limits=None,
        voltage_figures=None,
        spice_prefix="L",
        extracted_prefixes="",
        unit_passive=False,
        body=None,
    ),
    "voltage_source": Facts(
        terminals=("p", "n"),
        ends=None,
        ideal=True,
        classes=None,
        limits=None,
        voltage_figures=None,
        spice_prefix="V",
        extracted_prefixes="",
        unit_passive=False,
        body=None,
    ),
    "current_source": Facts(
        terminals=("p", "n"),
        ends=None,
        ideal=True,
        classes=None,
        limits=None,
        voltage_figures=None,
        spice_prefix="I",
        extracted_prefixes="",
        unit_passive=False,
        body=None,
    ),
    "vcvs": Facts(
        terminals=("p", "n", "cp", "cn"),
        ends=None,
        ideal=True,
        classes=None,
        limits=None,
        voltage_figures=None,
        spice_prefix="E",
        extracted_prefixes="",
        unit_passive=False,
        body=None,
    ),
    "vccs": Facts(
        terminals=("p", "n", "cp", "cn"),
        ends=None,
        ideal=True,
        classes=None,
        limits=None,
        voltage_figures=None,
        spice_prefix="G",
        extracted_prefixes="",
        unit_passive=False,
        body=None,
    ),
    # A behavioural source's letter: the law of its resistance is no SPICE
    # switch's (circuit.proto's `Switch`).
    "switch": Facts(
        terminals=("a", "b", "cp", "cn"),
        ends=("a", "b"),
        ideal=True,
        classes=None,
        limits=None,
        voltage_figures=None,
        spice_prefix="B",
        extracted_prefixes="",
        unit_passive=False,
        body=None,
    ),
}

IDEAL_KINDS = frozenset(k for k, facts in KINDS.items() if facts.ideal)


def kind(device: circuit_pb2.Device) -> Kind:
    """Returns the name of the device's kind, e.g. "mosfet"."""
    found = which(device)
    if found is None:
        raise ValueError(f"device {spelled(device.name)} has no kind")
    return found


def which(device: circuit_pb2.Device) -> Kind | None:
    """The name of the device's kind, or None where it has none, as a
    circuit that isn't valid may."""
    return cast(Kind | None, device.WhichOneof("kind"))


def is_ideal(device: circuit_pb2.Device) -> bool:
    """Whether the device is an ideal element, allowed only in testbenches."""
    return KINDS[kind(device)].ideal


def terminals(device: circuit_pb2.Device) -> list[tuple[str, str]]:
    """Returns (terminal name, net) pairs, in the order of a SPICE card's nodes."""
    device_kind = kind(device)
    message = getattr(device, device_kind)
    return [(name, getattr(message, name)) for name in KINDS[device_kind].terminals]
