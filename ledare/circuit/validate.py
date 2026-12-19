# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Checks the rules of circuit.proto that the schema itself cannot express."""

from __future__ import annotations

import math
import re
import string
from collections.abc import Iterable
from typing import assert_never

from ledare.circuit import circuit_pb2, devices, electrical, floating, symmetry
from ledare.circuit import intents as circuit_intents
from ledare.literals import spelled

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


# ASCII's upper-case letters to its lower-case ones, as SPICE folds a name:
# names are ASCII, and a name that isn't is refused as invalid all the same.
_ASCII_LOWER = str.maketrans(string.ascii_uppercase, string.ascii_lowercase)


def _extracted_device_name(net: str) -> str | None:
    """`net`'s first name, before its first `.`, where it is one that
    Magic's extraction gives a device, `X` and a number as Magic prints it,
    without a leading zero, in any case, as `x2` and `X1.y` begin, and not
    `x01`. The extraction names a net's nodes `<net>.t0`,
    `<net>.n1`, which ngspice reads as nodes inside the device of that
    name."""
    first = net.split(".", 1)[0]
    digits = first[1:]
    if (
        first[:1] in ("x", "X")
        and digits != ""
        and all(c in string.digits for c in digits)
        and (digits == "0" or not digits.startswith("0"))
    ):
        return first
    return None


def _case_clashes(names: Iterable[str]) -> list[tuple[str, str]]:
    """Each of `names` that differs from an earlier one only in ASCII case,
    once, after the first of its spellings: SPICE reads the two as one."""
    first: dict[str, str] = {}
    clashing: set[str] = set()
    clashes: list[tuple[str, str]] = []
    for name in names:
        earlier = first.setdefault(name.translate(_ASCII_LOWER), name)
        if earlier != name and name not in clashing:
            clashing.add(name)
            clashes.append((earlier, name))
    return clashes


def _check_geometry(where: str, values: dict[str, int], problems: list[str]) -> None:
    for field, value in values.items():
        if value <= 0:
            problems.append(f"{where}: {field} must be positive, got {value}")


# A switch's values' bounds (circuit.proto's `Switch`): its resistances in
# ohms, its threshold's distance from 0 and its width in volts, and its width
# at least this fraction of its threshold's magnitude: conservative bounds,
# past which ngspice's deck of a switch was measured to go wrong
# (decisions/netlists_and_simulation.md, "A switch's law and its values'
# bounds are the circuit's, ...").
_SWITCH_LEAST_OHMS = 1e-6
_SWITCH_MOST_OHMS = 1e15
_SWITCH_MOST_THRESHOLD = 1e6
_SWITCH_LEAST_WIDTH = 1e-9
_SWITCH_MOST_WIDTH = 1e6
_SWITCH_LEAST_RELATIVE_WIDTH = 1e-9


def _check_switch(where: str, switch: circuit_pb2.Switch, problems: list[str]) -> None:
    """The problems of a switch's values: one that isn't finite, and then
    each bound that a finite one breaks."""
    values = {
        "on resistance": switch.on,
        "off resistance": switch.off,
        "threshold": switch.threshold,
        "width": switch.width,
    }
    infinite = [
        (name, value) for name, value in values.items() if not math.isfinite(value)
    ]
    for name, value in infinite:
        problems.append(f"{where}: {name} must be finite, got {value!r}")
    if infinite:
        return
    for name, value in (("on resistance", switch.on), ("off resistance", switch.off)):
        if not _SWITCH_LEAST_OHMS <= value <= _SWITCH_MOST_OHMS:
            problems.append(
                f"{where}: {name} must be from 1e-6 ohm to 1e15 ohm, got {value!r}"
            )
    if switch.off < 2 * switch.on:
        problems.append(
            f"{where}: off resistance must be at least twice the on resistance, "
            f"got {switch.off!r} and {switch.on!r}"
        )
    if abs(switch.threshold) > _SWITCH_MOST_THRESHOLD:
        problems.append(
            f"{where}: threshold must be within 1e6 V of 0, got {switch.threshold!r}"
        )
    if not _SWITCH_LEAST_WIDTH <= switch.width <= _SWITCH_MOST_WIDTH:
        problems.append(
            f"{where}: width must be from 1e-9 V to 1e6 V, got {switch.width!r}"
        )
    if switch.width < _SWITCH_LEAST_RELATIVE_WIDTH * abs(switch.threshold):
        problems.append(
            f"{where}: width must be at least 1e-9 of the threshold's magnitude, "
            f"got {switch.width!r} for a threshold of {switch.threshold!r}"
        )


