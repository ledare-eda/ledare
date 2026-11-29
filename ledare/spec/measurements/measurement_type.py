# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The interface of a measurement type, and what a type plans and reads.

A measurement type is the Python that a kind of measurement needs, and the
only Python of a bench in data (docs/measurement_types.md). It gives
`MeasurementType`'s members, an interface in the manner of a Java
interface, and inherits nothing: what types share is a function that they
call (decisions/specs.md, "`MeasurementType` is an interface, ..."). Its
roles, what an instance binds of its fixture, are fields of its parameters
message whose types are `ledare.Net`, `ledare.Source` and `ledare.Probe`
(roles.proto), which `roles` lists, and which it reads through its
`Fixture`.

`ledare_measurement` (measurement.bzl) builds a type into a program of its
own, which program.py serves: it plans an instance's simulations at a
condition, and extracts its result from their results, protos in and out;
and of a type that shows (`Shows`), draws the figure of a result that it
extracted, for a spec view.
"""

from __future__ import annotations

from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from enum import Enum
from typing import Protocol, TypeAlias, TypeVar, runtime_checkable

from google.protobuf.descriptor import FieldDescriptor
from google.protobuf.message import Message

from ledare.circuit import circuit_pb2
from ledare.pdk import pdk_pb2
from ledare.schematic import parts
from ledare.schematic.schematic import Block
from ledare.sim.simulator import Analysis, Result, SimulationError, probed
from ledare.spec.conditions import Condition
from ledare.spec.measurements import roles_pb2
from ledare.spec.measurements.figure_pb2 import Figure

P = TypeVar("P", bound=Message)
R = TypeVar("R", bound=Message, covariant=True)


class RoleError(ValueError):
    """A role that an instance leaves unbound, or binds to what its fixture
    doesn't have of the role's kind."""


class Role(Enum):
    """A kind of role, by the full name of its message (roles.proto)."""

    NET = "ledare.Net"
    SOURCE = "ledare.Source"
    PROBE = "ledare.Probe"


def roles(parameters: type[Message]) -> dict[str, tuple[Role, bool]]:
    """The roles of a type whose parameters message is `parameters`, its
    fields whose type is a role's message, by their names: each its kind,
    and whether it is repeated, in the fields' order."""
    descriptor = parameters.DESCRIPTOR
    assert descriptor is not None
    kinds = {role.value: role for role in Role}
    found: dict[str, tuple[Role, bool]] = {}
    for field in descriptor.fields:
        if field.message_type is None:
            continue
        role = kinds.get(field.message_type.full_name)
        if role is not None:
            found[field.name] = (role, field.label == FieldDescriptor.LABEL_REPEATED)
    return found


@dataclass(frozen=True)
class ProbedNet:
    """A net inside the block under test that a `ledare.Probe` role binds
    (`Fixture.probe`): the instances that hold it, outermost first, and its
    name inside the innermost, by which a result reads it
    (`Result.v(net, inside=inside)`)."""

    inside: tuple[str, ...]
    net: str

    @property
    def name(self) -> str:
        """The name by which a type gives its figure, beside the fixture's
        nets': its path inside its outermost instance, `tail` of
        `DUT.tail`, `R1.b` of `DUT.R1.b`, a net whose name holds a dot, and
        `X1.mid` of `DUT.X1.mid`, the same before layout and after it,
        which the checker of benches reads of the path alone
        (ledare/spec/format/check.rs)."""
        return ".".join((*self.inside[1:], self.net))


