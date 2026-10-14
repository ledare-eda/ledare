"""Canonical form and content hashes of circuits.

A canonical Package has every unordered repeated field sorted, so that two
packages describing the same circuit serialize to the same bytes. Order that
carries meaning is kept: the order of a module's ports (the SPICE pin order) and
of the points of a piecewise linear waveform.
"""

from __future__ import annotations

import hashlib

from ic.ledare.circuit import circuit_pb2


def _serialize(message: circuit_pb2.Constraint) -> bytes:
    return message.SerializeToString(deterministic=True)


def canonicalize(package: circuit_pb2.Package) -> circuit_pb2.Package:
    """Returns a canonical copy of `package`."""
    result = circuit_pb2.Package()
    result.CopyFrom(package)
    result.modules.sort(key=lambda module: module.name)
    for module in result.modules:
        if module.WhichOneof("body") != "netlist":
            continue
        netlist = module.netlist
        netlist.nets.sort()
        netlist.instances.sort(key=lambda instance: instance.name)
        for instance in netlist.instances:
            instance.connections.sort(key=lambda connection: connection.port)
        netlist.devices.sort(key=lambda device: device.name)
        for constraint in netlist.constraints:
            if constraint.WhichOneof("kind") == "match":
                constraint.match.members.sort()
        netlist.constraints.sort(key=_serialize)
    return result


def content_hash(package: circuit_pb2.Package) -> str:
    """Returns the SHA-256 of the canonical encoding of `package`, in hex."""
    encoded = canonicalize(package).SerializeToString(deterministic=True)
    return hashlib.sha256(encoded).hexdigest()


def closure(package: circuit_pb2.Package, name: str) -> circuit_pb2.Package:
    """Returns the package of module `name` and every module it instantiates.

    The result's `top` is `name`.
    """
    modules = {module.name: module for module in package.modules}
    needed: dict[str, circuit_pb2.Module] = {}
    pending = [name]
    while pending:
        current = pending.pop()
        if current in needed:
            continue
        if current not in modules:
            raise KeyError(f"no module named {current!r}")
        module = modules[current]
        needed[current] = module
        if module.WhichOneof("body") == "netlist":
            pending.extend(instance.module for instance in module.netlist.instances)
    result = circuit_pb2.Package(top=name)
    result.modules.extend(needed[key] for key in sorted(needed))
    return result


def module_hash(package: circuit_pb2.Package, name: str) -> str:
    """Returns the content hash of module `name` and everything it instantiates.

    The module's own name is not part of the hash, so the hash can be used to
    name the module. Two modules with equal hashes are interchangeable wherever
    they are used.
    """
    result = closure(package, name)
    result.top = ""
    for module in result.modules:
        if module.name == name:
            module.name = ""
    return content_hash(result)
