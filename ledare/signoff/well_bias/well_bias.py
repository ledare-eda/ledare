"""The well bias's check of a block's circuit: each body on a net of a port
whose role the PDK's rule asks for, in the sign-off report's findings
(docs/proposals/done/signoff.md, "Well bias").

GF180MCU's LU.9 and LU.10 put n-well taps on the highest potential and the
substrate on the lowest. The check holds them in their static form, by the
roles of the block's ports (decision 6): a body that is an n-well on a net
of a `SUPPLY` port, and one that is the substrate on a net of a `GROUND`
port. Ledare draws no isolated p-well, and a resistor's body is the
substrate under it (`ResistorLayout` in ledare/pdk/pdk.proto), so a
PMOS's body is an n-well, and an NMOS's or a resistor's is the substrate;
so is a diode's, by its class's junction (`DiodeClass.junction`): the
n-well of P+ diffusion in one, its cathode, and the substrate of N+
diffusion in it, its anode.

It holds each second ring so too (`ring_findings`), a ring of the other
region's taps around a stated forward-biased junction's ring (cell.proto's
`GuardRing.around`), whose taps tie an n-well or the substrate that no
device's body names: a well's taps' second ring on a net of a `SUPPLY`
port, GF180MCU's IO.1 (a2) "connected to the most positive supply", and a
substrate's on a net of a `GROUND` port, IO.3 (a2)'s "lowest potential",
read as LU.9 and LU.10 are, from the cells that the layout draws, each
ring's net as the block's module connects it.

It reads the circuit alone, flat: the block's own module and the modules
that it places, at every level, each body's net as the block's module
connects it, so that a child's body on its own port is held where its
parent joins that port. A module of SPICE text, whose bodies it can't
see, is its error. Its item is the device, by its path as every item that
names a device names it (`items.device`: "M3", "X1:M3"). The rule states
no figure, so a finding has value, limit and ratio 0, and every one falls
short; its `context` says where the body is and what the rule asks for.
The descriptor's answer says whether it runs: by its rules (`limits`),
which name the source's rule for each body; a hazard that a deck answers
is DRC's, and one that is unchecked the report lists without a finding."""

from __future__ import annotations

from collections.abc import Iterator, Mapping
from dataclasses import dataclass
from typing import assert_never

from ledare.circuit import circuit_pb2
from ledare.circuit import devices as circuit_devices
from ledare.layout.cell import Cell
from ledare.pdk import pdk_pb2, signoff_pb2
from ledare.signoff import items, report_pb2

HAZARD = "well_bias"

# The role of the port whose net each kind of body must be on, by its name
# (`Port.Role` in ledare/circuit/circuit.proto): an n-well on the highest
# potential, the substrate on the lowest.
_N_WELL = "SUPPLY"
_SUBSTRATE = "GROUND"


class WellBiasError(ValueError):
    """The check can't see a body of the circuit."""


@dataclass(frozen=True)
class Body:
    """A device's body, as the block's own module connects it."""

    # The device, as an item names it (`items.device`).
    device: str
    # Whether it is an n-well, a PMOS's or a P+ diode's, rather than the
    # substrate.
    n_well: bool
    # Its net: of the block's own module, or of a placed module that no
    # port of it joins to one of the block's, by the path of its
    # instances.
    net: str
    path: tuple[str, ...]


# A diode class's junction, by its cell (`junctions`).
Junctions = Mapping[str, pdk_pb2.DiodeClass.Junction]


def junctions(descriptor: pdk_pb2.Pdk) -> dict[str, pdk_pb2.DiodeClass.Junction]:
    """Each diode class's junction, by its cell, which says which of a
    diode's terminals is its body."""
    return {c.cell: c.junction for c in descriptor.diode_classes}