def _check_device(where: str, device: circuit_pb2.Device, problems: list[str]) -> None:
    kind = devices.kind(device)
    match kind:
        case "mosfet":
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
        case "pdk_resistor" | "pdk_capacitor":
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
        case "pdk_diode":
            diode = device.pdk_diode
            if not diode.cell:
                problems.append(f"{where}: cell is empty")
            _check_geometry(
                where,
                {"width_nm": diode.width_nm, "length_nm": diode.length_nm},
                problems,
            )
        case "ideal_resistor":
            if device.ideal_resistor.ohms <= 0:
                problems.append(f"{where}: resistance must be positive")
        case "ideal_capacitor":
            if device.ideal_capacitor.farads < 0:
                problems.append(f"{where}: capacitance must not be negative")
        case "ideal_inductor":
            if device.ideal_inductor.henries <= 0:
                problems.append(f"{where}: inductance must be positive")
        case "voltage_source" | "current_source":
            value = getattr(device, kind).value
            if value.WhichOneof("transient") == "pwl":
                times = [point.time_s for point in value.pwl.points]
                if not times or any(b < a for a, b in zip(times, times[1:])):
                    problems.append(f"{where}: PWL times must be non-empty and sorted")
        case "vcvs" | "vccs":
            pass
        case "switch":
            _check_switch(where, device.switch, problems)
        case _:
            assert_never(kind)


def _label(members: Iterable[str]) -> str:
    """A matched group's name, as a reference names one: its members joined
    by "+", e.g. "M1+M2"."""
    return "+".join(members)


def _matchable(kind: devices.Kind) -> str | None:
    """What a matched group's member of `kind` is, as problems name it; None
    where a group's member may not be of `kind`. A member may also be an
    instance, of one module."""
    match kind:
        case "mosfet":
            return "a MOSFET"
        case "pdk_resistor":
            return "a PDK resistor"
        case "pdk_capacitor":
            return "a PDK capacitor"
        case (
            "pdk_diode"
            | "ideal_resistor"
            | "ideal_capacitor"
            | "ideal_inductor"
            | "voltage_source"
            | "current_source"
            | "vcvs"
            | "vccs"
            | "switch"
        ):
            return None
        case _:
            assert_never(kind)


def _unit(device: circuit_pb2.Device) -> dict[str, str]:
    """What the members of a matched group share, as problems name it: one
    unit, so that a member is a whole number of them (a MOSFET's fingers
    times its multiplier, a resistor's or capacitor's multiplier)."""
    kind = devices.kind(device)
    match kind:
        case "mosfet":
            m = device.mosfet
            return {
                "polarity": circuit_pb2.Polarity.Name(m.polarity),
                "cell": m.cell,
                "finger width": f"{m.finger_width_nm} nm",
                "length": f"{m.length_nm} nm",
            }
        case "pdk_resistor" | "pdk_capacitor":
            passive = getattr(device, kind)
            return {
                "cell": passive.cell,
                "width": f"{passive.width_nm} nm",
                "length": f"{passive.length_nm} nm",
            }
        case (
            "pdk_diode"
            | "ideal_resistor"
            | "ideal_capacitor"
            | "ideal_inductor"
            | "voltage_source"
            | "current_source"
            | "vcvs"
            | "vccs"
            | "switch"
        ):
            # `_check_group` takes no member of another kind (`_matchable`).
            raise ValueError(f"{device.name}, a {kind}, is of no matched group")
        case _:
            assert_never(kind)


