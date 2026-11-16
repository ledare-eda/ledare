"""Turns circuits (circuit.proto) into hierarchical SPICE netlists for ngspice.

Every module except the top one becomes a `.subckt`. The top module must be a
testbench; its devices are written at the top level, and the net of its
GROUND port becomes SPICE node 0.

For a Monte Carlo sample, each device of a cell that varies gets its random
values as instance parameters, which a `mismatch.Dealer` deals by the
device's identity (see ic/ledare/sim/mismatch.py), and a module placed at
several paths is written once per path, as each has devices of its own. A
cell whose mismatch Ledare estimates (`mismatch.Estimated`) varies too, by
the estimate's coefficient, or the block's own in its place, which its
instances' values carry; where the block declines the estimate, the cell
doesn't vary, and the netlist is the one without the estimate.

An extracted module that has the scale of Ledare's estimate of each
finger's stress, which a spec check gives it from the block's choice, has
it written on each instance of a cell of the PDK's MOSFET classes, whose
subcircuits in Ledare's copies of the models take it (see
ic/ledare/sim/stress.py).
"""

from __future__ import annotations

import threading
from collections import Counter, OrderedDict, defaultdict
from collections.abc import Iterable, Mapping, Sequence
from dataclasses import dataclass, replace
from fractions import Fraction
from typing import assert_never

from ic.ledare.circuit import circuit_pb2, devices, external_spice
from ic.ledare.pdk import pdk_pb2
from ic.ledare.sim import gradient as gradient_lib
from ic.ledare.sim import mismatch, stress
from ic.ledare.sim.gradient import Gradient, Place
from ic.ledare.sim.mismatch import Dealer, Estimated, Unit


class NetlistError(ValueError):
    """A circuit that cannot be written as SPICE."""


class _Mismatch:
    """What a netlist of a Monte Carlo sample deals: the random parameters of
    each cell that varies, by cell, those of Ledare's estimates with their
    coefficients, and the units of the extracted modules, by module; and
    the cells of the estimates that the block declines, which it deals
    nothing of."""

    def __init__(
        self,
        dealer: Dealer,
        pdk: pdk_pb2.Pdk,
        units: Mapping[str, Sequence[Unit]],
        estimated: Sequence[Estimated] = (),
    ) -> None:
        self.dealer = dealer
        # The form of each cell's mismatch that the copy of the models adds
        # (`MismatchCell.added`) or puts back (`MismatchCell.restored`).
        forms = {
            c.cell.lower(): getattr(c, form)
            for c in pdk.simulation.mismatch_cells
            if (form := c.WhichOneof("form")) is not None
        }
        self.parameters = {
            c.cell.lower(): list(c.parameters) for c in pdk.simulation.mismatch_cells
        }
        for cell, form in forms.items():
            self.parameters[cell].append(form.parameter)
        # The parameter that counts an instance's units, by the cell whose
        # mismatch the copy of the models adds or puts back, or whose
        # mismatch Ledare estimates.
        self.parallel = {cell: form.parallel for cell, form in forms.items()}
        # The cells whose mismatch the copy adds, as the descriptor names
        # them, by their names in lower case.
        self.added = {
            c.cell.lower(): c.cell
            for c in pdk.simulation.mismatch_cells
            if c.HasField("added")
        }
        # Ledare's estimates, by their cells, which the descriptor doesn't
        # list (ic/ledare/pdk/estimates_test.py), and those that the block
        # declines, whose cells don't vary.
        self.estimated: dict[str, Estimated] = {}
        self.declined: dict[str, Estimated] = {}
        for estimate in estimated:
            cell = estimate.cell.lower()
            if (
                cell in self.parameters
                or cell in self.estimated
                or cell in self.declined
            ):
                raise NetlistError(
                    f"{estimate.name} estimates the mismatch of {estimate.cell}, "
                    "which another mismatch varies already"
                )
            if estimate.scale is None:
                self.declined[cell] = estimate
                continue
            self.estimated[cell] = estimate
            self.parameters[cell] = [estimate.parameter]
            self.parallel[cell] = estimate.parallel
        self.units = units
        # The cells that Magic extracts devices as, by the schematic's.
        self.extracted = {
            c.extracted_cell.lower(): c.cell.lower()
            for c in pdk.capacitor_classes
            if c.extracted_cell
        }

    def varies(self, cell: str) -> bool:
        return cell.lower() in self.parameters

    def varies_extracted(self, cell: str) -> bool:
        """Whether a device that an extracted netlist names `cell` varies."""
        return self.varies(self.extracted.get(cell.lower(), cell.lower()))

    def params(self, cell: str, device: str, indices: Iterable[int]) -> str:
        """The instance parameters of `cell`'s random values for the units
        `indices` of `device`, a path of instances: " mm_vth0={...} ...", or
        "" for a cell that doesn't vary, each by its estimate's coefficient
        where Ledare estimates it; and of a cell whose mismatch the copy of
        the models adds or puts back, or Ledare estimates, how many units
        the instance is."""
        indices = list(indices)
        cell = cell.lower()
        estimate = self.estimated.get(cell)
        scale = estimate.scale if estimate is not None else None
        dealt = "".join(
            f" mm_{parameter}="
            + self.dealer.deal(
                [mismatch.unit(device, i, parameter) for i in indices], scale
            )
            for parameter in self.parameters.get(cell, ())
        )
        if estimate is not None:
            self.dealer.estimates.add(estimate.name)
        if cell in self.added:
            self.dealer.added.add(self.added[cell])
        parallel = self.parallel.get(cell)
        return dealt + (f" {parallel}={len(indices)}" if parallel else "")

    def note_declined(self, package: circuit_pb2.Package) -> None:
        """Keeps in the dealer each estimate that the block declines whose
        cell a schematic's module that the top places has a device of,
        though it deals nothing of it, so that a report can say which tests
        would rest on it but for the decline; of an extracted module, its
        units do (`declined_unit`), as a dummy is none."""
        if not self.declined:
            return
        modules = {m.name: m for m in package.modules}
        placed: list[str] = [package.top]
        seen: set[str] = set()
        while placed:
            name = placed.pop()
            if name in seen:
                continue
            seen.add(name)
            module = modules[name]
            if module.WhichOneof("body") != "netlist":
                continue
            placed += [instance.module for instance in module.netlist.instances]
            for device in module.netlist.devices:
                units = _units(device)
                if units is not None:
                    self.declined_unit(units[0])

    def declined_unit(self, cell: str) -> bool:
        """Whether `cell` is of an estimate that the block declines, which
        the dealer then keeps that the circuit has a unit of."""
        estimate = self.declined.get(cell.lower())
        if estimate is not None:
            self.dealer.estimates.add(estimate.name)
        return estimate is not None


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
    mismatch: _Mismatch | None = None,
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


