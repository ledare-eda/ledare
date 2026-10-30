"""The block's operating point, at which the symmetry test compares the
drops in its matched groups' wiring (see mirror.py): each device's current,
and the random spread of two units' gate voltages.

A spec declares the DC states of its block, testbenches of its benches
with the inputs that the spec's tests use, one of them typical
(`@operating_point`, ic/ledare/spec/spec.py). The typical one is
simulated at the nominal condition, with the block's schematic under
test. ngspice gives the voltages of the block's nets, but the currents
only of the testbench's voltage sources, and both PDKs write their
MOSFETs as subcircuits, whose inner devices they name each their own
way. So each device's current comes from a copy of it in a
testbench of its own, each terminal held by a voltage source at the
voltage that the operating point gives its net: a device draws the same
current at the same voltages.

The spread is that of two unit fingers' gate voltages' difference, each
diode-connected and fed the members' current per finger, over 100 Monte
Carlo samples of mismatch at the nominal condition: the random offset that
the drops are held against. It depends on the bias as well as on the
device, so a coefficient per device cell wouldn't do.

The electromigration check reads each device's currents too, at every DC
state that the spec declares (`device_currents`, in two stages:
`current_probes`, `held_devices`, `read_currents`), and the voltage check
each of its terminals' voltages there, which the held devices' operating
point gives as well (`read_voltages`), both of the devices of the block's
flat netlist (`flat_devices`); and over a period of
each activity that it declares (`metered`, `metered_currents`): there
the device itself can't be held, as its terminals' currents include what
charges its capacitances, so the check simulates a copy of the activity's
testbench with the block's devices placed in it instead, each terminal
through a 0 V source, whose current ngspice saves, as it does every
source of a testbench (proposals/done/electromigration.md, "Over a period
of activity"), and the voltage check each terminal's voltage there, the
source's net on the device's side, which the transient saves too
(`metered_voltages`).
"""

from __future__ import annotations

from collections.abc import Callable, Mapping
from dataclasses import dataclass

import numpy as np
import numpy.typing as npt

from ic.ledare.circuit import circuit_pb2, devices
from ic.ledare.layout import mirror, names
from ic.ledare.parallel import map_conditions
from ic.ledare.schematic import parts
from ic.ledare.schematic.schematic import (
    GROUND,
    Block,
    Netlist,
    PortSpec,
    SchematicError,
    ground,
)
from ic.ledare.sim import session_cache
from ic.ledare.sim.simulator import Result
from ic.ledare.spec.conditions import Condition, _monte_carlo_conditions, nominal
from ic.ledare.spec.spec import (
    Estimate,
    Spec,
    no_operating_point_reason,
    sigma,
    typical_state,
)

# Monte Carlo samples of two units: a standard deviation from 100 samples is
# known to about 7 %.
SAMPLES = 100


@dataclass(frozen=True)
class _Copy(parts.DevicePart):
    """A device of a circuit, to place again with other nets."""

    template: circuit_pb2.Device

    @property
    def pins(self) -> tuple[str, ...]:
        return tuple(name for name, _ in devices.terminals(self.template))

    def device(self, name: str, nets: Mapping[str, str]) -> circuit_pb2.Device:
        copy = circuit_pb2.Device()
        copy.CopyFrom(self.template)
        copy.name = name
        message = getattr(copy, devices.kind(copy))
        for pin in self.pins:
            setattr(message, pin, nets[pin])
        return copy


# Where a net's voltage is in a simulation's results: a net of the
# testbench, or the path of instances to a net inside one, ending with the
# net.
_Where = tuple[str, ...]


def _flat_devices(
    bench: Block, dut: Block
) -> list[tuple[str, circuit_pb2.Device, dict[str, _Where]]]:
    """Each device of `dut` placed in `bench`, by its name in the flat
    netlist of `dut` (see `names.inside`), with where each of its
    terminals' nets is in a simulation of `bench`."""
    placed = [i for i in bench.module.netlist.instances if i.module == dut.name]
    if len(placed) != 1:
        raise SchematicError(
            f"the operating point's testbench {bench.name} places {dut.name} "
            f"{len(placed)} times; it is to place it once"
        )
    (instance,) = placed
    return [
        (name, device, nets)
        for name, _, device, nets in _walk(
            bench.package,
            dut.name,
            (instance.name,),
            {c.port: (c.net,) for c in instance.connections},
        )
    ]


