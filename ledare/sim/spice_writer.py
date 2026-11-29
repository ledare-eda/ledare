# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Writes a circuit's modules (circuit.proto) as SPICE: each module's
lines, a `.subckt` of its devices and instances, or the cards of its text
as parsed (`module_lines`), which the netlister writes a deck's circuit of
(netlister.py); and every module of a package as a subcircuit, the
reference netlist that LVS compares a layout with (`subcircuits`).

A Monte Carlo sample's random values are no part of it: the netlister
deals them, through what `module_lines` is given (`Sample`), so that what
writes a layout's reference netlist carries none of the dealing. A
gradient's shifts and Ledare's estimate of each finger's stress, which
`module_lines` writes too, are ledare/sim/gradient.py's and stress.py's.
"""

from __future__ import annotations

import threading
from collections import OrderedDict, defaultdict
from collections.abc import Iterable, Sequence
from dataclasses import dataclass
from fractions import Fraction
from typing import Protocol, assert_never

from ledare.circuit import circuit_pb2, devices, external_spice
from ledare.pdk import pdk_pb2
from ledare.sim import gradient as gradient_lib
from ledare.sim import stress
from ledare.sim.gradient import Gradient, Place


class NetlistError(ValueError):
    """A circuit that cannot be written as SPICE."""


class Sample(Protocol):
    """What a netlist of a Monte Carlo sample writes of its devices' random
    values, which the netlister deals (netlister.py's `_Mismatch`)."""

    def params(self, cell: str, device: str, indices: Iterable[int]) -> str:
        """The instance parameters of `cell`'s random values for the units
        `indices` of `device`, a path of instances; "" for a cell that
        doesn't vary."""
        ...

    def deal(
        self,
        module: str,
        spice: external_spice.Spice,
        cards: list[list[str]],
        prefix: str,
    ) -> None:
        """Writes on each of `cards`, the words of `spice`'s element cards,
        that is a unit its random values; `prefix` is the path of the
        module's instance."""
        ...


class _Names:
    """Unused SPICE identifiers, allocated in order, ignoring case."""

    def __init__(self, used: Iterable[str]) -> None:
        self._used = {name.lower() for name in used}

    def new(self, base: str) -> str:
        name, suffix = base, 0
        while name.lower() in self._used:
            suffix += 1
            name = f"{base}_{suffix}"
        self._used.add(name.lower())
        return name


def _shifted(
    gradient: Gradient,
    place: Place,
    instance: str,
    nodes: tuple[str, str, str, str],
    net_names: _Names,
    instance_names: _Names,
) -> gradient_lib.Shifted:
    """Shift a finger with unused names for its gate and voltage source."""
    if gradient.parameter == "threshold" and place.polarity == gradient.polarity:
        return gradient_lib.shifted(
            gradient,
            place,
            instance,
            nodes,
            gate=net_names.new(f"{instance}_gradient_gate"),
            source=instance_names.new(f"V{instance}_gradient"),
        )
    return gradient_lib.shifted(gradient, place, instance, nodes)


def _number(value: float) -> str:
    """A number as SPICE text. Python's repr round-trips exactly."""
    return repr(float(value))


def _micrometers(nm: int, places: int = 3) -> str:
    """`nm` nanometers as exact decimal micrometers, e.g. 420 -> "0.42".

    With `places=6`, square nanometers as square micrometers.
    """
    sign = "-" if nm < 0 else ""
    whole, fraction = divmod(abs(nm), 10**places)
    text = f"{whole}.{fraction:0{places}d}".rstrip("0").rstrip(".")
    return sign + text


def _length(nm: int, simulation: pdk_pb2.Simulation) -> str:
    """A device dimension in the unit the PDK's models expect."""
    if simulation.length_unit_m == 1e-6:
        return _micrometers(nm)
    if simulation.length_unit_m == 1:
        return _micrometers(nm) + "u"
    raise NetlistError(f"unsupported length unit {simulation.length_unit_m} m")


def _area(nm2: Fraction, simulation: pdk_pb2.Simulation) -> str:
    """An area, rounded to whole square nanometers, in the square of the unit
    the PDK's models expect."""
    text = _micrometers(round(nm2), places=6)
    if simulation.length_unit_m == 1e-6:
        return text
    if simulation.length_unit_m == 1:
        return text + "p"
    raise NetlistError(f"unsupported length unit {simulation.length_unit_m} m")


def _source_drain(
    m: circuit_pb2.Mosfet, geometry: pdk_pb2.SourceDrain
) -> dict[str, tuple[int, int]]:
    """The area and perimeter (nm^2, nm) of the drain ("d") and source ("s")
    diffusion of all of `m`'s fingers, of all its multipliers, as Ledare's
    layouts draw them: in one row (see `SourceDrain` in pdk.proto).

    Perimeters include the edges along the gates, as Magic extracts them.
    """
    if not geometry.end_nm:
        raise NetlistError("the PDK has no source and drain geometry")
    shared, end = geometry.shared_nm, geometry.end_nm
    width = m.finger_width_nm
    gates = m.fingers * m.multiplier
    regions = {"d": [0, 0], "s": [0, 0]}  # Counts of shared and end regions.
    for index in range(gates + 1):
        at_end = index in (0, gates)
        regions["s" if index % 2 == 0 else "d"][at_end] += 1
    return {
        terminal: (
            width * (shared * inner + end * ends),
            2 * inner * (width + shared) + 2 * ends * (width + end),
        )
        for terminal, (inner, ends) in regions.items()
    }


def _source_value(value: circuit_pb2.SourceValue) -> str:
    parts = [f"DC {_number(value.dc)}"]
    if value.ac_magnitude:
        parts.append(
            f"AC {_number(value.ac_magnitude)} {_number(value.ac_phase_degrees)}"
        )
    transient = value.WhichOneof("transient")
    if transient == "pulse":
        p = value.pulse
        numbers = [
            p.initial,
            p.pulsed,
            p.delay_s,
            p.rise_s,
            p.fall_s,
            p.width_s,
            p.period_s,
        ]
        parts.append("PULSE(" + " ".join(_number(n) for n in numbers) + ")")
    elif transient == "sine":
        s = value.sine
        numbers = [s.offset, s.amplitude, s.frequency_hz, s.delay_s, s.damping_per_s]
        parts.append("SIN(" + " ".join(_number(n) for n in numbers) + ")")
    elif transient == "pwl":
        points = " ".join(
            f"{_number(point.time_s)} {_number(point.value)}"
            for point in value.pwl.points
        )
        parts.append(f"PWL({points})")
    return " ".join(parts)


def spice_name(device: circuit_pb2.Device, pdk: pdk_pb2.Pdk | None) -> str:
    """The SPICE name of a device, e.g. "XMP" for MOSFET MP in SKY130.

    This is also how its branch currents and parameters are named in results.
    """
    kind = devices.kind(device)
    match kind:
        case "mosfet":
            if pdk is None:
                raise NetlistError(f"device {device.name} needs a PDK")
            subcircuit = pdk.simulation.mosfet_form == pdk_pb2.Simulation.SUBCIRCUIT
            prefix = "X" if subcircuit else devices.KINDS[kind].spice_prefix
            return prefix + device.name
        case "pdk_diode":
            subcircuit = _diode_spice(device.pdk_diode, pdk).subcircuit
            prefix = "X" if subcircuit else devices.KINDS[kind].spice_prefix
            return prefix + device.name
        case (
            "pdk_resistor"
            | "pdk_capacitor"
            | "ideal_resistor"
            | "ideal_capacitor"
            | "ideal_inductor"
            | "voltage_source"
            | "current_source"
            | "vcvs"
            | "vccs"
        ):
            return devices.KINDS[kind].spice_prefix + device.name
        case _:
            assert_never(kind)


def _diode_spice(
    diode: circuit_pb2.PdkDiode, pdk: pdk_pb2.Pdk | None
) -> pdk_pb2.DiodeSpice:
    """How a netlist writes `diode`'s cell (`DiodeSpice` in pdk.proto)."""
    if pdk is None:
        raise NetlistError(f"diode {diode.cell} needs a PDK")
    spice = next((c.spice for c in pdk.diode_classes if c.cell == diode.cell), None)
    if spice is None:
        raise NetlistError(f"{pdk.name} has no diode cell {diode.cell}")
    return spice


def _mosfet_line(
    name: str,
    nets: str,
    m: circuit_pb2.Mosfet,
    pdk: pdk_pb2.Pdk,
    one_finger: bool,
    scale: float = 1.0,
) -> str:
    """The line of MOSFET `m` as SPICE instance `name` on `nets`: the whole
    device, or with `one_finger`, one of its fingers, which has its share
    of the device's junctions (see `_source_drain`), and its instance
    multiplier times `scale`."""
    simulation = pdk.simulation
    if one_finger:
        width, fingers, multiplier = m.finger_width_nm, 1, 1
        share = m.fingers * m.multiplier
    elif simulation.fingers_as_devices:
        width, fingers, multiplier = m.finger_width_nm, 1, m.fingers * m.multiplier
        share = multiplier
    else:
        width, fingers, multiplier = (
            m.finger_width_nm * m.fingers,
            m.fingers,
            m.multiplier,
        )
        share = multiplier
    count = str(multiplier) if scale == 1 else _number(multiplier * scale)
    line = (
        f"{name} {nets} {m.cell} "
        f"w={_length(width, simulation)} l={_length(m.length_nm, simulation)} "
        f"nf={fingers} m={count}"
    )
    # Per device: the row's diffusion is shared by the `multiplier` devices
    # (a finger each, with fingers_as_devices or one finger at a time).
    for terminal, (area, perimeter) in _source_drain(m, pdk.source_drain).items():
        line += (
            f" a{terminal}={_area(Fraction(area, share), simulation)}"
            f" p{terminal}="
            f"{_length(round(Fraction(perimeter, share)), simulation)}"
        )
    if simulation.mosfet_parallel_param:
        line += f" {simulation.mosfet_parallel_param}={multiplier}"
    return line


def _finger_lines(
    device: circuit_pb2.Device,
    net: dict[str, str],
    pdk: pdk_pb2.Pdk,
    places: Sequence[Place],
    gradient: Gradient,
    net_names: _Names,
    instance_names: _Names,
    mismatch: Sample | None = None,
    identity: str = "",
) -> list[str]:
    """MOSFET `device` written a finger at a time, `XM1_f0` to `XM1_f<n-1>`,
    each at one of `places`, shifted by `gradient` (see `gradient.shifted`);
    with `mismatch`, each finger with the random values of its unit, by its
    rank (the device's `identity` is its path of instances)."""
    m = device.mosfet
    count = m.fingers * m.multiplier
    if len(places) != count:
        raise NetlistError(
            f"{device.name} has {count} fingers in the schematic, but {len(places)} "
            "places"
        )
    polarity = "pmos" if m.polarity == circuit_pb2.PMOS else "nmos"
    if any(place.polarity != polarity for place in places):
        raise NetlistError(f"{device.name} is {polarity.upper()}, but not its places")
    name = spice_name(device, pdk)
    nodes = (net[m.d], net[m.g], net[m.s], net[m.b])
    lines: list[str] = []
    for index, place in enumerate(sorted(places, key=lambda p: (p.y, p.x))):
        finger = instance_names.new(f"{name}_f{index}")
        shifted = _shifted(gradient, place, finger, nodes, net_names, instance_names)
        line = _mosfet_line(
            finger,
            " ".join(shifted.nodes),
            m,
            pdk,
            one_finger=True,
            scale=shifted.scale,
        )
        if mismatch is not None:
            line += mismatch.params(m.cell, identity, [index])
        lines.append(line)
        lines += shifted.lines
    return lines


def _device_line(
    device: circuit_pb2.Device,
    net: dict[str, str],
    pdk: pdk_pb2.Pdk | None,
) -> str:
    kind = devices.kind(device)
    name = spice_name(device, pdk)
    nets = " ".join(net[terminal_net] for _, terminal_net in devices.terminals(device))
    match kind:
        case "mosfet":
            if pdk is None:
                raise NetlistError(f"device {device.name} needs a PDK")
            return _mosfet_line(name, nets, device.mosfet, pdk, one_finger=False)
        case "pdk_resistor" | "pdk_capacitor":
            if pdk is None:
                raise NetlistError(f"device {device.name} needs a PDK")
            simulation = pdk.simulation
            message = getattr(device, kind)
            classes = devices.KINDS[kind].classes
            assert classes is not None
            spice: pdk_pb2.SpiceGeometry | None = next(
                (c.spice for c in getattr(pdk, classes) if c.cell == message.cell),
                None,
            )
            if spice is None:
                raise NetlistError(f"{pdk.name} has no {kind} cell {message.cell}")
            line = f"{name} {nets} {message.cell}"
            if spice.width:
                line += f" {spice.width}={_length(message.width_nm, simulation)}"
            line += f" {spice.length}={_length(message.length_nm, simulation)}"
            # Only m puts devices in parallel (see SpiceGeometry in pdk.proto).
            line += f" m={message.multiplier}"
            if spice.parallel:
                line += f" {spice.parallel}={message.multiplier}"
            return line
        case "pdk_diode":
            diode = device.pdk_diode
            spice = _diode_spice(diode, pdk)
            assert pdk is not None
            area = Fraction(diode.width_nm * diode.length_nm)
            perimeter = 2 * (diode.width_nm + diode.length_nm)
            return (
                f"{name} {nets} {diode.cell}"
                f" {spice.area}={_area(area, pdk.simulation)}"
                f" {spice.perimeter}={_length(perimeter, pdk.simulation)}"
            )
        case "ideal_resistor":
            return f"{name} {nets} {_number(device.ideal_resistor.ohms)}"
        case "ideal_capacitor":
            return f"{name} {nets} {_number(device.ideal_capacitor.farads)}"
        case "ideal_inductor":
            return f"{name} {nets} {_number(device.ideal_inductor.henries)}"
        case "voltage_source":
            return f"{name} {nets} {_source_value(device.voltage_source.value)}"
        case "current_source":
            return f"{name} {nets} {_source_value(device.current_source.value)}"
        case "vcvs":
            return f"{name} {nets} {_number(device.vcvs.gain)}"
        case "vccs":
            return f"{name} {nets} {_number(device.vccs.siemens)}"
        case _:
            assert_never(kind)


def device_units(device: circuit_pb2.Device) -> tuple[str, int] | None:
    """The cell of `device` and its number of units, which a Monte Carlo
    sample deals random values to where its cell varies: a MOSFET's fingers
    times its multiplier, a PDK resistor's or capacitor's multiplier; None
    for a device of another kind."""
    kind = devices.kind(device)
    match kind:
        case "mosfet":
            return device.mosfet.cell, device.mosfet.fingers * device.mosfet.multiplier
        case "pdk_resistor" | "pdk_capacitor":
            part = getattr(device, kind)
            return part.cell, part.multiplier
        case (
            "pdk_diode"
            | "ideal_resistor"
            | "ideal_capacitor"
            | "ideal_inductor"
            | "voltage_source"
            | "current_source"
            | "vcvs"
            | "vccs"
        ):
            return None
        case _:
            assert_never(kind)


def _check_case_insensitive(where: str, names: list[str]) -> None:
    seen: dict[str, str] = {}
    for name in names:
        other = seen.setdefault(name.lower(), name)
        if other != name:
            raise NetlistError(
                f"{where}: {other!r} and {name!r} differ only in case, which SPICE "
                "does not distinguish"
            )


def subckt_names(package: circuit_pb2.Package) -> dict[str, str]:
    """The SPICE subcircuit of each module, by module name.

    A module defined by SPICE text names its subcircuit; other modules are
    written as subcircuits of their own name.
    """
    subckts = {
        m.name: m.external_spice.subckt
        if m.WhichOneof("body") == "external_spice"
        else m.name
        for m in package.modules
    }
    seen: dict[str, str] = {}
    for module, subckt in subckts.items():
        other = seen.setdefault(subckt.lower(), module)
        if other != module:
            raise NetlistError(
                f"modules {other} and {module} are both subcircuit {subckt!r}, or "
                "differ only in case, which SPICE does not distinguish"
            )
    return subckts


def module_lines(
    module: circuit_pb2.Module,
    pdk: pdk_pb2.Pdk | None,
    ports: dict[str, list[str]],
    subckts: dict[str, str],
    top: bool,
    fingers: Sequence[Place] | None = None,
    gradient: Gradient | None = None,
    mismatch: Sample | None = None,
    path: str = "",
    stress_scale: float | None = None,
    stressed: list[Stressed] | None = None,
    counted: dict[str, Mosfets] | None = None,
) -> list[str]:
    """The lines of `module`; with `fingers` and a `gradient`, the places
    of its MOSFETs' fingers, which it shifts; with `mismatch`, its devices'
    random values, by their identities, of which `path` is the module's
    instance's; with `stress_scale`, of a module of SPICE text, the scale of
    Ledare's estimate of each finger's stress on its MOSFETs' instances,
    and what it writes of it appended to `stressed`; and the MOSFET
    instances that it writes in `counted`, by its name (see `circuit`)."""
    prefix = f"{path}/" if path else ""
    if module.WhichOneof("body") == "external_spice":
        if top:
            raise NetlistError("the top module cannot be external SPICE")
        # Ledare writes the cards that it parsed, which ngspice reads, never
        # the text as it is (ledare/circuit/external_spice.py).
        spice = parsed(module.name, module.external_spice.spice, pdk)
        _check_subckt(module.name, spice.subckt)
        if spice.subckt != module.external_spice.subckt:
            raise NetlistError(
                f"{module.name}'s text defines {spice.subckt}, not its subcircuit, "
                f"{module.external_spice.subckt}"
            )
        cards = [list(card.words) for card in spice.cards]
        after: dict[int, list[str]] = {}
        _stress(module.name, spice, cards, pdk, stress_scale, stressed)
        if counted is not None:
            counted[module.name] = _counted(spice, pdk)
        if fingers is not None and gradient is not None:
            _shift(module.name, spice, cards, after, fingers, gradient)
        if mismatch is not None:
            mismatch.deal(module.name, spice, cards, prefix)
        header, *body, ends = spice.lines(cards)
        return [
            header,
            *(
                line
                for index, card in enumerate(body)
                for line in [card, *after.get(index, [])]
            ),
            ends,
        ]
    netlist = module.netlist
    _check_case_insensitive(module.name, list(netlist.nets))
    _check_case_insensitive(
        module.name,
        [i.name for i in netlist.instances] + [d.name for d in netlist.devices],
    )
    net = {name: name for name in netlist.nets}
    grounds = [p.name for p in module.ports if p.role == circuit_pb2.Port.GROUND]
    for name in netlist.nets:
        # ngspice makes these global ground wherever they appear.
        if name.lower() in ("gnd", "0") and not (top and name in grounds):
            raise NetlistError(
                f"{module.name}: SPICE treats a net named {name!r} as global ground; "
                "rename it (e.g. vss)"
            )
    lines: list[str] = []
    if top:
        if module.kind != circuit_pb2.Module.TESTBENCH:
            raise NetlistError(f"top module {module.name} is not a testbench")
        if len(grounds) != 1:
            raise NetlistError(f"testbench {module.name} must have one GROUND port")
        net[grounds[0]] = "0"
        lines.append(f"* testbench {module.name}")
    else:
        _check_subckt(module.name, module.name)
        lines.append(f".subckt {module.name} " + " ".join(p.name for p in module.ports))
    for instance in netlist.instances:
        connections = {c.port: c.net for c in instance.connections}
        nets = " ".join(net[connections[port]] for port in ports[instance.module])
        lines.append(f"X{instance.name} {nets} {subckts[instance.module]}")
    by_device: dict[str, list[Place]] = defaultdict(list)
    for place in fingers or ():
        by_device[place.device].append(place)
    net_names = _Names(net.values())
    instance_names = _Names(
        [f"X{i.name}" for i in netlist.instances]
        + [spice_name(d, pdk) for d in netlist.devices]
    )
    # A schematic's MOSFETs have no sa or sb, so the stress applies to none.
    mosfets = 0
    for device in netlist.devices:
        identity = prefix + device.name
        if fingers is not None and gradient is not None and device.HasField("mosfet"):
            if pdk is None:
                raise NetlistError(f"device {device.name} needs a PDK")
            mosfets += len(by_device.get(device.name, []))
            lines += _finger_lines(
                device,
                net,
                pdk,
                by_device.pop(device.name, []),
                gradient,
                net_names,
                instance_names,
                mismatch,
                identity,
            )
            continue
        mosfets += int(device.HasField("mosfet"))
        line = _device_line(device, net, pdk)
        units = device_units(device)
        if mismatch is not None and units is not None:
            cell, count = units
            line += mismatch.params(cell, identity, range(count))
        lines.append(line)
    if by_device:
        raise NetlistError(
            f"{module.name} has no MOSFET {', '.join(sorted(by_device))}, which "
            "have places"
        )
    _check_nets(module.name, net.values(), lines)
    if counted is not None:
        counted[module.name] = Mosfets(mosfets, 0)
    if not top:
        lines.append(f".ends {module.name}")
    return lines


def _check_subckt(module: str, subckt: str) -> None:
    """That ngspice reads the subcircuit `subckt`, which module `module`'s
    `.subckt` card names, as written, as the grammar of a module of SPICE
    text holds a text's (external_spice.reserved_subcircuit)."""
    reserved = external_spice.reserved_subcircuit(subckt)
    if reserved is not None:
        raise NetlistError(
            f"{module}: its subcircuit is named {subckt!r}, {reserved}; rename it"
        )


def _check_nets(module: str, nets: Iterable[str], lines: Sequence[str]) -> None:
    """That ngspice reads each of `nets`, as module `module`'s lines
    `lines` write them, as a net of the module's own, as the grammar of a
    module of SPICE text holds its nodes (ledare/circuit/external_spice.py):
    none named `temper`, in any case, on which ngspice 47 crashes, as it
    takes it for an expression's temperature (inpcom.c,
    `inp_temper_compat`), and none of a "." whose name before it is a
    subcircuit's instance's that the lines write, in any case, which
    ngspice names a node inside the instance by (`xdut.n` for `n` in
    `Xdut`), and would join the net to."""
    calls = {
        line.split(maxsplit=1)[0].lower(): line.split(maxsplit=1)[0]
        for line in lines
        if line[:1] in "Xx"
    }
    for name in nets:
        if name.lower() == "temper":
            raise NetlistError(
                f"{module}: ngspice crashes on a net named {name!r}, which it reads "
                "as an expression's temperature; rename it"
            )
        first, dot, _ = name.partition(".")
        if dot and first.lower() in calls:
            raise NetlistError(
                f"{module}: the net {name!r} is named as a node inside "
                f"{calls[first.lower()]}, which ngspice would join it to; rename it"
            )


@dataclass(frozen=True)
class Stressed:
    """What a netlist writes of Ledare's estimate of each finger's stress
    in a module of SPICE text, which a spec's report keeps as the evidence
    of what its sessions simulated (`PreparedInvocation.stressed`): the
    module, its instances of the PDK's MOSFET classes' cells, how many of
    them carry a scale, and the scales that they carry."""

    module: str
    instances: int
    scaled: int
    scales: frozenset[float]


@dataclass(frozen=True)
class Mosfets:
    """The MOSFET instances that a netlist writes, each module's times the
    times that the circuit places it, of each of which ngspice builds a
    BSIM4 instance, and of them, the fingers that Ledare's estimate of each
    finger's stress applies to, as the PDK's subcircuits take it: sa and sb
    above 0, and nf 1 (`stress.lines`). The read-back of what ngspice
    simulated holds its own counts to them (ledare/sim/readback.py), so
    that a finger whose sa and sb don't reach ngspice fails, though ngspice
    then takes no stress for it, as its own geometry says."""

    instances: int
    fingers: int


def _counted(spice: external_spice.Spice, pdk: pdk_pb2.Pdk | None) -> Mosfets:
    """What `spice`'s cards write of `Mosfets`: each X card of a cell of
    `pdk`'s MOSFET classes, and those of them whose sa and sb are above 0,
    and whose nf, where it has one, is 1."""
    cells = _class_cells(pdk) if pdk is not None else set()
    instances = fingers = 0
    for card in spice.cards:
        if card.name[0] != "X" or card.cell.lower() not in cells:
            continue
        instances += 1
        given = {
            name: external_spice.number(card.parameters[name])
            for name in ("sa", "sb", "nf")
            if name in card.parameters
        }
        if (
            given.get("sa", 0) > 0
            and given.get("sb", 0) > 0
            and given.get("nf", 1) == 1
        ):
            fingers += 1
    return Mosfets(instances, fingers)


# The modules that `parsed` parsed last, by their names, texts and
# descriptors' identities, with the descriptor, whose reference keeps its
# identity its own: a planner lowers each of a stage's requests, and each
# lowering parsed its extracted modules twice, which took 91 % of the
# current DAC's planning after layout on sky130A when its transfer became
# eight requests (1529 of 1674 s, profiled). A parse is immutable, and
# Ledare loads its descriptors and reads them, never changing one in place;
# one changed so would keep its earlier parse here. Few, as a process lowers a block's
# few modules, a sweep's variants' in turn: up to 16 texts and parses, of
# extracted blocks' modules some megabytes each.
_PARSED: OrderedDict[
    tuple[str, str, int], tuple[pdk_pb2.Pdk | None, external_spice.Spice]
] = OrderedDict()
_PARSED_SIZE = 16
_parsed_lock = threading.Lock()


def parsed(module: str, spice: str, pdk: pdk_pb2.Pdk | None) -> external_spice.Spice:
    """The SPICE text of module `module`, parsed by the grammar of what
    Ledare writes into a deck, with the cells of `pdk`'s classes
    (ledare/circuit/external_spice.py), or a NetlistError, naming the
    module and the line, where it is outside it."""
    key = (module, spice, id(pdk))
    with _parsed_lock:
        found = _PARSED.get(key)
        if found is not None and found[0] is pdk:
            _PARSED.move_to_end(key)
            return found[1]
    try:
        result = external_spice.parse(module, spice, external_spice.vocabulary(pdk))
    except external_spice.SpiceError as error:
        raise NetlistError(str(error)) from None
    with _parsed_lock:
        _PARSED[key] = (pdk, result)
        while len(_PARSED) > _PARSED_SIZE:
            _PARSED.popitem(last=False)
    return result


def _class_cells(pdk: pdk_pb2.Pdk) -> set[str]:
    """The cells of the PDK's MOSFET classes, in lower case."""
    return {
        mosfet.cell.lower()
        for device_class in pdk.device_classes
        for mosfet in (device_class.nmos, device_class.pmos)
    }


def _stress(
    module: str,
    spice: external_spice.Spice,
    cards: list[list[str]],
    pdk: pdk_pb2.Pdk | None,
    scale: float | None,
    written: list[Stressed] | None = None,
) -> None:
    """Writes `scale`, of Ledare's estimate of each finger's stress, on each
    of `cards`, the words of `spice`'s element cards, that instantiates a
    cell of the PDK's MOSFET classes (`stress.PARAMETER`), whose subcircuits
    in Ledare's copies of the models take it (`Simulation.stress_subcircuits`),
    and appends what it wrote to `written` (`Stressed`). Only the netlister
    writes it, as the grammar refuses a card that carries its own: without
    `scale`, an instance is an error, as the subcircuits would take 0 for
    it, the PDK's models without the estimate, whatever its block chose. A
    PDK whose subcircuits take no scale leaves the cards as they are, but a
    `scale` is an error."""
    if pdk is None or not pdk.simulation.HasField("stress_subcircuits"):
        if scale is not None:
            raise NetlistError(
                f"{module} has a scale of Ledare's estimate of the stress, but the "
                "PDK's subcircuits take none (Simulation.stress_subcircuits)"
            )
        return
    cells = _class_cells(pdk)
    if spice.subckt.lower() in cells:
        raise NetlistError(
            f"{module}'s text defines {spice.subckt}, a MOSFET of the PDK's "
            "classes, in place of the subcircuit that holds Ledare's estimate of "
            "the stress"
        )
    instances = scaled = 0
    scales: set[float] = set()
    for card, words in zip(spice.cards, cards, strict=True):
        if card.name[0] != "X" or card.cell.lower() not in cells:
            continue
        if scale is None:
            raise NetlistError(
                f"{module}: line {card.line}: {card.name} is an instance of a "
                "MOSFET of the PDK's classes without a scale of Ledare's estimate "
                "of the stress, which the PDK's subcircuits would take as 0, its "
                "models without the estimate, whatever the block chose: give the "
                "extracted block the block's choice (Block.stress_scale; "
                "ledare/spec/dut/block.py, `with_stress`)"
            )
        words.append(f"{stress.PARAMETER}={_number(scale)}")
        instances += 1
        scaled += 1
        scales.add(float(scale))
    if written is not None and instances:
        written.append(Stressed(module, instances, scaled, frozenset(scales)))


def _shift(
    module: str,
    spice: external_spice.Spice,
    cards: list[list[str]],
    after: dict[int, list[str]],
    fingers: Sequence[Place],
    gradient: Gradient,
) -> None:
    """Shifts by `gradient` (see `gradient.shifted`) each of `cards`, the
    words of `spice`'s element cards, that is a finger's (`Place.instance`),
    every finger a device of its own: on its nodes, with its instance
    multiplier, followed in `after`, by its index, by its sources."""
    by_instance = {place.instance: place for place in fingers}
    # Reserve every word of the text's cards, including ports and the
    # cards' values, cells and parameters: reserving those too can only
    # skip an extra name.
    used = [spice.subckt, *spice.pins, *(word for c in spice.cards for word in c.words)]
    net_names, instance_names = _Names(used), _Names(used)
    for index, card in enumerate(spice.cards):
        place = by_instance.pop(card.name, None)
        if place is None:
            continue
        if card.name[0] != "X" or len(card.nodes) != 4:
            raise NetlistError(
                f"{module}: line {card.line}: {card.name} is no MOSFET's instance"
            )
        d, g, s, b = card.nodes
        shifted = _shifted(
            gradient, place, card.name, (d, g, s, b), net_names, instance_names
        )
        # Its cell and parameters as written so far, its scale among them,
        # and its instance multiplier, which the grammar gives no card.
        params = cards[index][5:]
        if shifted.scale != 1:
            params.append(f"m={_number(shifted.scale)}")
        cards[index] = [card.name, *shifted.nodes, *params]
        after[index] = list(shifted.lines)
    if by_instance:
        raise NetlistError(
            f"{module} has no device {', '.join(sorted(by_instance))}, which have "
            "places"
        )


def subcircuits(package: circuit_pb2.Package, pdk: pdk_pb2.Pdk) -> str:
    """The SPICE text of every module of a package as a subcircuit.

    This is the reference netlist that LVS compares a layout with, so the
    package must be manufacturable throughout.
    """
    ideal = [
        m.name for m in package.modules if m.kind != circuit_pb2.Module.MANUFACTURABLE
    ]
    if ideal:
        raise NetlistError(f"{', '.join(ideal)} cannot be manufactured")
    ports = {m.name: [p.name for p in m.ports] for m in package.modules}
    subckts = subckt_names(package)
    lines: list[str] = []
    for module in package.modules:
        lines.extend(module_lines(module, pdk, ports, subckts, top=False))
        lines.append("")
    return "\n".join(lines)
