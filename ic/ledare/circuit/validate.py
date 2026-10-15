"""Checks the rules of circuit.proto that the schema itself cannot express."""

from __future__ import annotations

import re
from collections.abc import Iterable

from ic.ledare.circuit import circuit_pb2, devices, symmetry

# Module, instance and device names: identifiers that are also valid in SPICE.
_NAME = re.compile(r"^[A-Za-z_][A-Za-z0-9_]*$")
# Module names also start with a letter: they name a layout's cells, and
# Magic's netlists rename cells that start with "_" (to "x_..."), so that LVS
# and extraction no longer find them.
_MODULE = re.compile(r"^[A-Za-z][A-Za-z0-9_]*$")
# Net names may also contain dots and brackets, e.g. generated "M1.d" or "d[3]".
_NET = re.compile(r"^[A-Za-z_][A-Za-z0-9_.\[\]]*$")


class CircuitError(ValueError):
    """A circuit breaks one or more rules. `problems` lists them all."""

    def __init__(self, problems: list[str]) -> None:
        super().__init__("invalid circuit:\n  " + "\n  ".join(problems))
        self.problems = problems


def _duplicates(names: Iterable[str]) -> list[str]:
    seen: set[str] = set()
    duplicates: list[str] = []
    for name in names:
        if name in seen and name not in duplicates:
            duplicates.append(name)
        seen.add(name)
    return duplicates


def _check_geometry(where: str, values: dict[str, int], problems: list[str]) -> None:
    for field, value in values.items():
        if value <= 0:
            problems.append(f"{where}: {field} must be positive, got {value}")


def _check_device(where: str, device: circuit_pb2.Device, problems: list[str]) -> None:
    kind = device.WhichOneof("kind")
    if kind == "mosfet":
        mosfet = device.mosfet
        if mosfet.polarity == circuit_pb2.POLARITY_UNSPECIFIED:
            problems.append(f"{where}: polarity is unspecified")
        if not mosfet.cell:
            problems.append(f"{where}: cell is empty")
        _check_geometry(
            where,
            {
                "finger_width_nm": mosfet.finger_width_nm,
                "length_nm": mosfet.length_nm,
                "fingers": mosfet.fingers,
                "multiplier": mosfet.multiplier,
            },
            problems,
        )
    elif kind in ("pdk_resistor", "pdk_capacitor"):
        message = getattr(device, kind)
        if not message.cell:
            problems.append(f"{where}: cell is empty")
        _check_geometry(
            where,
            {
                "width_nm": message.width_nm,
                "length_nm": message.length_nm,
                "multiplier": message.multiplier,
            },
            problems,
        )
    elif kind == "ideal_resistor":
        if device.ideal_resistor.ohms <= 0:
            problems.append(f"{where}: resistance must be positive")
    elif kind == "ideal_capacitor":
        if device.ideal_capacitor.farads < 0:
            problems.append(f"{where}: capacitance must not be negative")
    elif kind == "ideal_inductor":
        if device.ideal_inductor.henries <= 0:
            problems.append(f"{where}: inductance must be positive")
    elif kind in ("voltage_source", "current_source"):
        value = getattr(device, kind).value
        if value.WhichOneof("transient") == "pwl":
            times = [point.time_s for point in value.pwl.points]
            if not times or any(b < a for a, b in zip(times, times[1:])):
                problems.append(f"{where}: PWL times must be non-empty and sorted")