def flat_devices(dut: Block) -> list[tuple[str, tuple[str, ...], circuit_pb2.Device]]:
    """Each device of `dut`, at every level of its hierarchy, by its name in
    its flat netlist (see `names.inside`), with the path of the instances
    that place it, () for a device of `dut`'s own module, ("X1", "X3") for
    one of X3 in X1: in the order in which `held_devices` and `metered`
    number them."""
    return [
        (name, instances, device)
        for name, instances, device, _ in _walk(
            dut.package,
            dut.name,
            (),
            {port.name: (port.name,) for port in dut.module.ports},
        )
    ]


def _walk(
    package: circuit_pb2.Package,
    top: str,
    path: tuple[str, ...],
    ports: Mapping[str, _Where],
) -> list[tuple[str, tuple[str, ...], circuit_pb2.Device, dict[str, _Where]]]:
    """Each device of module `top` of `package`, at every level of its
    hierarchy, by its name in its flat netlist, with the path of the
    instances in `top` that place it and where each of its terminals' nets
    is: at `path` in a simulation, its ports `ports`' nets."""
    modules = {module.name: module for module in package.modules}
    found: list[tuple[str, tuple[str, ...], circuit_pb2.Device, dict[str, _Where]]] = []

    def walk(
        module: circuit_pb2.Module,
        flat: Callable[[str], str],
        path: tuple[str, ...],
        instances: tuple[str, ...],
        outer: Mapping[str, _Where],
    ) -> None:
        """The devices of `module`, at `path` in the testbench and placed
        by `instances` in `top`, whose ports are `outer`'s nets."""

        def where(net: str) -> _Where:
            return outer.get(net, (*path, net))

        for device in module.netlist.devices:
            found.append(
                (
                    flat(device.name),
                    instances,
                    device,
                    {
                        terminal: where(net)
                        for terminal, net in devices.terminals(device)
                    },
                )
            )
        for inner in module.netlist.instances:
            walk(
                modules[inner.module],
                lambda name, i=inner.name: flat(names.inside(i, name)),
                (*path, inner.name),
                (*instances, inner.name),
                {c.port: where(c.net) for c in inner.connections},
            )

    walk(modules[top], lambda name: name, path, (), ports)
    return found


def device_currents(
    bench: Block, dut: Block, condition: Condition
) -> dict[str, dict[str, float]]:
    """The current into each terminal of each device of `dut`, in amperes,
    at the operating point of testbench `bench`, which places `dut` once,
    at `condition`: by the device's name in `dut`'s flat netlist (see
    `names.inside`) and terminal ("d", "g", "s", "b"; "a", "b", "body")."""
    found = _flat_devices(bench, dut)
    probes = sorted(
        {
            ".".join(where)
            for _, _, nets in found
            for where in nets.values()
            if len(where) > 1
        }
    )
    point = condition._simulator.op(bench, probes)
    held = held_devices(bench, dut, point)
    result = condition._simulator.op(held)
    return read_currents(bench, dut, result)


def current_probes(bench: Block, dut: Block) -> list[str]:
    return sorted(
        {
            ".".join(where)
            for _, _, nets in _flat_devices(bench, dut)
            for where in nets.values()
            if len(where) > 1
        }
    )


def held_devices(bench: Block, dut: Block, point: Result) -> Block:
    found = _flat_devices(bench, dut)

    def voltage(where: _Where) -> float:
        return point.scalar_v(where[-1], inside=where[:-1])

    copies = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    for k, (_, device, nets) in enumerate(found):
        held: dict[str, str] = {}
        for terminal, where in nets.items():
            held[terminal] = copies.net(f"n{k}_{terminal}")
            copies.add(
                f"V{k}_{terminal}",
                parts.vsource(voltage(where)),
                p=held[terminal],
                n=GROUND,
            )
        copies.place(f"D{k}", _Copy(device), held)
    return copies.build("currents", [ground(GROUND)])