def _units(device: circuit_pb2.Device) -> tuple[str, int] | None:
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
    fingers: Sequence[Place] | None = None,
    gradient: Gradient | None = None,
    mismatch: _Mismatch | None = None,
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
        # the text as it is (ic/ledare/circuit/external_spice.py).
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
            _deal(module.name, spice, cards, mismatch, prefix)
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
        units = _units(device)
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
    module of SPICE text holds its nodes (ic/ledare/circuit/external_spice.py):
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
    simulated holds its own counts to them (ic/ledare/sim/readback.py), so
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
    (ic/ledare/circuit/external_spice.py), or a NetlistError, naming the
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
                "ic/ledare/spec/runner.py, `with_stress`)"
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


def _deal(
    module: str,
    spice: external_spice.Spice,
    cards: list[list[str]],
    mismatch: _Mismatch,
    prefix: str,
) -> None:
    """Writes on each of `cards`, the words of `spice`'s element cards, that
    is a unit (`Block.units`) its random values; `prefix` is the path of
    the module's instance. A device of a cell that varies that is no unit,
    a dummy, has none: 0, the models' nominal values."""
    units = mismatch.units.get(module)
    if units is None:
        varying = [
            card.name
            for card in spice.cards
            if card.name[0] == "X" and mismatch.varies_extracted(card.cell)
        ]
        if varying:
            raise NetlistError(
                f"{module} is simulated with mismatch, but without the units of its "
                f"devices ({', '.join(varying[:3])}, ...), which a Monte Carlo "
                "sample deals its random values by: they come from the block's "
                "layout generator (ic/ledare/layout/places.py)"
            )
        return
    by_instance = {u.instance: u for u in units}
    for index, card in enumerate(spice.cards):
        unit = by_instance.pop(card.name, None)
        if unit is None:
            continue
        cell = card.cell.lower()
        if (
            card.name[0] != "X"
            or mismatch.extracted.get(cell, cell) != unit.cell.lower()
        ):
            raise NetlistError(
                f"{module}: {card.name} is {card.cell}, but its unit is of "
                f"{unit.device}, {unit.cell}"
            )
        params = mismatch.params(unit.cell, prefix + unit.device, [unit.index])
        if not params and not mismatch.declined_unit(unit.cell):
            raise NetlistError(
                f"{module}: {card.name}, a unit of {unit.device}, is of "
                f"{unit.cell}, which the PDK doesn't list as varying"
            )
        cards[index] = [*cards[index], *params.split()]
    if by_instance:
        raise NetlistError(
            f"{module} has no device {', '.join(sorted(by_instance))}, which have units"
        )