@dataclass(frozen=True)
class Fixture:
    """A fixture as built, on which an instance measures: its testbench,
    whose own module's elements and nets are the fixture's and whose
    instances place the DUT, and the PDK of its condition, whose cells a
    module of SPICE text, an extracted block's, places (`pdk`; none
    without one). A type reads it through its roles, `net`, `source` and
    `probe`, which refuse a role that names what the testbench doesn't have
    of the role's kind. A simulation that drives a source otherwise says so
    (`Drive`): the program gives each call a fixture of its own and lowers
    its simulations from another, which no type sees, so that what a type
    does to its fixture reaches no request."""

    testbench: Block
    pdk: pdk_pb2.Pdk | None = None

    def net(self, role: roles_pb2.Net) -> str:
        """The name of the net that `role` binds, a net of the testbench's
        own module; raises RoleError where it has none of the name."""
        if role.name not in self.testbench.module.netlist.nets:
            raise RoleError(
                f"the fixture has no net {role.name!r} (its nets: "
                f"{', '.join(self.testbench.module.netlist.nets)})"
            )
        return role.name

    def source(self, role: roles_pb2.Source) -> circuit_pb2.Device:
        """A copy of the voltage source that `role` binds, an element of the
        testbench's own module of the kind `voltage_source`; raises
        RoleError where it has no element of the name, or one of another
        kind."""
        devices = self.testbench.module.netlist.devices
        device = next((d for d in devices if d.name == role.name), None)
        if device is None:
            raise RoleError(
                f"the fixture has no element {role.name!r} (its elements: "
                f"{', '.join(d.name for d in devices)})"
            )
        kind = device.WhichOneof("kind")
        if kind != "voltage_source":
            raise RoleError(
                f"the fixture's {role.name} is a {kind}, not a voltage source"
            )
        found = circuit_pb2.Device()
        found.CopyFrom(device)
        return found

    def probe(self, role: roles_pb2.Probe) -> ProbedNet:
        """The net inside an instance of the testbench that `role` names by
        its path, `DUT.tail`, as the simulator walks the testbench to save
        it (`Simulation.probes`; `ledare.sim.simulator.probed`): a module's
        net of the name before its instance's, so that `DUT.R1.b` is DUT's
        net `R1.b`, and in SPICE text, an extracted block's, a net of its
        netlist, on the fixture's PDK. Raises RoleError where the path
        names no instance of the testbench's own module and a net inside
        it. The net itself the simulation saves, which an extracted block
        holds by its schematic's name (decisions/verification.md, "The
        extracted netlist retains schematic net names ...")."""
        if "." not in role.name:
            raise RoleError(
                f"the probe {role.name!r} isn't a path of an instance and a net "
                "inside it, as DUT.tail"
            )
        try:
            found = probed(self.testbench, role.name, self.pdk)
        except SimulationError as error:
            raise RoleError(f"the fixture's {error}") from error
        return ProbedNet(found.inside, found.net)


@dataclass(frozen=True, init=False)
class Drive:
    """A source of the fixture that one simulation drives otherwise than
    the fixture does: its element's name, or the `ledare.Source` role that
    binds it, and its value in that simulation, DC, AC and waveform alike,
    as circuit.proto's `SourceValue` holds an element's, which replaces the
    fixture's. Made with `drive`; it holds the value's bytes, so that what
    made it can't change it after."""

    source: str
    _value: bytes

    def __init__(
        self, source: str | roles_pb2.Source, value: circuit_pb2.SourceValue
    ) -> None:
        name = source.name if isinstance(source, roles_pb2.Source) else source
        object.__setattr__(self, "source", name)
        object.__setattr__(self, "_value", value.SerializeToString(deterministic=True))

    @property
    def value(self) -> circuit_pb2.SourceValue:
        """A copy of the value."""
        return circuit_pb2.SourceValue.FromString(self._value)


def drive(
    source: str | roles_pb2.Source,
    dc: float = 0,
    *,
    ac: float = 0,
    ac_phase_degrees: float = 0,
    transient: circuit_pb2.Pulse
    | circuit_pb2.Sine
    | Sequence[tuple[float, float]]
    | None = None,
) -> Drive:
    """`source` driven at `dc`, `ac` and `transient`, as `parts.vsource`
    would make its value: a pulse(), a sine(), or piecewise linear (time,
    value) points."""
    part = parts.vsource(
        dc, ac=ac, ac_phase_degrees=ac_phase_degrees, transient=transient
    )
    return Drive(source, part.template.voltage_source.value)


@dataclass(frozen=True)
class Simulation:
    """A simulation that a type plans: its analyses, in their order, each
    one of the framework's, `Op`, `Dc`, `Ac`, `Tran` or `Noise`, of its
    instance's fixture at the condition that the plan is given, the nets
    inside the fixture's instances that it saves (`probes`, as "DUT.mid"),
    and the sources that it drives otherwise than the fixture (`drives`),
    each once, as the stages of a comparator's search drive its inputs'
    sources with each stage's differences. The program takes a copy of it
    as the plan returns (protocol.py, `taken`)."""

    analyses: tuple[Analysis, ...]
    probes: tuple[str, ...] = ()
    drives: tuple[Drive, ...] = ()


