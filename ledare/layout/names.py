# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The schematic's net names in extracted netlists, and the check that they
are right.

A layout labels every net with its schematic name (see `gds.py`), so
the netlist extracted from it names nets as the schematic does. In a flat
extraction, a net inside a block that the layout places is named with the
path of its instances (`inside`), and the references to blocks carry their
instance names in the GDS, as property `INSTANCE_NAME_PROPERTY`.

A label is a claim that a wire is on a net, and nothing else checks it: LVS
compares the circuits' connections, not the names of their nets. `check`
compares each device of an extracted netlist with the schematic's devices by
the names of the nets on its terminals, so a label on the wrong wire, or a
net without a label, is an error. A layout may also draw dummy transistors,
which its cells report and the schematic doesn't have (see `dummies.py`):
`check` takes an extracted device on a reported dummy's nets as that dummy
(`dummy_devices`).
"""

from __future__ import annotations

import re
from collections.abc import (
    Callable,
    Collection,
    Iterable,
    Iterator,
    Mapping,
    Sequence,
)
from dataclasses import dataclass, replace

from ledare.circuit import circuit_pb2, devices, external_spice
from ledare.circuit.external_spice import Spice

# The GDS property of a reference that names the instance; Magic reads it as
# the instance's name.
INSTANCE_NAME_PROPERTY = 61

# The GDS property that marks a label as naming a net, not a pin, and its
# value. Magic ignores it.
NET_LABEL_PROPERTY = 1
NET_LABEL = "net"

# Nodes of a net's resistor network are named after it: "y.n3", "M1.d.t2".
_NETWORK_NODE = re.compile(r"^(.*)\.[a-z]\d+$", re.ASCII)


def inside(instance: str, name: str) -> str:
    """The name in a flat netlist of net or device `name` of instance
    `instance`: `XX1.mid` for net `mid` of `X1`. It is what ngspice names it
    when it flattens the schematic, where instance X1 is subcircuit XX1, so a
    probe of `DUT.X1.mid` finds it before and after layout."""
    return f"X{instance}.{name}"


def flat_name(path: str, name: str) -> str:
    """The name in a flat netlist of net or device `name` of the cell placed
    at `path`, a path of instances as `Cell.flat` names it ("X1/X3"; "" for
    the top's own): `inside` over each instance, "XX1.XX3.M1". Reports name
    it by its path, "X1/X3/M1", which reads better."""
    for instance in reversed(path.split("/") if path else []):
        name = inside(instance, name)
    return name


class NamesError(ValueError):
    """An extracted netlist doesn't name its nets as the schematic does."""


def net(node: str, nets: Collection[str]) -> str:
    """The net of a node of an extracted netlist whose nets are `nets`: the
    node, if it is one of them, or the net whose resistor network it is a
    node of ("M1.d" for "M1.d.t2"). The net is checked against `nets` first,
    as a net's name may end like a network node's (`XX1.n2`)."""
    if node in nets:
        return node
    match = _NETWORK_NODE.match(node)
    return match[1] if match else node


@dataclass(frozen=True)
class Device:
    """A device of a flat netlist: its name (with the path of instances it
    is in, in the schematic), its cell and the nets of its terminals, in
    SPICE pin order."""

    name: str
    cell: str
    nets: tuple[str, ...]
    # In an extracted netlist, the nodes of the terminals, which are nodes of
    # the nets' resistor networks ("M1.d.t2").
    nodes: tuple[str, ...] = ()

    def key(
        self, mosfets: frozenset[str], diodes: frozenset[str] = frozenset()
    ) -> tuple[object, ...]:
        """What the device is, by its cell and the nets of its terminals:
        for a MOSFET, whose source and drain can be either way round, its
        gate, bulk and the two of them; for a diode, of a cell of `diodes`,
        its anode and its cathode in order, as a diode the other way round
        is another circuit (`devices.KINDS`' `ends`, none of a diode's); for
        other devices, their two ends either way round and the rest in
        order."""
        if self.cell in mosfets and len(self.nets) == 4:
            d, g, s, b = self.nets
            return (self.cell, g, b, frozenset((d, s)))
        if self.cell in diodes:
            return (self.cell, *self.nets)
        # A resistor's or capacitor's ends, either way round, and its body.
        return (self.cell, frozenset(self.nets[:2]), *self.nets[2:])

    def describe(self) -> str:
        return f"{self.cell} on {' '.join(self.nets)}"


def schematic_devices(package: circuit_pb2.Package) -> list[Device]:
    """The devices of `package`'s top module and of the modules it
    instantiates, with the flat netlist's names of their nets."""
    return _flat(package, lambda module: module.netlist.devices)


def dummy_devices(
    package: circuit_pb2.Package,
    dummies: Mapping[str, Sequence[circuit_pb2.Device]],
) -> list[Device]:
    """The dummies that the cells of `package`'s top module and of the
    modules it instantiates report (`dummies`, by module, as
    `dummies.by_module` gives them), with the flat netlist's names of their
    nets, as `schematic_devices` gives the schematic's devices."""
    return _flat(package, lambda module: dummies.get(module.name, ()))


def _flat(
    package: circuit_pb2.Package,
    devices_of: Callable[[circuit_pb2.Module], Iterable[circuit_pb2.Device]],
) -> list[Device]:
    """The devices that `devices_of` gives of `package`'s top module and of
    the modules it instantiates, with the flat netlist's names of their
    nets."""
    modules = {module.name: module for module in package.modules}

    def walk(
        module: circuit_pb2.Module,
        path: Callable[[str], str],
        outer: Mapping[str, str],
    ) -> Iterator[Device]:
        """The devices of `module`, whose nets are `outer`'s (its ports) or
        named `path(net)`."""

        def flat(net: str) -> str:
            return outer.get(net, path(net))

        if module.WhichOneof("body") != "netlist":
            raise NamesError(f"{module.name} has no netlist")
        for device in devices_of(module):
            cell = getattr(device, devices.kind(device)).cell
            yield Device(
                path(device.name),
                cell,
                tuple(flat(n) for _, n in devices.terminals(device)),
            )
        for instance in module.netlist.instances:
            yield from walk(
                modules[instance.module],
                lambda name, i=instance.name: path(inside(i, name)),
                {c.port: flat(c.net) for c in instance.connections},
            )

    top = modules[package.top]
    return list(
        walk(top, lambda name: name, {port.name: port.name for port in top.ports})
    )


def flat_nets(package: circuit_pb2.Package) -> frozenset[str]:
    """The nets of the flat netlist of `package`'s top module (see
    `inside`)."""
    top = next(m for m in package.modules if m.name == package.top)
    return frozenset(
        {n for device in schematic_devices(package) for n in device.nets}
        | set(top.netlist.nets)
    )


# The letters that a device's name begins with in an extracted netlist, of
# every kind of device: a subcircuit's, a MOSFET's and a diode's, where
# the resistors and capacitors that it writes as elements are parasitics.
_EXTRACTED_PREFIXES = "".join(
    sorted({p for facts in devices.KINDS.values() for p in facts.extracted_prefixes})
)


def extracted_devices(spice: Spice, nets: Collection[str]) -> list[Device]:
    """The devices (not resistors or capacitors) of an extracted netlist,
    parsed (ledare/circuit/external_spice.py), whose nets are `nets`,
    with the nets of their terminals: its subcircuits, MOSFETs and
    diodes."""
    return [
        Device(
            card.name, card.cell, tuple(net(n, nets) for n in card.nodes), card.nodes
        )
        for card in spice.cards
        if card.kind in _EXTRACTED_PREFIXES
    ]


def capacitors(spice: Spice) -> list[tuple[str, str, float]]:
    """The capacitors of an extracted netlist, parsed: their nodes, and
    femtofarads."""
    found: list[tuple[str, str, float]] = []
    for card in spice.cards:
        if card.kind == "C":
            a, b = card.nodes
            found.append((a, b, external_spice.number(card.value, -15)))
    return found


def mosfet_cells(package: circuit_pb2.Package) -> frozenset[str]:
    """The cells of the MOSFETs in `package`."""
    return frozenset(
        device.mosfet.cell
        for module in package.modules
        if module.WhichOneof("body") == "netlist"
        for device in module.netlist.devices
        if device.WhichOneof("kind") == "mosfet"
    )


def diode_cells(package: circuit_pb2.Package) -> frozenset[str]:
    """The cells of the diodes in `package`, whose terminals `Device.key`
    takes in order."""
    return frozenset(
        device.pdk_diode.cell
        for module in package.modules
        if module.WhichOneof("body") == "netlist"
        for device in module.netlist.devices
        if device.WhichOneof("kind") == "pdk_diode"
    )


def _by_key(package: circuit_pb2.Package) -> dict[tuple[object, ...], list[Device]]:
    """The schematic devices of `package`, by what they are (`Device.key`).
    Devices in parallel are one key."""
    mosfets, diodes = mosfet_cells(package), diode_cells(package)
    devices: dict[tuple[object, ...], list[Device]] = {}
    for device in schematic_devices(package):
        devices.setdefault(device.key(mosfets, diodes), []).append(device)
    return devices


def _extracted(
    spice: Spice, nets: Collection[str], cells: Mapping[str, str] | None
) -> list[Device]:
    """`extracted_devices`, with the schematic's cells for those that Magic
    extracts as `cells`' keys."""
    return [
        replace(device, cell=(cells or {}).get(device.cell, device.cell))
        for device in extracted_devices(spice, nets)
    ]


def matched(
    spice: Spice, package: circuit_pb2.Package, cells: Mapping[str, str] | None = None
) -> list[tuple[Device, list[Device]]]:
    """Each device of the extracted netlist `spice`, parsed, that is a device of
    `package`, with the schematic devices it can be: those on the same nets.
    (A schematic device with multipliers is several devices of the netlist,
    and devices in parallel can't be told apart.) `cells` are as for
    `check`."""
    mosfets, diodes = mosfet_cells(package), diode_cells(package)
    schematic = _by_key(package)
    return [
        (device, schematic[device.key(mosfets, diodes)])
        for device in _extracted(spice, flat_nets(package), cells)
        if device.key(mosfets, diodes) in schematic
    ]


def check(
    spice: Spice,
    package: circuit_pb2.Package,
    cells: Mapping[str, str] | None = None,
    dummies: Mapping[str, Sequence[circuit_pb2.Device]] | None = None,
) -> None:
    """Checks that the extracted netlist `spice`, parsed, of `package`'s top module
    names its nets as the schematic does: that each of its devices is a
    schematic device, or a dummy that the layout's cells report
    (`dummies`, by module, as `dummies.by_module` gives them), by its cell
    and the names of the nets on its terminals, and that each schematic
    device and each dummy is in it. `cells` maps the cells Magic extracts
    devices as to the schematic's, where they differ
    (`CapacitorClass.extracted_cell` in pdk.proto)."""
    mosfets, diodes = mosfet_cells(package), diode_cells(package)
    expected = _by_key(package)
    # A dummy is of the cell of the device beside it, one of the package's
    # MOSFETs'.
    drawn: dict[tuple[object, ...], list[Device]] = {}
    for device in dummy_devices(package, dummies or {}):
        drawn.setdefault(device.key(mosfets, diodes), []).append(device)
    nets = flat_nets(package)
    extracted = _extracted(spice, nets, cells)
    problems: list[str] = []
    for device in extracted:
        unknown = sorted(set(device.nets) - nets)
        key = device.key(mosfets, diodes)
        if unknown:
            problems.append(
                f"{device.name} ({device.describe()}) is on "
                f"{', '.join(unknown)}, which the schematic has no net of: a net "
                "without a label, or one that is two pieces in the layout"
            )
        elif key not in expected and key not in drawn:
            what = "schematic device or dummy" if drawn else "schematic device"
            problems.append(
                f"{device.name} ({device.describe()}) is no {what}: a label names "
                "the wrong net"
            )
    found = {device.key(mosfets, diodes) for device in extracted}
    for key, group in [*expected.items(), *drawn.items()]:
        if key not in found:
            problems += [
                f"{device.name} ({device.describe()}) is not in the extracted "
                "netlist with these nets"
                for device in group
            ]
    if problems:
        raise NamesError(
            "the extracted netlist doesn't name its nets as the schematic does:\n"
            + "\n".join(problems)
        )