def findings(
    package: circuit_pb2.Package, hazard: signoff_pb2.WellBias, diodes: Junctions
) -> list[report_pb2.SignoffFinding]:
    """The well bias's findings of the circuit `package`, its top module
    the block's: each device whose body isn't on a net of a port of the
    role that its kind asks for, by its item, a diode's by its class's
    junction in `diodes` (`junctions`); none where the PDK doesn't answer
    the hazard by its rules. Raises a WellBiasError where a module is SPICE
    text, whose bodies it can't see."""
    if hazard.WhichOneof("answer") != "limits":
        return []
    modules = {m.name: m for m in package.modules}
    top = modules[package.top]
    roles = {p.name: circuit_pb2.Port.Role.Name(p.role) for p in top.ports}
    found: list[report_pb2.SignoffFinding] = []
    for body in sorted(bodies(modules, top, diodes), key=lambda b: b.device):
        wanted = _N_WELL if body.n_well else _SUBSTRATE
        role = roles.get(body.net) if not body.path else None
        if role != wanted:
            found.append(_finding(body, role, wanted, hazard))
    return found


@dataclass(frozen=True)
class Ring:
    """A second ring, as the block's own module connects its net."""

    # The ring, as an item names it: its name, by the path of the instances
    # that place its cell ("second", "X1:second").
    item: str
    # Whether its taps are a well's, in an n-well, rather than the
    # substrate's.
    n_well: bool
    # The ring that it surrounds.
    around: str
    net: str
    path: tuple[str, ...]


def ring_findings(
    cell: Cell, package: circuit_pb2.Package, hazard: signoff_pb2.WellBias
) -> list[report_pb2.SignoffFinding]:
    """The well bias's findings of the second rings of `cell` and the cells
    that it places (`second_rings`), whose circuit is `package`: each whose
    net isn't a net of a port of the role that its taps' region asks for,
    as a body's (`findings`); none where the PDK doesn't answer the hazard
    by its rules."""
    if hazard.WhichOneof("answer") != "limits":
        return []
    modules = {m.name: m for m in package.modules}
    top = modules[package.top]
    roles = {p.name: circuit_pb2.Port.Role.Name(p.role) for p in top.ports}
    found: list[report_pb2.SignoffFinding] = []
    for ring in second_rings(cell, modules):
        wanted = _N_WELL if ring.n_well else _SUBSTRATE
        role = roles.get(ring.net) if not ring.path else None
        if role != wanted:
            kind, rule = (
                ("an n-well's", hazard.limits.n_well)
                if ring.n_well
                else ("the substrate's", hazard.limits.substrate)
            )
            found.append(
                report_pb2.SignoffFinding(
                    hazard=HAZARD,
                    item=ring.item,
                    source=hazard.source,
                    # The I/O rules' second ring is a rule's, whatever
                    # LU.9's answer says.
                    guideline=False,
                    context=(
                        f"its taps, {kind}, a second ring around ring "
                        f"{ring.around!r}, on {_where(ring.net, ring.path, role)}; "
                        f"{rule} asks for a {wanted} port's net, as the I/O "
                        "latch-up rules ask a second ring's"
                    ),
                )
            )
    return found


def second_rings(
    cell: Cell, modules: Mapping[str, circuit_pb2.Module]
) -> Iterator[Ring]:
    """The second rings of `cell` and of the cells that it places, at every
    level, of the modules `modules` by their names, each on its net as the
    top cell's module connects it; and of the subcells that each cell's
    drawing flattened (`Cell.subcells`), on the cell's nets, each named by
    its path, `<path>/<ring>` (stick_format.md, "Subcells")."""

    def walk(
        part: Cell,
        path: tuple[str, ...],
        outer: Mapping[str, tuple[tuple[str, ...], str]],
    ) -> Iterator[Ring]:
        def net(name: str) -> tuple[tuple[str, ...], str]:
            return outer.get(name, (path, name))

        scoped = [
            (f"{scope.path}/", ring)
            for scope in part.subcells
            for ring in scope.guard_rings
        ]
        for prefix, ring in [*(("", r) for r in part.guard_rings), *scoped]:
            if ring.around:
                where = net(ring.net)
                yield Ring(
                    items.device(path, f"{prefix}{ring.name}"),
                    ring.well,
                    f"{prefix}{ring.around}",
                    where[1],
                    where[0],
                )
        module = modules.get(part.name)
        placed = (
            {i.name: i for i in module.netlist.instances}
            if module is not None and module.WhichOneof("body") == "netlist"
            else {}
        )
        for instance in part.instances:
            connections = placed.get(instance.name)
            yield from walk(
                instance.cell,
                (*path, instance.name),
                {c.port: net(c.net) for c in connections.connections}
                if connections is not None
                else {},
            )

    return walk(cell, (), {})


