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
"""

from __future__ import annotations

from collections.abc import Callable, Mapping
from dataclasses import dataclass

from ic.ledare.circuit import circuit_pb2, devices
from ic.ledare.layout import mirror, names
from ic.ledare.parallel import map_conditions
from ic.ledare.schematic import parts
from ic.ledare.schematic.schematic import (
    GROUND,
    Block,
    Netlist,
    SchematicError,
    ground,
)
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
    modules = {module.name: module for module in bench.package.modules}
    found: list[tuple[str, circuit_pb2.Device, dict[str, _Where]]] = []

    def walk(
        module: circuit_pb2.Module,
        flat: Callable[[str], str],
        path: tuple[str, ...],
        outer: Mapping[str, _Where],
    ) -> None:
        """The devices of `module`, at `path` in the testbench, whose ports
        are `outer`'s nets."""

        def where(net: str) -> _Where:
            return outer.get(net, (*path, net))

        for device in module.netlist.devices:
            found.append(
                (
                    flat(device.name),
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
                {c.port: where(c.net) for c in inner.connections},
            )

    walk(
        modules[dut.name],
        lambda name: name,
        (instance.name,),
        {c.port: (c.net,) for c in instance.connections},
    )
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
    differences = map_conditions(
        lambda sample: unit_difference(sample, bench),
        _monte_carlo_conditions(condition, samples),
    )
    return sigma(differences)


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