def _varies(
    module: circuit_pb2.Module,
    modules: Mapping[str, circuit_pb2.Module],
    mismatch: _Mismatch,
) -> bool:
    """Whether `module`, or a module it places, has devices of a cell that
    varies; a module of SPICE text may."""
    if module.WhichOneof("body") != "netlist":
        return True
    for device in module.netlist.devices:
        units = _units(device)
        if units is not None and mismatch.varies(units[0]):
            return True
    return any(
        _varies(modules[i.module], modules, mismatch) for i in module.netlist.instances
    )


def _per_instance(
    package: circuit_pb2.Package, mismatch: _Mismatch
) -> tuple[circuit_pb2.Package, dict[str, str], dict[str, str]]:
    """`package` with each module that has devices of a cell that varies
    written once per path of instances that places it, as each instance
    deals its own random values: `<module>__DUT_X1` for the module of
    instance X1 of DUT, but a module placed once keeps its name. And the
    path of each module's instance ("DUT/X1"; "" for the top), and the
    module that it is a copy of, by the name it is written as."""
    modules = {m.name: m for m in package.modules}
    count: dict[str, int] = defaultdict(int)

    def counted(module: circuit_pb2.Module) -> None:
        if module.WhichOneof("body") != "netlist":
            return
        for instance in module.netlist.instances:
            count[instance.module] += 1
            counted(modules[instance.module])

    counted(modules[package.top])
    written: dict[str, circuit_pb2.Module] = {}
    paths: dict[str, str] = {}
    origins: dict[str, str] = {}

    def own(module: circuit_pb2.Module, path: str) -> str:
        if path and not _varies(module, modules, mismatch):
            return module.name
        name = module.name
        if count[module.name] > 1:
            if module.WhichOneof("body") != "netlist":
                raise NetlistError(
                    f"{module.name}, a module of SPICE text, is placed "
                    f"{count[module.name]} times, but a Monte Carlo sample deals "
                    "each instance's random values on its devices' lines"
                )
            name = f"{module.name}__{path.replace('/', '_')}"
            if name in modules:
                raise NetlistError(
                    f"{module.name} at {path} would be {name}, a module of the circuit"
                )
        copy = circuit_pb2.Module()
        copy.CopyFrom(module)
        copy.name = name
        if copy.WhichOneof("body") == "netlist":
            for instance in copy.netlist.instances:
                inner = f"{path}/{instance.name}" if path else instance.name
                instance.module = own(modules[instance.module], inner)
        if name in written:
            raise NetlistError(f"{name} is written twice under mismatch")
        written[name] = copy
        paths[name] = path
        origins[name] = module.name
        return name

    own(modules[package.top], "")
    result = circuit_pb2.Package(top=package.top)
    for module in package.modules:
        if module.name in written:
            result.modules.append(written.pop(module.name))
        elif count[module.name] <= 1 or not _varies(module, modules, mismatch):
            # A module without devices that vary, or that nothing places.
            result.modules.append(module)
    result.modules.extend(written.values())
    return result, paths, origins


def _has_mosfets(
    module: circuit_pb2.Module, modules: Mapping[str, circuit_pb2.Module]
) -> bool:
    """Whether `module`, or a module it places, has MOSFETs, as far as its
    netlist says (a module of SPICE text says nothing)."""
    if module.WhichOneof("body") != "netlist":
        return False
    return any(d.HasField("mosfet") for d in module.netlist.devices) or any(
        _has_mosfets(modules[i.module], modules) for i in module.netlist.instances
    )