def _where(net: str, path: tuple[str, ...], role: str | None) -> str:
    """Where a net is, as a finding says it."""
    if path:
        return f"{net} of {'/'.join(path)}, no port of the block"
    if role is None:
        return f"{net}, no port"
    return f"{net}, a {role} port"


def held(package: circuit_pb2.Package, diodes: Junctions) -> int:
    """How many bodies of the circuit `package` the check holds: of every
    MOSFET, resistor and diode, at every level (`bodies`)."""
    modules = {m.name: m for m in package.modules}
    return sum(1 for _ in bodies(modules, modules[package.top], diodes))


def bodies(
    modules: Mapping[str, circuit_pb2.Module],
    top: circuit_pb2.Module,
    diodes: Junctions,
) -> Iterator[Body]:
    """The body of each MOSFET, resistor and diode of module `top` and of
    the modules that it places, at every level, of `modules` by their
    names, on its net as `top` connects it: a diode's by its class's
    junction, by its cell in `diodes`. Raises a WellBiasError on a module
    of SPICE text, a MOSFET without a polarity, or a diode of a cell that
    `diodes` doesn't name."""

    def walk(
        module: circuit_pb2.Module,
        path: tuple[str, ...],
        outer: Mapping[str, tuple[tuple[str, ...], str]],
    ) -> Iterator[Body]:
        """The bodies of `module`, placed by the instances `path`, whose
        ports are on `outer`'s nets."""
        if module.WhichOneof("body") != "netlist":
            what = f"{'/'.join(path)}, a module of" if path else "the block is"
            raise WellBiasError(
                f"{what} SPICE text ({module.name}), whose bodies the check can't see"
            )

        def net(name: str) -> tuple[tuple[str, ...], str]:
            return outer.get(name, (path, name))

        for device in module.netlist.devices:
            kind = circuit_devices.which(device)
            name = items.device(path, device.name)
            match kind:
                case "mosfet":
                    polarity = device.mosfet.polarity
                    if polarity not in (circuit_pb2.NMOS, circuit_pb2.PMOS):
                        raise WellBiasError(f"{name} has no polarity")
                    n_well = polarity == circuit_pb2.PMOS
                    where = net(device.mosfet.b)
                case "pdk_resistor":
                    n_well = False
                    where = net(device.pdk_resistor.body)
                case "pdk_diode":
                    diode = device.pdk_diode
                    junction = diodes.get(diode.cell)
                    if junction == pdk_pb2.DiodeClass.P_IN_NWELL:
                        n_well, where = True, net(diode.c)
                    elif junction == pdk_pb2.DiodeClass.N_IN_SUBSTRATE:
                        n_well, where = False, net(diode.a)
                    else:
                        raise WellBiasError(
                            f"{name}'s cell, {diode.cell}, is of no diode class of the PDK"
                        )
                case (
                    "pdk_capacitor"
                    | "ideal_resistor"
                    | "ideal_capacitor"
                    | "ideal_inductor"
                    | "voltage_source"
                    | "current_source"
                    | "vcvs"
                    | "vccs"
                    | None
                ):
                    continue
                case _:
                    assert_never(kind)
            yield Body(name, n_well, where[1], where[0])
        for instance in module.netlist.instances:
            yield from walk(
                modules[instance.module],
                (*path, instance.name),
                {c.port: net(c.net) for c in instance.connections},
            )

    return walk(top, (), {p.name: ((), p.name) for p in top.ports})


def _finding(
    body: Body, role: str | None, wanted: str, hazard: signoff_pb2.WellBias
) -> report_pb2.SignoffFinding:
    """The finding of `body`, on a net of a port of `role`, or of none,
    where the rule asks for one of `wanted`."""
    rules = hazard.limits
    kind, rule = (
        ("an n-well", rules.n_well)
        if body.n_well
        else ("the substrate", rules.substrate)
    )
    where = _where(body.net, body.path, role)
    return report_pb2.SignoffFinding(
        hazard=HAZARD,
        item=body.device,
        source=hazard.source,
        guideline=hazard.guideline,
        context=f"its body, {kind}, on {where}; {rule} asks for a {wanted} port's net",
    )