def _check_group(
    module: circuit_pb2.Module, group: circuit_pb2.MatchGroup, problems: list[str]
) -> None:
    """The problems of a matched group of `module`: fewer than two members,
    a member named twice, no intents, members of more than one kind (MOSFETs,
    PDK resistors, PDK capacitors, or instances of one module), or of more
    than one unit. Unknown members are left to the caller."""
    name = module.name
    label = _label(group.members)
    where = f"{name}: matched group {label}"
    for member in _duplicates(group.members):
        problems.append(f"{where} names {member} more than once")
    if len(set(group.members)) < 2:
        problems.append(f"{name}: a matched group needs at least two members")
    if not group.geometry and not group.electrical:
        problems.append(f"{where} has no intents")
    for property in group.geometry:
        if property not in circuit_intents.GEOMETRY:
            problems.append(f"{where} has unknown geometric intent {property}")
    for property in group.electrical:
        if property not in circuit_intents.ELECTRICAL:
            problems.append(f"{where} has unknown electrical intent {property}")
    found = {d.name: d for d in module.netlist.devices}
    instances = {i.name: i.module for i in module.netlist.instances}
    # Each member's kind, as problems name it, and the first member of each.
    kinds: dict[str, str] = {}
    parts: list[circuit_pb2.Device] = []
    for member in dict.fromkeys(group.members):
        if member in instances:
            kinds.setdefault(f"an instance of {instances[member]}", member)
            continue
        device = found.get(member)
        if device is None or device.WhichOneof("kind") is None:
            continue
        kind = devices.kind(device)
        matchable = _matchable(kind)
        if matchable is None:
            what = kind.replace("_", " ")
            article = "an" if what[0] in "aeiou" else "a"
            problems.append(
                f"{where}: {member} is {article} {what}; a group's members are "
                "MOSFETs, PDK resistors, PDK capacitors or instances"
            )
            continue
        kinds.setdefault(matchable, member)
        parts.append(device)
    if len(kinds) > 1:
        each = ", ".join(f"{member} {kind}" for kind, member in kinds.items())
        problems.append(
            f"{where} has members of {len(kinds)} kinds: {each}; a group's "
            "members are of one kind, or instances of one module"
        )
        return
    # Each property of the unit, with the first member of each value.
    values: dict[str, dict[str, str]] = {}
    for device in parts:
        for field, value in _unit(device).items():
            values.setdefault(field, {}).setdefault(value, device.name)
    differences = [
        f"{field} "
        + " and ".join(f"{value} ({member})" for value, member in by.items())
        for field, by in values.items()
        if len(by) > 1
    ]
    if differences:
        problems.append(f"{where} isn't made of one unit: {'; '.join(differences)}")


def _width(mosfet: circuit_pb2.Mosfet) -> int:
    """A MOSFET's whole width in nm: its fingers' times their number and
    its multiplier."""
    return mosfet.finger_width_nm * mosfet.fingers * mosfet.multiplier