def _placed(
    package: circuit_pb2.Package, places: Mapping[str, Sequence[Place]]
) -> tuple[circuit_pb2.Package, dict[str, list[Place]]]:
    """`package` with the modules of the blocks that a placed module places
    written once per instance, as their fingers are at different places
    (`<module>__X1`, `<module>__X1_X3`), and the places of each placed
    module's own fingers, by module, with the devices' paths taken off
    (`Place.device` "X1/M1" is M1 of `<module>__X1`). Two copies of one
    name, as of two placed modules that place a module at the same path,
    are an error."""
    modules = {m.name: m for m in package.modules}
    fingers: dict[str, list[Place]] = {}
    written: dict[str, circuit_pb2.Module] = {}
    # The placed module and the path of each copy, by its name.
    copied: dict[str, tuple[str, str]] = {}
    for name, placed in places.items():
        module = modules.get(name)
        if module is None:
            raise NetlistError(f"the circuit has no module {name}, which has places")
        if module.WhichOneof("body") != "netlist":
            fingers[name] = list(placed)
            continue
        by_path: dict[str, list[Place]] = defaultdict(list)
        for place in placed:
            path, _, device = place.device.rpartition("/")
            by_path[path].append(replace(place, device=device))

        def unshared(module: circuit_pb2.Module, path: str) -> circuit_pb2.Module:
            copy = circuit_pb2.Module()
            copy.CopyFrom(module)
            for instance in copy.netlist.instances:
                inner = f"{path}/{instance.name}" if path else instance.name
                block = modules[instance.module]
                if not _has_mosfets(block, modules):
                    continue
                own = unshared(block, inner)
                own.name = f"{block.name}__{inner.replace('/', '_')}"
                if own.name in copied:
                    other, other_path = copied[own.name]
                    raise NetlistError(
                        f"{name} places {block.name} as {inner}, and {other} as "
                        f"{other_path}: under a gradient both would be {own.name}"
                    )
                if own.name in modules:
                    raise NetlistError(
                        f"{name} places {block.name} as {inner}, which under a "
                        f"gradient would be {own.name}, a module of the circuit"
                    )
                copied[own.name] = (name, inner)
                written[own.name] = own
                fingers[own.name] = by_path.pop(inner, [])
                instance.module = own.name
            return copy

        written[name] = unshared(module, "")
        fingers[name] = by_path.pop("", [])
        if by_path:
            raise NetlistError(
                f"{name} places no block {', '.join(sorted(by_path))} with MOSFETs, "
                "whose fingers have places"
            )
    result = circuit_pb2.Package(top=package.top)
    for module in package.modules:
        result.modules.append(written.pop(module.name, module))
    result.modules.extend(written.values())
    return result, fingers