def _check_netlist(
    module: circuit_pb2.Module,
    modules: dict[str, circuit_pb2.Module],
    problems: list[str],
) -> None:
    netlist = module.netlist
    name = module.name
    nets = set(netlist.nets)
    for net in _duplicates(netlist.nets):
        problems.append(f"{name}: net {net!r} is declared more than once")
    for net in netlist.nets:
        if not _NET.match(net):
            problems.append(f"{name}: invalid net name {net!r}")
    for port in module.ports:
        if port.name not in nets:
            problems.append(f"{name}: port {port.name!r} has no net")

    element_names = [i.name for i in netlist.instances] + [
        d.name for d in netlist.devices
    ]
    for duplicate in _duplicates(element_names):
        problems.append(f"{name}: {duplicate!r} is defined more than once")
    for element in element_names:
        if not _NAME.match(element):
            problems.append(f"{name}: invalid instance or device name {element!r}")

    for instance in netlist.instances:
        where = f"{name}/{instance.name}"
        target = modules.get(instance.module)
        if target is None:
            problems.append(f"{where}: no module named {instance.module!r}")
            continue
        if (
            module.kind == circuit_pb2.Module.MANUFACTURABLE
            and target.kind != circuit_pb2.Module.MANUFACTURABLE
        ):
            problems.append(
                f"{where}: manufacturable module instantiates non-manufacturable "
                f"module {target.name!r}"
            )
        ports = [port.name for port in target.ports]
        connected = [connection.port for connection in instance.connections]
        for duplicate in _duplicates(connected):
            problems.append(f"{where}: port {duplicate!r} is connected more than once")
        for port in ports:
            if port not in connected:
                problems.append(f"{where}: port {port!r} is not connected")
        for connection in instance.connections:
            if connection.port not in ports:
                problems.append(
                    f"{where}: module {target.name!r} has no port {connection.port!r}"
                )
            if connection.net not in nets:
                problems.append(f"{where}: undeclared net {connection.net!r}")

    for device in netlist.devices:
        where = f"{name}/{device.name}"
        if device.WhichOneof("kind") is None:
            problems.append(f"{where}: device has no kind")
            continue
        if module.kind == circuit_pb2.Module.MANUFACTURABLE and devices.is_ideal(
            device
        ):
            problems.append(
                f"{where}: ideal {devices.kind(device)} in a manufacturable module"
            )
        for terminal, net in devices.terminals(device):
            if net not in nets:
                problems.append(
                    f"{where}: terminal {terminal} on undeclared net {net!r}"
                )
        _check_device(where, device, problems)

    members = set(element_names)
    for constraint in netlist.constraints:
        kind = constraint.WhichOneof("kind")
        if kind == "match":
            referenced = list(constraint.match.members)
            if len(referenced) < 2:
                problems.append(f"{name}: a match group needs at least two members")
        elif kind == "symmetry":
            referenced = [constraint.symmetry.a, constraint.symmetry.b]
        elif kind == "matched":
            referenced = [constraint.matched.a, constraint.matched.b]
        else:
            problems.append(f"{name}: constraint has no kind")
            continue
        for member in referenced:
            if member not in members:
                problems.append(f"{name}: constraint refers to unknown {member!r}")


def _check_cycles(modules: dict[str, circuit_pb2.Module], problems: list[str]) -> None:
    state: dict[str, str] = {}

    def visit(name: str, path: list[str]) -> None:
        if state.get(name) == "done":
            return
        if state.get(name) == "visiting":
            problems.append("instantiation cycle: " + " -> ".join([*path, name]))
            return
        state[name] = "visiting"
        module = modules[name]
        if module.WhichOneof("body") == "netlist":
            for instance in module.netlist.instances:
                if instance.module in modules:
                    visit(instance.module, [*path, name])
        state[name] = "done"

    for name in modules:
        visit(name, [])


def problems(package: circuit_pb2.Package) -> list[str]:
    """Returns every rule `package` breaks; empty if it is valid."""
    found: list[str] = []
    for duplicate in _duplicates(module.name for module in package.modules):
        found.append(f"module {duplicate!r} is defined more than once")
    modules = {module.name: module for module in package.modules}
    if package.top and package.top not in modules:
        found.append(f"top module {package.top!r} is not defined")

    for module in package.modules:
        if not _MODULE.match(module.name):
            found.append(
                f"invalid module name {module.name!r} (names start with a letter)"
            )
        if module.kind == circuit_pb2.Module.KIND_UNSPECIFIED:
            found.append(f"{module.name}: kind is unspecified")
        for duplicate in _duplicates(port.name for port in module.ports):
            found.append(
                f"{module.name}: port {duplicate!r} is declared more than once"
            )
        body = module.WhichOneof("body")
        if body == "netlist":
            _check_netlist(module, modules, found)
        elif body == "external_spice":
            if not module.external_spice.subckt:
                found.append(f"{module.name}: external SPICE module names no subckt")
        else:
            found.append(f"{module.name}: module has no body")

    _check_cycles(modules, found)
    if not found:
        for module in package.modules:
            if any(
                c.WhichOneof("kind") in ("symmetry", "matched")
                for c in module.netlist.constraints
            ):
                # Symmetric pairs must be a symmetry of the circuit, and
                # matched pairs alike, but in no symmetry (see
                # symmetry.partial).
                try:
                    symmetry.partial(modules, module.name)
                except symmetry.SymmetryError as error:
                    found.append(str(error))
    return found


def validate(package: circuit_pb2.Package) -> None:
    """Raises CircuitError if `package` breaks any rule."""
    found = problems(package)
    if found:
        raise CircuitError(found)