def _check_dummy_switch(
    module: circuit_pb2.Module, value: circuit_pb2.DummySwitch, problems: list[str]
) -> None:
    """The problems of a dummy switch of `module` (`DummySwitch` in
    circuit.proto): a ratio that isn't a positive fraction in lowest terms;
    a dummy or a switch that isn't a MOSFET, or that is the other; a dummy
    of another polarity, cell, length or bulk than its switch's; a node
    that isn't one of the switch's, or that is a supply or ground; a dummy
    whose drain and source aren't both on it; a switch whose gate isn't on
    a clock port with a stated complement, or a dummy whose gate isn't on
    that complement; and a dummy whose width isn't the ratio of its
    switch's. Unknown names are left to the caller."""
    where = (
        f"{module.name}: dummy switch {value.dummy} of {value.switch} on {value.node}"
    )
    ratio = circuit_intents.ratio(value)
    fraction = value.numerator > 0 and value.denominator > 0
    if not fraction:
        problems.append(f"{where}: its ratio, {ratio}, isn't positive")
    elif math.gcd(value.numerator, value.denominator) != 1:
        problems.append(f"{where}: its ratio, {ratio}, isn't in lowest terms")
    if value.dummy == value.switch:
        problems.append(f"{where}: a device can't be its own dummy switch")
        return
    named = {d.name: d for d in module.netlist.devices}
    instances = {i.name for i in module.netlist.instances}
    found: dict[str, circuit_pb2.Mosfet] = {}
    for role, name in (("dummy", value.dummy), ("switch", value.switch)):
        device = named.get(name)
        if device is not None and device.WhichOneof("kind") == "mosfet":
            found[role] = device.mosfet
        elif device is not None or name in instances:
            what = "an instance" if device is None else devices.kind(device)
            problems.append(f"{where}: the {role} {name} is {what}, not a MOSFET")
    if len(found) < 2:
        return
    dummy, switch = found["dummy"], found["switch"]
    differences = [
        f"{field} {a} ({value.dummy}) and {b} ({value.switch})"
        for field, a, b in (
            (
                "polarity",
                circuit_pb2.Polarity.Name(dummy.polarity),
                circuit_pb2.Polarity.Name(switch.polarity),
            ),
            ("cell", dummy.cell, switch.cell),
            ("length", f"{dummy.length_nm} nm", f"{switch.length_nm} nm"),
            ("bulk", dummy.b, switch.b),
        )
        if a != b
    ]
    if differences:
        problems.append(
            f"{where}: the dummy and its switch differ in {'; '.join(differences)}"
        )
    if value.node not in (switch.d, switch.s):
        problems.append(
            f"{where}: {value.node} is neither the switch's drain, {switch.d}, "
            f"nor its source, {switch.s}"
        )
    if dummy.d != value.node or dummy.s != value.node:
        problems.append(
            f"{where}: the dummy's drain and source are on {dummy.d} and "
            f"{dummy.s}, not both on {value.node}"
        )
    ports = {p.name: p for p in module.ports}
    node = ports.get(value.node)
    if node is not None and node.role in (
        circuit_pb2.Port.SUPPLY,
        circuit_pb2.Port.GROUND,
    ):
        problems.append(
            f"{where}: {value.node} is a supply or ground, which a switch "
            "injects no charge into"
        )
    clock = ports.get(switch.g)
    complements = circuit_intents.complements(module)
    if clock is None or clock.role != circuit_pb2.Port.CLOCK:
        problems.append(
            f"{where}: the switch's gate is on {switch.g}, which is no clock port"
        )
    elif switch.g not in complements:
        problems.append(
            f"{where}: the switch's clock, {switch.g}, states no complement: "
            "state it on both ports, each naming the other "
            f'(clock("{switch.g}", complement=...))'
        )
    elif dummy.g != complements[switch.g]:
        problems.append(
            f"{where}: the dummy's gate is on {dummy.g}, not on "
            f"{complements[switch.g]}, the complement of the switch's clock, "
            f"{switch.g}"
        )
    if (
        fraction
        and _width(dummy) * value.denominator != _width(switch) * value.numerator
    ):
        problems.append(
            f"{where}: the dummy is {_width(dummy)} nm wide, not {ratio} of the "
            f"switch's {_width(switch)} nm"
        )