def read_currents(
    bench: Block, dut: Block, result: Result
) -> dict[str, dict[str, float]]:
    found = _flat_devices(bench, dut)
    # A source's current flows from p through it to n, so it is what flows
    # out of the device at its terminal.
    return {
        name: {terminal: -result.scalar_i(f"V{k}_{terminal}") for terminal in nets}
        for k, (name, _, nets) in enumerate(found)
    }


def read_voltages(
    bench: Block, dut: Block, result: Result
) -> dict[str, dict[str, float]]:
    """The voltage of each terminal of each device of `dut`, in volts, at
    the operating point of `bench` that `held_devices` held them at, from
    `result`, the held devices' operating point, which saves the net of
    each terminal's source, `n<k>_<terminal>`, a net of the testbench: by
    the device's name in `dut`'s flat netlist and terminal, as
    `read_currents` gives their currents."""
    return {
        name: {terminal: result.scalar_v(f"n{k}_{terminal}") for terminal in nets}
        for k, (name, _, nets) in enumerate(_flat_devices(bench, dut))
    }


def metered(bench: Block, dut: Block) -> Block:
    """A copy of testbench `bench`, which places `dut` once, with `dut`'s
    devices placed in it instead, at every level of its hierarchy: each
    `METERED<k>`, in the order of `dut`'s flat netlist, each terminal
    joined to its net through a 0 V source, `VMETERED<k>_<terminal>`, from
    the net to the terminal, whose current ngspice saves, as it does every
    source of a testbench, and reports only of sources
    (`metered_currents`). A net inside `dut` is the testbench's net of its
    path, "DUT.X1.mid". Raises SchematicError for a name that the copy
    would give twice."""
    found = _flat_devices(bench, dut)
    module = bench.module
    (placed,) = (i for i in module.netlist.instances if i.module == dut.name)
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    for net in module.netlist.nets:
        netlist.net(net)
    for device in module.netlist.devices:
        netlist.place(device.name, _Copy(device), dict(devices.terminals(device)))
    for instance in module.netlist.instances:
        if instance.name != placed.name:
            netlist.place(
                instance.name,
                bench.instance(instance.name),
                {c.port: c.net for c in instance.connections},
            )
    inner = {
        ".".join(where)
        for _, _, nets in found
        for where in nets.values()
        if len(where) > 1
    }
    if clashes := sorted(inner & set(module.netlist.nets)):
        raise SchematicError(
            f"{bench.name} has nets named as nets inside {placed.name}, "
            f"{', '.join(clashes)}, which the metered copy would join"
        )
    for k, (_, device, nets) in enumerate(found):
        held: dict[str, str] = {}
        for terminal, where in nets.items():
            held[terminal] = netlist.net(f"metered{k}_{terminal}")
            netlist.add(
                f"VMETERED{k}_{terminal}",
                parts.vsource(0),
                p=".".join(where),
                n=held[terminal],
            )
        netlist.place(f"METERED{k}", _Copy(device), held)
    ports = [PortSpec(p.name, p.direction, p.role) for p in module.ports]
    return netlist.build("metered", ports)


def metered_currents(
    bench: Block, dut: Block, result: Result
) -> dict[str, dict[str, npt.NDArray[np.float64]]]:
    """The current into each terminal of each device of `dut`, in amperes,
    at each time of `result`, a transient of `metered(bench, dut)`: by the
    device's name in `dut`'s flat netlist and terminal, as
    `device_currents` gives them at an operating point."""
    # A source's current flows from p, the net, through it to n, the
    # device's terminal: into the device.
    return {
        name: {
            terminal: np.real(result.i(f"VMETERED{k}_{terminal}")).astype(np.float64)
            for terminal in nets
        }
        for k, (name, _, nets) in enumerate(_flat_devices(bench, dut))
    }


