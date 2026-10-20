"""Canonical form and content hashes of circuits.

A canonical Package has every unordered repeated field sorted, so that two
packages describing the same circuit serialize to the same bytes. Order that
carries meaning is kept: the order of a module's ports (the SPICE pin order) and
of the points of a piecewise linear waveform.
"""

from __future__ import annotations

import hashlib
from collections.abc import Mapping, Sequence

from ic.ledare.circuit import circuit_pb2, electrical, symmetry


def _serialize(message: circuit_pb2.Constraint) -> bytes:
    return message.SerializeToString(deterministic=True)


def _mirror_requirements(
    values: Sequence[circuit_pb2.MirrorParasitics],
    modules: Mapping[str, circuit_pb2.Module],
    name: str,
) -> list[circuit_pb2.Constraint]:
    """Union scopes, retaining only exceptions no contributing declaration covers."""
    declarations: dict[
        str, list[tuple[set[str] | None, dict[electrical.NetPair, frozenset[str]]]]
    ] = {}
    invalid: dict[bytes, circuit_pb2.Constraint] = {}
    for value in values:
        constraint = circuit_pb2.Constraint(mirror_parasitics=value)
        # Invalid declarations must survive even beside unrestricted equality.
        if (not value.capacitance and not value.resistance) or set(value.nets) - set(
            modules[name].netlist.nets
        ):
            invalid[_serialize(constraint)] = constraint
            continue
        try:
            excluded = electrical.exclusions(value, modules, name)
        except (electrical.ExclusionError, symmetry.SymmetryError, KeyError):
            invalid[_serialize(constraint)] = constraint
            continue
        for property in ("capacitance", "resistance"):
            if getattr(value, property):
                declarations.setdefault(property, []).append(
                    (
                        set(value.nets) if value.nets else None,
                        excluded if property == "capacitance" else {},
                    )
                )
    combined: dict[
        tuple[tuple[str, ...], tuple[electrical.NetPair, ...]],
        circuit_pb2.MirrorParasitics,
    ] = {}
    for property, contributions in declarations.items():
        scope = (
            ()
            if any(nets is None for nets, _ in contributions)
            else tuple(sorted({net for nets, _ in contributions for net in nets or ()}))
        )
        candidates = {
            pair: nets
            for _, excluded in contributions
            for pair, nets in excluded.items()
        }
        excluded = tuple(
            sorted(
                pair
                for pair, nets in candidates.items()
                if not any(
                    (selected is None or nets.intersection(selected))
                    and pair not in exceptions
                    for selected, exceptions in contributions
                )
            )
        )
        value = combined.setdefault(
            (scope, excluded),
            circuit_pb2.MirrorParasitics(
                nets=scope,
                exclude_capacitances=[
                    circuit_pb2.NetPair(a=a, b=b) for a, b in excluded
                ],
            ),
        )
        setattr(value, property, True)
    return [
        *invalid.values(),
        *(
            circuit_pb2.Constraint(mirror_parasitics=value)
            for value in combined.values()
        ),
    ]


def canonicalize(package: circuit_pb2.Package) -> circuit_pb2.Package:
    """Returns a canonical copy of `package`."""
    result = circuit_pb2.Package()
    result.CopyFrom(package)
    result.modules.sort(key=lambda module: module.name)
    mirrors: dict[str, list[circuit_pb2.MirrorParasitics]] = {}
    for module in result.modules:
        if module.WhichOneof("body") != "netlist":
            continue
        netlist = module.netlist
        netlist.nets.sort()
        netlist.instances.sort(key=lambda instance: instance.name)
        for instance in netlist.instances:
            instance.connections.sort(key=lambda connection: connection.port)
        netlist.devices.sort(key=lambda device: device.name)
        groups: dict[tuple[str, ...], circuit_pb2.MatchGroup] = {}
        others: dict[bytes, circuit_pb2.Constraint] = {}
        for constraint in netlist.constraints:
            kind = constraint.WhichOneof("kind")
            if kind == "match":
                value = constraint.match
                members = tuple(sorted(value.members))
                if not value.geometry and not value.electrical:
                    others[_serialize(constraint)] = constraint
                    continue
                group = groups.setdefault(
                    members, circuit_pb2.MatchGroup(members=members)
                )
                group.geometry.extend(value.geometry)
                group.electrical.extend(value.electrical)
            elif kind == "mirror_parasitics":
                value = circuit_pb2.MirrorParasitics()
                value.CopyFrom(constraint.mirror_parasitics)
                mirrors.setdefault(module.name, []).append(value)
            else:
                if kind in ("symmetry", "mirrored"):
                    pair = getattr(constraint, kind)
                    pair.a, pair.b = sorted((pair.a, pair.b))
                others[_serialize(constraint)] = constraint
        del netlist.constraints[:]
        netlist.constraints.extend(others.values())
        for group in groups.values():
            geometry, electrical = (
                sorted(set(group.geometry)),
                sorted(set(group.electrical)),
            )
            del group.geometry[:]
            del group.electrical[:]
            group.geometry.extend(geometry)
            group.electrical.extend(electrical)
            netlist.constraints.add(match=group)
        netlist.constraints.sort(key=_serialize)
    # Structural declarations in every child must be normalized before resolving
    # an exclusion's mirror side, independently of module ordering.
    modules = {module.name: module for module in result.modules}
    for name, values in mirrors.items():
        constraints = modules[name].netlist.constraints
        constraints.extend(_mirror_requirements(values, modules, name))
        constraints.sort(key=_serialize)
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
