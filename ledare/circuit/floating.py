# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Floating gates: gates whose net no port of their module reaches through
MOSFET channels and resistors, so that nothing gives it a DC potential.

In a graph of a module's nets, each MOSFET's drain and source and each
resistor's ends are joined, and the module's ports are driven. A net with a
gate in a part of the graph that no port is in floats: only capacitors, if
anything, set it, and in processing it collects charge with nothing to
drain it. A switch that is off is still a path: a node sampled through it
is defined while the switch conducts.

A module is checked with the modules that it places, which join their
ports as their own channels and resistors do: so a parent finds a child's
gate that the parent's wiring leaves floating, such as an input that only
a capacitor feeds.

The check can't see through a module whose body is SPICE text, such as an
extracted layout: it joins all of the module's ports, the most that what
it holds could join, as it makes no potential of its own. So a parent's
gate fed only through such a child passes wherever another of the child's
ports reaches one of the parent's, as its supplies always do: the check
finds no floating gate behind SPICE text. Seeing through it would take
the reach of the schematic that the text was extracted from, which
`extracted.block` holds (`Block.schematic`) but a package doesn't; no
manufacturable module places one yet.

See docs/internal/decisions/schematics.md, "A gate needs a path to a port
through channels and resistors", and proposals/done/signoff.md, "Floating
gates".
"""

from __future__ import annotations

from collections import defaultdict
from collections.abc import Mapping
from dataclasses import dataclass
from typing import assert_never

from ledare.circuit import circuit_pb2, devices


@dataclass(frozen=True)
class _Reach:
    """What a module's channels and resistors join, as a parent sees it."""

    # The module's ports, in the groups that they join, each with the
    # gates on the group's nets, by their paths in the module ("M1",
    # "X1/M2").
    groups: tuple[tuple[tuple[str, ...], tuple[str, ...]], ...]
    # The nets that no port reaches, with gates on them, each with those
    # gates.
    floating: tuple[tuple[tuple[str, ...], tuple[str, ...]], ...]


class _Sets:
    """Union-find over names."""

    def __init__(self) -> None:
        self._parent: dict[str, str] = {}

    def find(self, a: str) -> str:
        self._parent.setdefault(a, a)
        while self._parent[a] != a:
            self._parent[a] = self._parent[self._parent[a]]
            a = self._parent[a]
        return a

    def union(self, a: str, b: str) -> None:
        a, b = self.find(a), self.find(b)
        if a != b:
            self._parent[max(a, b)] = min(a, b)


def _reach(
    module: circuit_pb2.Module,
    modules: Mapping[str, circuit_pb2.Module],
    found: dict[str, _Reach],
) -> _Reach:
    """`module`'s reach, from those of the modules that it places, which
    `found` keeps by name."""
    known = found.get(module.name)
    if known is not None:
        return known
    ports = tuple(port.name for port in module.ports)
    if module.WhichOneof("body") != "netlist":
        reach = _Reach(((ports, ()),) if ports else (), ())
        found[module.name] = reach
        return reach
    sets = _Sets()
    for net in module.netlist.nets:
        sets.find(net)
    gates: dict[str, list[str]] = defaultdict(list)
    for device in module.netlist.devices:
        if device.WhichOneof("kind") is None:
            continue
        # The terminals that a DC current flows between, and a MOSFET's gate.
        kind = devices.kind(device)
        match kind:
            case "mosfet":
                sets.union(device.mosfet.d, device.mosfet.s)
                gates[device.mosfet.g].append(device.name)
            case "pdk_resistor":
                sets.union(device.pdk_resistor.a, device.pdk_resistor.b)
            case (
                "pdk_capacitor"
                | "pdk_diode"
                | "ideal_resistor"
                | "ideal_capacitor"
                | "ideal_inductor"
                | "voltage_source"
                | "current_source"
                | "vcvs"
                | "vccs"
            ):
                pass
            # A switch is a testbench's, and `gates` reads manufacturable
            # modules alone, which place no testbench: no switch is a path.
            case "switch":
                pass
            case _:
                assert_never(kind)
    for instance in module.netlist.instances:
        nets = {c.port: c.net for c in instance.connections}
        child = _reach(modules[instance.module], modules, found)
        for joined, on in child.groups:
            first = nets[joined[0]]
            for port in joined[1:]:
                sets.union(first, nets[port])
            if on:
                gates[first] += [f"{instance.name}/{gate}" for gate in on]
    groups: dict[str, list[str]] = defaultdict(list)
    for port in ports:
        groups[sets.find(port)].append(port)
    on_group: dict[str, list[str]] = defaultdict(list)
    floating: dict[str, list[str]] = defaultdict(list)
    for net, on in gates.items():
        root = sets.find(net)
        if root in groups:
            on_group[root] += on
        else:
            floating[root].append(net)
    reach = _Reach(
        tuple(
            (tuple(joined), tuple(sorted(on_group[root])))
            for root, joined in groups.items()
        ),
        tuple(
            (
                tuple(sorted(nets)),
                tuple(sorted(gate for net in nets for gate in gates[net])),
            )
            for nets in sorted(sorted(nets) for nets in floating.values())
        ),
    )
    found[module.name] = reach
    return reach


def _listed(items: tuple[str, ...]) -> str:
    """`items` as a list in words: "a", "a and b", "a, b and c"."""
    return items[0] if len(items) == 1 else f"{', '.join(items[:-1])} and {items[-1]}"


def gates(modules: Mapping[str, circuit_pb2.Module]) -> list[str]:
    """The floating gates of each manufacturable module of `modules`, a
    problem for each part of its circuit that has gates and no port, naming
    the module, the nets and the gates on them. `modules` is a valid
    package's: every module that one places is among them, and none places
    itself."""
    found: dict[str, _Reach] = {}
    problems: list[str] = []
    for module in modules.values():
        if module.kind != circuit_pb2.Module.MANUFACTURABLE:
            continue
        portless = "" if module.ports else "the module has no ports, so "
        for nets, on in _reach(module, modules, found).floating:
            problems.append(
                f"{module.name}: {portless}no port reaches "
                f"net{'s' if len(nets) > 1 else ''} {_listed(nets)} through "
                f"MOSFET channels or resistors, "
                f"{'and' if portless else 'so'} the "
                f"gate{'s' if len(on) > 1 else ''} of {_listed(on)} on "
                f"{'it' if len(nets) == 1 else 'them'} "
                f"float{'' if len(on) > 1 else 's'}"
            )
    return problems