@dataclass(frozen=True)
class Step:
    """A stage of a search of several stages: its simulations, and the
    state that its next advance, or its extraction, is given."""

    simulations: tuple[Simulation, ...]
    state: Message


@dataclass(frozen=True)
class Done:
    """A search's end: its last state, which its extraction reads."""

    state: Message


# What a plan gives: a simulation, several, or a search's first stage.
Plan: TypeAlias = Simulation | tuple[Simulation, ...] | Step


@dataclass(frozen=True)
class Results:
    """The results of an instance's last stage: each of its simulations',
    in its plan's order, as each analysis's `Result`, in its order; and of
    a search, its last state."""

    sessions: tuple[tuple[Result, ...], ...]
    state: Message | None = None


class MeasurementType(Protocol[P, R]):
    """A kind of measurement: what a type gives, and nothing that it
    inherits.

    `parameters` is its parameters message, whose quantities state their
    dimensions and whose role fields (`roles`) are its interface, and
    `result` its result message. `plan` gives an instance's simulations at
    `condition` on `fixture`, of a search its first `Step`; `extract` its
    result from their results, leaving unset a figure that it can't find,
    as a crossing that never comes, and raising for a result that it can't
    read at all."""

    @property
    def parameters(self) -> type[P]: ...

    @property
    def result(self) -> type[R]: ...

    def plan(self, parameters: P, fixture: Fixture, condition: Condition) -> Plan: ...

    def extract(self, parameters: P, fixture: Fixture, results: Results) -> R: ...


@runtime_checkable
class Shows(Protocol):
    """A type that shows the figure that it judges of a call's result:
    `show` is given what `extract` was, and the result that it gave, and
    builds the figure (figure.py) of what `extract` reads, of its own
    parameters' and result's types, with the points
    that the result's fields are, where each lies on an axis, and how it
    is read, in a sentence. It shares its computation with `extract`, so
    that what it shows is what was judged. No check calls it; a spec view
    does (decisions/specs.md, "A measurement type shows the figure that it
    judges, ...")."""

    def show(
        self, parameters: Message, fixture: Fixture, results: Results, result: Message
    ) -> Figure: ...


@runtime_checkable
class Search(MeasurementType[P, R], Protocol):
    """A type that searches over several stages: its plan gives its first
    `Step`, and `advance` the next from the last's results, or `Done`, in
    at most `max_stages` stages, its plan's the first. Its description
    states the limit (program.py, `describe`), which the program holds
    each advance to, and the runner too."""

    @property
    def max_stages(self) -> int: ...

    def advance(
        self, parameters: P, fixture: Fixture, condition: Condition, results: Results
    ) -> Step | Done: ...


def bound_roles(parameters: Message, fixture: Fixture) -> Mapping[str, tuple[str, ...]]:
    """The names that `parameters`' roles bind, each checked against
    `fixture` (`Fixture.net`, `Fixture.source`, `Fixture.probe`), by role;
    raises RoleError
    for a role that is unbound, a singular one that is unset, or one that
    names what the fixture doesn't have of its kind."""
    bound: dict[str, tuple[str, ...]] = {}
    for name, (role, repeated) in roles(type(parameters)).items():
        values = (
            list(getattr(parameters, name))
            if repeated
            else ([getattr(parameters, name)] if parameters.HasField(name) else [])
        )
        if not repeated and not values:
            raise RoleError(f"the role {name} is unbound")
        names: list[str] = []
        for value in values:
            try:
                match role:
                    case Role.NET:
                        names.append(fixture.net(value))
                    case Role.SOURCE:
                        fixture.source(value)
                        names.append(value.name)
                    case Role.PROBE:
                        fixture.probe(value)
                        names.append(value.name)
            except RoleError as error:
                raise RoleError(f"the role {name}: {error}") from None
        bound[name] = tuple(names)
    return bound