def circuit(
    package: circuit_pb2.Package,
    pdk: pdk_pb2.Pdk | None,
    gradient: Gradient | None = None,
    places: Mapping[str, Sequence[Place]] | None = None,
    dealer: Dealer | None = None,
    units: Mapping[str, Sequence[Unit]] | None = None,
    # A sample's, which the simulator gives from its condition; only a
    # `dealer` deals them.
    estimated: Sequence[Estimated] = (),
    stress_scales: Mapping[str, float] | None = None,
    stressed: list[Stressed] | None = None,
    counted: list[Mosfets] | None = None,
) -> str:
    """The SPICE text of a package's circuit: subcircuits, then the top module.

    The result has no title line, analyses or model includes; see
    `ic/ledare/sim/simulator.py`.

    With a `gradient`, the fingers of the modules that `places` names (the
    places of the fingers of each module's MOSFETs and of the blocks it
    places, from its cell's centre) are shifted by it (see
    ic/ledare/sim/gradient.py). A schematic module's MOSFETs are written a
    finger at a time, `XM1_f0` to `XM1_f<n-1>`, each shifted, and so are
    those of the blocks it places, in a subcircuit for each instance, as
    their fingers are at different places. A module of extracted SPICE has
    a device per finger, which `Place.instance` names, and each is shifted
    on its line.

    With a `dealer`, for a Monte Carlo sample, each device of a cell that
    varies gets its random values as instance parameters of the deck's,
    which `dealer` allocates by the device's identity (see
    ic/ledare/sim/mismatch.py): a schematic module's devices by their paths
    of instances, each module that has them written once per path; an
    extracted module's by `units`, by module. The devices of the cells of
    `estimated`, Ledare's estimates of a mismatch that their models don't
    draw, vary too, by each estimate's coefficient, or the block's own in
    its place, but where the block declines it; `dealer` keeps which of
    them the circuit has units of, as it keeps those of a cell whose
    mismatch the copy of the models adds.

    Each module of extracted SPICE that `stress_scales` gives a scale of
    Ledare's estimate of each finger's stress, by module, has it on each
    of its MOSFETs' instances (`stress.PARAMETER`), which the PDK's
    subcircuits in Ledare's copies of the models take
    (`Simulation.stress_subcircuits`), and what each such module's text
    has of it is appended to `stressed` (`_stress`). On such a PDK an
    instance of SPICE text without a scale is an error. A schematic
    module's MOSFETs get none: their subcircuits take 0, which moves
    nothing, as their instances have no sa or sb either.

    A module of SPICE text is parsed by a strict grammar of what its
    producers write, with the cells of `pdk`'s classes and their
    parameters (ic/ledare/circuit/external_spice.py), which refuses
    anything else, and the netlister writes the cards that it parsed, with
    its rewrites, never the text as it is.

    The MOSFET instances that the circuit has, each module's times the times
    that it places the module, are appended to `counted` (`Mosfets`).
    """
    fingers: dict[str, list[Place]] = {}
    scales = dict(stress_scales or {})
    if gradient is not None:
        package, fingers = _placed(package, places or {})
    mismatch: _Mismatch | None = None
    paths: dict[str, str] = {}
    if dealer is not None:
        if pdk is None:
            raise NetlistError("a Monte Carlo sample needs a PDK")
        mismatch = _Mismatch(dealer, pdk, units or {}, estimated)
        mismatch.note_declined(package)
        package, paths, origins = _per_instance(package, mismatch)
        # A module placed at several paths is written once per path: each
        # copy has the places of the module's fingers (`_places` in the
        # simulator gives every block of one module the same).
        for name, original in origins.items():
            if name not in fingers and original in fingers:
                fingers[name] = fingers[original]
            if name not in scales and original in scales:
                scales[name] = scales[original]
    ports = {m.name: [p.name for p in m.ports] for m in package.modules}
    subckts = _subckt_names(package)
    top = next((m for m in package.modules if m.name == package.top), None)
    if top is None:
        raise NetlistError(f"package has no top module {package.top!r}")
    if top.kind != circuit_pb2.Module.TESTBENCH:
        raise NetlistError(f"top module {top.name} is not a testbench")
    lines: list[str] = []
    each: dict[str, Mosfets] = {}
    for module in package.modules:
        if module.name != package.top:
            lines.extend(
                _module_lines(
                    module,
                    pdk,
                    ports,
                    subckts,
                    top=False,
                    fingers=fingers.get(module.name),
                    gradient=gradient,
                    mismatch=mismatch if module.name in paths else None,
                    path=paths.get(module.name, ""),
                    stress_scale=scales.pop(module.name, None),
                    stressed=stressed,
                    counted=each,
                )
            )
            lines.append("")
    if scales:
        raise NetlistError(
            f"the circuit has no module of SPICE text {', '.join(sorted(scales))}, "
            "which has a scale of the estimate of the stress"
        )
    lines.extend(
        _module_lines(
            top,
            pdk,
            ports,
            subckts,
            top=True,
            fingers=fingers.get(top.name),
            gradient=gradient,
            mismatch=mismatch,
            counted=each,
        )
    )
    if counted is not None:
        placed = _placements(package)
        counted.append(
            Mosfets(
                sum(found.instances * placed[name] for name, found in each.items()),
                sum(found.fingers * placed[name] for name, found in each.items()),
            )
        )
    return "\n".join(lines) + "\n"


def _placements(package: circuit_pb2.Package) -> Counter[str]:
    """How many times the circuit of `package` places each of its modules,
    its top once: the number of its instances in the flattened circuit."""
    modules = {module.name: module for module in package.modules}
    placed: Counter[str] = Counter()

    def place(name: str, times: int) -> None:
        placed[name] += times
        module = modules[name]
        if module.WhichOneof("body") == "netlist":
            for instance in module.netlist.instances:
                place(instance.module, times)

    place(package.top, 1)
    return placed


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
