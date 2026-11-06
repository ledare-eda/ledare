"""The well bias's check of a block's circuit: each body on a net of a port
whose role the PDK's rule asks for, in the sign-off report's findings
(ic/ledare/docs/proposals/done/signoff.md, "Well bias").

GF180MCU's LU.9 and LU.10 put n-well taps on the highest potential and the
substrate on the lowest. The check holds them in their static form, by the
roles of the block's ports (decision 6): a body that is an n-well on a net
of a `SUPPLY` port, and one that is the substrate on a net of a `GROUND`
port. Ledare draws no isolated p-well, and a resistor's body is the
substrate under it (`ResistorLayout` in ic/ledare/pdk/pdk.proto), so a
PMOS's body is an n-well, and an NMOS's or a resistor's is the substrate;
so is a diode's, by its class's junction (`DiodeClass.junction`): the
n-well of P+ diffusion in one, its cathode, and the substrate of N+
diffusion in it, its anode.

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

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout.signoff import items, report_pb2
from ic.ledare.pdk import pdk_pb2, signoff_pb2

HAZARD = "well_bias"

# The role of the port whose net each kind of body must be on, by its name
# (`Port.Role` in ic/ledare/circuit/circuit.proto): an n-well on the highest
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
            kind = device.WhichOneof("kind")
            name = items.device(path, device.name)
            if kind == "mosfet":
                polarity = device.mosfet.polarity
                if polarity not in (circuit_pb2.NMOS, circuit_pb2.PMOS):
                    raise WellBiasError(f"{name} has no polarity")
                n_well = polarity == circuit_pb2.PMOS
                where = net(device.mosfet.b)
            elif kind == "pdk_resistor":
                n_well = False
                where = net(device.pdk_resistor.body)
            elif kind == "pdk_diode":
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
            else:
                continue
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
    if body.path:
        where = f"{body.net} of {'/'.join(body.path)}, no port of the block"
    elif role is None:
        where = f"{body.net}, no port"
    else:
        where = f"{body.net}, a {role} port"
    return report_pb2.SignoffFinding(
        hazard=HAZARD,
        item=body.device,
        source=hazard.source,
        guideline=hazard.guideline,
        context=f"its body, {kind}, on {where}; {rule} asks for a {wanted} port's net",
    )
