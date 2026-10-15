"""Turns circuits (circuit.proto) into hierarchical SPICE netlists for ngspice.

Every module except the top one becomes a `.subckt`. The top module must be a
testbench; its devices are written at the top level, and the net of its
GROUND port becomes SPICE node 0.
"""

from __future__ import annotations

from fractions import Fraction

from ic.ledare.circuit import circuit_pb2, devices
from ic.ledare.pdk import pdk_pb2


class NetlistError(ValueError):
    """A circuit that cannot be written as SPICE."""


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


_PREFIXES = {
    "pdk_resistor": "X",
    "pdk_capacitor": "X",
    "ideal_resistor": "R",
    "ideal_capacitor": "C",
    "ideal_inductor": "L",
    "voltage_source": "V",
    "current_source": "I",
    "vcvs": "E",
    "vccs": "G",
}


def spice_name(device: circuit_pb2.Device, pdk: pdk_pb2.Pdk | None) -> str:
    """The SPICE name of a device, e.g. "XMP" for MOSFET MP in SKY130.

    This is also how its branch currents and parameters are named in results.
    """
    kind = devices.kind(device)
    if kind == "mosfet":
        if pdk is None:
            raise NetlistError(f"device {device.name} needs a PDK")
        subcircuit = pdk.simulation.mosfet_form == pdk_pb2.Simulation.SUBCIRCUIT
        return ("X" if subcircuit else "M") + device.name
    return _PREFIXES[kind] + device.name


def _device_line(
    device: circuit_pb2.Device,
    net: dict[str, str],
    pdk: pdk_pb2.Pdk | None,
) -> str:
    kind = devices.kind(device)
    name = spice_name(device, pdk)
    nets = " ".join(net[terminal_net] for _, terminal_net in devices.terminals(device))
    if kind in ("mosfet", "pdk_resistor", "pdk_capacitor"):
        if pdk is None:
            raise NetlistError(f"device {device.name} needs a PDK")
        simulation = pdk.simulation
        if kind == "mosfet":
            m = device.mosfet
            if simulation.fingers_as_devices:
                width, fingers, multiplier = (
                    m.finger_width_nm,
                    1,
                    m.fingers * m.multiplier,
                )
            else:
                width, fingers, multiplier = (
                    m.finger_width_nm * m.fingers,
                    m.fingers,
                    m.multiplier,
                )
            line = (
                f"{name} {nets} {m.cell} "
                f"w={_length(width, simulation)} l={_length(m.length_nm, simulation)} "
                f"nf={fingers} m={multiplier}"
            )
            # Per device: the row's diffusion is shared by the `multiplier`
            # devices (a finger each, with fingers_as_devices).
            for terminal, (area, perimeter) in _source_drain(
                m, pdk.source_drain
            ).items():
                line += (
                    f" a{terminal}={_area(Fraction(area, multiplier), simulation)}"
                    f" p{terminal}="
                    f"{_length(round(Fraction(perimeter, multiplier)), simulation)}"
                )
            if simulation.mosfet_parallel_param:
                line += f" {simulation.mosfet_parallel_param}={multiplier}"
            return line
        message = getattr(device, kind)
        classes = (
            pdk.resistor_classes if kind == "pdk_resistor" else pdk.capacitor_classes
        )
        spice = next((c.spice for c in classes if c.cell == message.cell), None)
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
    if kind == "ideal_resistor":
        return f"{name} {nets} {_number(device.ideal_resistor.ohms)}"
    if kind == "ideal_capacitor":
        return f"{name} {nets} {_number(device.ideal_capacitor.farads)}"
    if kind == "ideal_inductor":
        return f"{name} {nets} {_number(device.ideal_inductor.henries)}"
    if kind == "voltage_source":
        return f"{name} {nets} {_source_value(device.voltage_source.value)}"
    if kind == "current_source":
        return f"{name} {nets} {_source_value(device.current_source.value)}"
    if kind == "vcvs":
        return f"{name} {nets} {_number(device.vcvs.gain)}"
    if kind == "vccs":
        return f"{name} {nets} {_number(device.vccs.siemens)}"
    raise NetlistError(f"unsupported device kind {kind}")


def _check_case_insensitive(where: str, names: list[str]) -> None:
    seen: dict[str, str] = {}
    for name in names:
        other = seen.setdefault(name.lower(), name)
        if other != name:
            raise NetlistError(
                f"{where}: {other!r} and {name!r} differ only in case, which SPICE "
                "does not distinguish"
            )


def _subckt_names(package: circuit_pb2.Package) -> dict[str, str]:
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


def _module_lines(
    module: circuit_pb2.Module,
    pdk: pdk_pb2.Pdk | None,
    ports: dict[str, list[str]],
    subckts: dict[str, str],
    top: bool,
) -> list[str]:
    if module.WhichOneof("body") == "external_spice":
        if top:
            raise NetlistError("the top module cannot be external SPICE")
        return [module.external_spice.spice.rstrip()]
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
        lines.append(f".subckt {module.name} " + " ".join(p.name for p in module.ports))
    for instance in netlist.instances:
        connections = {c.port: c.net for c in instance.connections}
        nets = " ".join(net[connections[port]] for port in ports[instance.module])
        lines.append(f"X{instance.name} {nets} {subckts[instance.module]}")
    for device in netlist.devices:
        lines.append(_device_line(device, net, pdk))
    if not top:
        lines.append(f".ends {module.name}")
    return lines


def circuit(package: circuit_pb2.Package, pdk: pdk_pb2.Pdk | None) -> str:
    """The SPICE text of a package's circuit: subcircuits, then the top module.

    The result has no title line, analyses or model includes; see
    `ic/ledare/sim/simulator.py`.
    """
    ports = {m.name: [p.name for p in m.ports] for m in package.modules}
    subckts = _subckt_names(package)
    top = next((m for m in package.modules if m.name == package.top), None)
    if top is None:
        raise NetlistError(f"package has no top module {package.top!r}")
    if top.kind != circuit_pb2.Module.TESTBENCH:
        raise NetlistError(f"top module {top.name} is not a testbench")
    lines: list[str] = []
    for module in package.modules:
        if module.name != package.top:
            lines.extend(_module_lines(module, pdk, ports, subckts, top=False))
            lines.append("")
    lines.extend(_module_lines(top, pdk, ports, subckts, top=True))
    return "\n".join(lines) + "\n"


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
    subckts = _subckt_names(package)
    lines: list[str] = []
    for module in package.modules:
        lines.extend(_module_lines(module, pdk, ports, subckts, top=False))
        lines.append("")
    return "\n".join(lines)
