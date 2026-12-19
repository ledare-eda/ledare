# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Ordered port groups derived from a module's flat port list (`Port.group`)."""

from __future__ import annotations

from collections.abc import Sequence
from dataclasses import dataclass

from ledare.circuit import circuit_pb2
from ledare.literals import spelled


@dataclass(frozen=True)
class PortGroup:
    """One ordered port group from a module's flat port list."""

    name: str
    ports: tuple[circuit_pb2.Port, ...]


def of_ports(ports: Sequence[circuit_pb2.Port]) -> tuple[PortGroup, ...]:
    """Returns every declared port group in `ports`, in declaration order."""
    found: list[PortGroup] = []
    index = 0
    total = len(ports)
    while index < total:
        name = ports[index].group
        if not name:
            index += 1
            continue
        start = index
        while index < total and ports[index].group == name:
            index += 1
        found.append(PortGroup(name=name, ports=tuple(ports[start:index])))
    return tuple(found)


def groups(module: circuit_pb2.Module) -> tuple[PortGroup, ...]:
    """Returns every declared port group of `module`, in declaration order."""
    return of_ports(module.ports)


def names(ports: Sequence[circuit_pb2.Port]) -> tuple[str, ...]:
    """Returns the ordered group names declared in `ports`."""
    return tuple(group.name for group in of_ports(ports))


def find(
    ports: Sequence[circuit_pb2.Port], name: str
) -> tuple[circuit_pb2.Port, ...] | None:
    """Looks up the port group named `name` in `ports`, returning None if absent."""
    if not name:
        return None
    for group in of_ports(ports):
        if group.name == name:
            return group.ports
    return None


def lookup(
    ports: Sequence[circuit_pb2.Port], name: str
) -> tuple[circuit_pb2.Port, ...]:
    """Looks up the port group named `name` in `ports`, raising KeyError if absent."""
    found = find(ports, name)
    if found is not None:
        return found
    available = names(ports)
    if not available:
        raise KeyError(f"no port group {spelled(name)} (no port groups are declared)")
    listed = ", ".join(spelled(group) for group in available)
    raise KeyError(f"no port group {spelled(name)} (available port groups: {listed})")