def _check_differential_pair(
    module: circuit_pb2.Module, value: circuit_pb2.DifferentialPair, problems: list[str]
) -> None:
    """The problems of a differential pair of `module` (`DifferentialPair` in
    circuit.proto): a device paired with itself, a part that isn't a MOSFET,
    MOSFETs of different polarities, gates on one net, no single shared
    source/drain net, a shorted drain/source on either device, or a shared
    source that is a supply, ground or gate of the pair. Unknown names are
    left to the caller."""
    where = f"{module.name}: differential pair {value.a} and {value.b}"
    if value.a == value.b:
        problems.append(f"{where}: a device can't be paired with itself")
        return
    named = {d.name: d for d in module.netlist.devices}
    instances = {i.name for i in module.netlist.instances}
    found: list[circuit_pb2.Mosfet] = []
    for name in (value.a, value.b):
        device = named.get(name)
        if device is not None and device.WhichOneof("kind") == "mosfet":
            found.append(device.mosfet)
        elif device is not None or name in instances:
            what = "an instance" if device is None else devices.kind(device)
            problems.append(f"{where}: {name} is {what}, not a MOSFET")
    if len(found) < 2:
        return
    one, other = found
    first_polarity = circuit_pb2.Polarity.Name(one.polarity)
    second_polarity = circuit_pb2.Polarity.Name(other.polarity)
    if first_polarity != second_polarity:
        problems.append(
            f"{where}: {first_polarity} ({value.a}) and {second_polarity} "
            f"({value.b}) have different polarities"
        )
    if one.g == other.g:
        problems.append(
            f"{where}: both gates are on {spelled(one.g)}, not distinct nets"
        )
    shared = sorted({one.d, one.s} & {other.d, other.s})
    if not shared:
        problems.append(
            f"{where}: {value.a} ({one.d}, {one.s}) and {value.b} "
            f"({other.d}, {other.s}) share no source or drain net"
        )
    elif len(shared) == 2:
        problems.append(
            f"{where}: {value.a} and {value.b} share both source and drain "
            f"({shared[0]} and {shared[1]}), leaving no distinct drains"
        )
    else:
        tail = shared[0]
        if one.d == one.s:
            problems.append(
                f"{where}: {value.a}'s drain and source are both on "
                f"{spelled(tail)}, leaving no distinct drain"
            )
        if other.d == other.s:
            problems.append(
                f"{where}: {value.b}'s drain and source are both on "
                f"{spelled(tail)}, leaving no distinct drain"
            )
        if any(
            p.name == tail
            and p.role in (circuit_pb2.Port.SUPPLY, circuit_pb2.Port.GROUND)
            for p in module.ports
        ):
            problems.append(
                f"{where}: their shared source, {spelled(tail)}, is a supply or ground"
            )
        if tail in (one.g, other.g):
            problems.append(
                f"{where}: their shared source, {spelled(tail)}, is also a gate of the pair"
            )


def _check_port_groups(module: circuit_pb2.Module, problems: list[str]) -> None:
    """The problems of the port groups that `module`'s ports state
    (`Port.group`): an invalid group name (not matching `_NAME`), or a group
    whose members do not form one contiguous run in `module.ports`."""
    closed: set[str] = set()
    reported_split: set[str] = set()
    reported_invalid: set[str] = set()
    current = ""
    for port in module.ports:
        group = port.group
        if group != current:
            if current:
                closed.add(current)
            current = group
            if group and group in closed and group not in reported_split:
                reported_split.add(group)
                problems.append(
                    f"{module.name}: port group {spelled(group)} is not contiguous"
                )
        if group and not _NAME.match(group) and group not in reported_invalid:
            reported_invalid.add(group)
            problems.append(f"{module.name}: invalid port group name {spelled(group)}")


def _check_complements(module: circuit_pb2.Module, problems: list[str]) -> None:
    """The problems of the complements that `module`'s ports state
    (`Port.complement`): of a port that isn't a clock port, a port of its
    own, another that isn't a clock port or no port of the module, and one
    that doesn't name the port back, stating none or another. So a
    complement is stated on both ports, each naming the other, which gives
    a circuit one spelling, and a clock has one complement. A port that
    several name and that names none has one message, naming them all; a
    port whose complement states one that is itself refused has none, so
    that each message points at a statement to fix."""
    ports = {p.name: p for p in module.ports}
    # The ports that name each port that states no complement, by its name.
    unanswered: dict[str, list[str]] = {}
    for port in module.ports:
        if not port.complement:
            continue
        where = (
            f"{module.name}: port {port.name} states {port.complement} as its "
            "complement"
        )
        other = ports.get(port.complement)
        if port.role != circuit_pb2.Port.CLOCK:
            problems.append(f"{where}, but is no clock port")
        elif port.complement == port.name:
            problems.append(f"{where}: a clock can't be its own complement")
        elif other is None:
            problems.append(f"{where}, which is no port of the module")
        elif other.role != circuit_pb2.Port.CLOCK:
            problems.append(f"{where}, which is no clock port")
        elif not other.complement:
            unanswered.setdefault(other.name, []).append(port.name)
        elif other.complement != port.name:
            named = ports.get(other.complement)
            if named is None or named is other or named.role != circuit_pb2.Port.CLOCK:
                continue  # other's own statement is refused
            problems.append(
                f"{where}, but {other.name} states {other.complement} as its own; "
                "a clock has one complement, stated on both ports, each naming the "
                "other"
            )
    for name, by in unanswered.items():
        if len(by) == 1:
            problems.append(
                f"{module.name}: port {by[0]} states {name} as its complement, but "
                f"{name} states none: state it on both ports, each naming the other "
                f'(clock("{name}", complement="{by[0]}"))'
            )
        else:
            problems.append(
                f"{module.name}: ports {', '.join(by[:-1])} and {by[-1]} state "
                f"{name} as their complement, but {name} states none; a clock has "
                "one complement, stated on both ports, each naming the other"
            )