def metered_voltages(
    bench: Block, dut: Block, result: Result
) -> dict[str, dict[str, npt.NDArray[np.float64]]]:
    """The voltage of each terminal of each device of `dut`, in volts, at
    each time of `result`, a transient of `metered(bench, dut)`: the net of
    each terminal's 0 V source on the device's side, `metered<k>_<terminal>`,
    a net of the testbench, which the transient saves; by the device's name
    in `dut`'s flat netlist and terminal, as `metered_currents` gives their
    currents."""
    return {
        name: {
            terminal: np.real(result.v(f"metered{k}_{terminal}")).astype(np.float64)
            for terminal in nets
        }
        for k, (name, _, nets) in enumerate(_flat_devices(bench, dut))
    }


def unit_sigma(
    condition: Condition,
    unit: circuit_pb2.Mosfet,
    amperes: float,
    samples: int = SAMPLES,
) -> Estimate:
    """The standard deviation, in volts, of the difference of the gate
    voltages of two units, each a finger of `unit`'s cell, finger width and
    length, diode-connected with its source on its bulk and fed `amperes`,
    over `samples` Monte Carlo samples of mismatch at `condition`, with its
    confidence bounds (`spec.sigma`)."""
    bench = unit_bench(unit, amperes)
    conditions = _monte_carlo_conditions(condition, samples)
    # Simulated in an order of this process's where a sweep's variants
    # share results (session_cache.spread), and reduced in the samples'.
    order = session_cache.spread(range(len(conditions)))
    found = dict(
        zip(
            order,
            map_conditions(lambda k: unit_difference(conditions[k], bench), order),
        )
    )
    return sigma([found[k] for k in range(len(conditions))])


def unit_bench(unit: circuit_pb2.Mosfet, amperes: float) -> Block:
    """The same pair of diode-connected unit fingers for every sample."""
    finger = parts.Mosfet(
        cell=unit.cell,
        device_class=unit.device_class,
        polarity=unit.polarity,
        finger_width_nm=unit.finger_width_nm,
        length_nm=unit.length_nm,
    )
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    for k in (1, 2):
        gate = f"g{k}"
        netlist.add(f"M{k}", finger, d=gate, g=gate, s=GROUND, b=GROUND)
        # Into an NMOS's drain, out of a PMOS's: a source's current flows
        # from p through it to n.
        feed = (GROUND, gate) if unit.polarity == circuit_pb2.NMOS else (gate, GROUND)
        netlist.add(f"I{k}", parts.isource(amperes), p=feed[0], n=feed[1])
    return netlist.build("units", [ground(GROUND)])


def unit_difference(condition: Condition, bench: Block) -> float:
    """One mismatch sample's signed gate-voltage difference, in volts."""
    point = condition._simulator.op(bench)
    return point.scalar_v("g1") - point.scalar_v("g2")


def unchecked_drops(spec_class: type[Spec] | None) -> str:
    """Why the drops of a block's matched groups go unchecked where no
    operating point was measured, `without` of `mirror.compare_groups`:
    the block has no spec (`spec_class` None), its spec refuses DC states,
    with its reason, or it declares them and none was measured, which the
    symmetry test and the sweep never leave so, as they measure the typical
    state wherever a group asks for the drops."""
    if spec_class is None:
        return mirror.NO_SPEC
    reason = no_operating_point_reason(spec_class)
    return mirror.UNMEASURED if reason is None else mirror.refused(reason)


def measure(spec: Spec, samples: int = SAMPLES) -> mirror.OperatingPoint | None:
    """The typical DC state that `spec` declares, of its block under test,
    at the nominal condition; None if it refuses them
    (`no_operating_point` in its class statement). The units' spread is
    simulated when asked for, once for each unit and current."""
    condition = next(iter(nominal.resolve(spec.pdk)))
    state = typical_state(type(spec))
    if state is None:
        return None
    bench = state.testbench(spec, condition)
    currents = device_currents(bench, spec.dut, condition)
    spreads: dict[tuple[bytes, float], float] = {}

    def lower(unit: circuit_pb2.Mosfet, amperes: float) -> float:
        key = (unit.SerializeToString(deterministic=True), amperes)
        if key not in spreads:
            spreads[key] = unit_sigma(condition, unit, amperes, samples).lower
        return spreads[key]

    return mirror.OperatingPoint(currents, lower)