def _check_netlist(
    module: circuit_pb2.Module,
    modules: dict[str, circuit_pb2.Module],
    problems: list[str],
) -> None:
    netlist = module.netlist
    name = module.name
    nets = set(netlist.nets)
    for net in _duplicates(netlist.nets):
        problems.append(f"{name}: net {spelled(net)} is declared more than once")
    for net in netlist.nets:
        if not _NET.match(net):
            problems.append(f"{name}: invalid net name {spelled(net)}")
    for earlier, net in _case_clashes(netlist.nets):
        problems.append(
            f"{name}: nets {spelled(earlier)} and {spelled(net)} differ only in "
            "case, which SPICE does not distinguish"
        )
    for port in module.ports:
        if port.name not in nets:
            problems.append(f"{name}: port {spelled(port.name)} has no net")
    if module.kind == circuit_pb2.Module.MANUFACTURABLE:
        for net in dict.fromkeys(netlist.nets):
            first = _extracted_device_name(net)
            if first is not None:
                problems.append(
                    f"{name}: net {spelled(net)} begins with {first}, a name that the "
                    "extraction gives a device (X0, X1, ...): ngspice would read the "
                    f"net's extracted nodes ({net}.t0, ...) as nodes inside that "
                    "device; rename it"
                )

    element_names = [i.name for i in netlist.instances] + [
        d.name for d in netlist.devices
    ]
    for duplicate in _duplicates(element_names):
        problems.append(f"{name}: {spelled(duplicate)} is defined more than once")
    for element in element_names:
        if not _NAME.match(element):
            problems.append(
                f"{name}: invalid instance or device name {spelled(element)}"
            )
    for earlier, element in _case_clashes(element_names):
        problems.append(
            f"{name}: {spelled(earlier)} and {spelled(element)} differ only in "
            "case, which SPICE does not distinguish"
        )

    for instance in netlist.instances:
        where = f"{name}/{instance.name}"
        target = modules.get(instance.module)
        if target is None:
            problems.append(f"{where}: no module named {spelled(instance.module)}")
            continue
        if (
            module.kind == circuit_pb2.Module.MANUFACTURABLE
            and target.kind != circuit_pb2.Module.MANUFACTURABLE
        ):
            problems.append(
                f"{where}: manufacturable module instantiates non-manufacturable "
                f"module {spelled(target.name)}"
            )
        ports = [port.name for port in target.ports]
        connected = [connection.port for connection in instance.connections]
        for duplicate in _duplicates(connected):
            problems.append(
                f"{where}: port {spelled(duplicate)} is connected more than once"
            )
        for port in ports:
            if port not in connected:
                problems.append(f"{where}: port {spelled(port)} is not connected")
        for connection in instance.connections:
            if connection.port not in ports:
                problems.append(
                    f"{where}: module {spelled(target.name)} has no port {spelled(connection.port)}"
                )
            if connection.net not in nets:
                problems.append(f"{where}: undeclared net {spelled(connection.net)}")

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
                    f"{where}: terminal {terminal} on undeclared net {spelled(net)}"
                )
        _check_device(where, device, problems)

    members = set(element_names)
    grouped: set[frozenset[str]] = set()
    # Each dummy switch's dummy, each switch's node, and each MOSFET in a
    # differential pair, with the partners stated for them.
    dummies: dict[str, list[str]] = {}
    switched: dict[tuple[str, str], list[str]] = {}
    differential: dict[str, list[str]] = {}
    for intent in netlist.intents:
        kind = intent.WhichOneof("kind")
        if kind == "match":
            referenced = list(intent.match.members)
            if frozenset(referenced) in grouped:
                problems.append(
                    f"{name}: two matched groups have the members "
                    f"{_label(referenced)}; normalize their intents first"
                )
            grouped.add(frozenset(referenced))
            _check_group(module, intent.match, problems)
        elif kind == "symmetry":
            referenced = [intent.symmetry.a, intent.symmetry.b]
        elif kind == "mirrored":
            referenced = [intent.mirrored.a, intent.mirrored.b]
        elif kind == "differential_pair":
            pair = intent.differential_pair
            referenced = [pair.a, pair.b]
            if pair.a != pair.b:
                differential.setdefault(pair.a, []).append(pair.b)
                differential.setdefault(pair.b, []).append(pair.a)
            _check_differential_pair(module, pair, problems)
        elif kind in (
            "sensitive",
            "aggressor",
            "speed_critical",
            "resistance_critical",
        ):
            referenced = []
            net = getattr(intent, kind).net
            if net not in nets:
                problems.append(f"{name}: {kind} refers to unknown net {spelled(net)}")
            if any(
                p.name == net
                and p.role in (circuit_pb2.Port.SUPPLY, circuit_pb2.Port.GROUND)
                for p in module.ports
            ):
                problems.append(
                    f"{name}: {kind} net {spelled(net)} is a supply or ground"
                )
            if (
                kind == "resistance_critical"
                and net in nets
                and not any(
                    circuit_intents.carrying(d, (net,)) for d in netlist.devices
                )
            ):
                problems.append(
                    f"{name}: resistance_critical net {spelled(net)} has no transistor's "
                    "source or drain nor a PDK resistor's end on it, whose cuts "
                    "would be drawn as a matched device's; a placed block states "
                    "its own"
                )
        elif kind == "aging_critical":
            device = intent.aging_critical.device
            referenced = [device]
            placed = next((d for d in netlist.devices if d.name == device), None)
            if device in members and (
                placed is None or placed.WhichOneof("kind") != "mosfet"
            ):
                problems.append(
                    f"{name}: aging_critical names {spelled(device)}, which is no MOSFET "
                    "of the module"
                )
        elif kind == "dummy_switch":
            switch = intent.dummy_switch
            referenced = [switch.dummy, switch.switch]
            dummies.setdefault(switch.dummy, []).append(
                f"of {switch.switch} on {switch.node}, "
                f"{circuit_intents.ratio(switch)} as wide"
            )
            switched.setdefault((switch.switch, switch.node), []).append(switch.dummy)
            _check_dummy_switch(module, switch, problems)
        elif kind == "forward_biased":
            value = intent.forward_biased
            referenced = [value.device]
            device = next((d for d in netlist.devices if d.name == value.device), None)
            if device is None or device.WhichOneof("kind") != "mosfet":
                problems.append(
                    f"{name}: forward_biased names {spelled(value.device)}, which isn't "
                    "a MOSFET of the module: a placed block states its own"
                )
            if value.terminal not in ("d", "s"):
                problems.append(
                    f"{name}: forward_biased's terminal of {spelled(value.device)} is "
                    f'{spelled(value.terminal)}; a junction with the body is at "d" '
                    'or "s"'
                )
            if not value.why.strip():
                problems.append(
                    f"{name}: forward_biased of {spelled(value.device)} gives no reason; "
                    "say what forward-biases it"
                )
        elif kind == "mirror_parasitics":
            value = intent.mirror_parasitics
            referenced = []
            if not value.capacitance and not value.resistance:
                problems.append(
                    f"{name}: mirror equality needs capacitance or resistance"
                )
            for net in value.nets:
                if net not in netlist.nets:
                    problems.append(
                        f"{name}: mirror equality refers to unknown net {spelled(net)}"
                    )
            problems.extend(
                f"{name}: {error}"
                for error in electrical.exclusion_errors(value, netlist.nets)
            )
            if not any(
                c.WhichOneof("kind") in ("symmetry", "mirrored")
                for c in netlist.intents
            ):
                problems.append(
                    f"{name}: mirror equality needs symmetric or mirrored pairs"
                )
        else:
            problems.append(f"{name}: intent has no kind")
            continue
        for member in referenced:
            if member not in members:
                problems.append(f"{name}: intent refers to unknown {spelled(member)}")
    for dummy, of in sorted(dummies.items()):
        if len(of) > 1:
            problems.append(
                f"{name}: {dummy} is stated a dummy switch {len(of)} times "
                f"({'; '.join(of)}); a device is the dummy switch of one switch "
                "on one node"
            )
    for (switch_name, node), stated in sorted(switched.items()):
        if len(stated) > 1:
            problems.append(
                f"{name}: {switch_name} has {len(stated)} dummy switches on {node} "
                f"({', '.join(stated)}); a switch has one on each of its nodes"
            )
    for device, partners in sorted(differential.items()):
        if len(partners) > 1:
            problems.append(
                f"{name}: {device} is in {len(partners)} differential pairs "
                f"({', '.join(partners)}); a MOSFET belongs to one differential pair"
            )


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
        found.append(f"module {spelled(duplicate)} is defined more than once")
    modules = {module.name: module for module in package.modules}
    if package.top and package.top not in modules:
        found.append(f"top module {spelled(package.top)} is not defined")

    for module in package.modules:
        if not _MODULE.match(module.name):
            found.append(
                f"invalid module name {spelled(module.name)} (names start with a letter)"
            )
        if module.kind == circuit_pb2.Module.KIND_UNSPECIFIED:
            found.append(f"{module.name}: kind is unspecified")
        elif module.kind not in circuit_pb2.Module.Kind.values():
            # A number of no kind would hold ideal elements, which only a
            # testbench may, as a manufacturable module's rules pass it by.
            found.append(f"{module.name}: kind {module.kind} names no module kind")
        for duplicate in _duplicates(port.name for port in module.ports):
            found.append(
                f"{module.name}: port {spelled(duplicate)} is declared more than once"
            )
        _check_port_groups(module, found)
        _check_complements(module, found)
        body = module.WhichOneof("body")
        if body == "netlist":
            _check_netlist(module, modules, found)
        elif body is None:
            found.append(f"{module.name}: module has no body")
        # A module of cards is the simulator's to check, where it writes its
        # cards (ledare/toolbox/ngspice/compile/body.rs).

    _check_cycles(modules, found)
    if not found:
        found += floating.gates(modules)
        for module in package.modules:
            if any(
                c.WhichOneof("kind") in ("symmetry", "mirrored")
                for c in module.netlist.intents
            ):
                # Symmetric pairs must be a symmetry of the circuit, and
                # mirrored pairs alike, but in no symmetry (see
                # symmetry.partial).
                try:
                    images = symmetry.partial(modules, module.name)
                    sensitive = circuit_intents.classified_nets(module, "sensitive")
                    for net in sorted(sensitive):
                        image = images.get(net, net)
                        if image not in sensitive:
                            found.append(
                                f"{module.name}: sensitive net {spelled(net)}'s mirror image {spelled(image)} must be sensitive too"
                            )
                    for intent in module.netlist.intents:
                        if intent.HasField("mirror_parasitics"):
                            electrical.exclusions(
                                intent.mirror_parasitics, modules, module.name
                            )
                except symmetry.SymmetryError as error:
                    found.append(str(error))
                except electrical.ExclusionError as error:
                    found.append(f"{module.name}: {error}")
    return found


def validate(package: circuit_pb2.Package) -> None:
    """Raises CircuitError if `package` breaks any rule."""
    found = problems(package)
    if found:
        raise CircuitError(found)
