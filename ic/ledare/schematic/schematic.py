"""Building circuits: blocks, netlists, drawings and schematic generators.

A schematic generator is a pure function from a block's parameters (a proto
message) and a PDK to a `Block`. Most generators are written with the
`@schematic` decorator: an ASCII drawing for the topology, and a function that
returns the parts placed in it. Structure that follows from parameters, such as
arrays, and wiring that only connects pins to named nets are written with
`@generator` and a `Netlist`.
"""

from __future__ import annotations

import dataclasses
import re
from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass, field
from types import MappingProxyType
from typing import Any, Generic, Literal, TypeVar

from google.protobuf.message import Message

from ic.ledare.circuit import canonical, circuit_pb2, validate
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic import drawing as drawing_parser
from ic.ledare.schematic.parts import DevicePart, Part
from ic.ledare.sim.gradient import Places

Direction = circuit_pb2.Port.Direction
Role = circuit_pb2.Port.Role
# Where a parent joins a port in a layout (see `PortSpec`).
Edge = Literal["top", "bottom"]

_NAME = re.compile(r"^[A-Za-z_][A-Za-z0-9_]*$")
_EDGES: Mapping[Edge, circuit_pb2.Port.Edge] = {
    "top": circuit_pb2.Port.TOP,
    "bottom": circuit_pb2.Port.BOTTOM,
}

# How well the members of a matched group must match, from the least to the
# most that a level asks of the layout (see `Netlist.match`).
Level = Literal["minimal", "moderate", "precise"]
_LEVELS: dict[Level, circuit_pb2.MatchGroup.Level] = {
    "minimal": circuit_pb2.MatchGroup.MINIMAL,
    "moderate": circuit_pb2.MatchGroup.MODERATE,
    "precise": circuit_pb2.MatchGroup.PRECISE,
}

# Matched groups, as `@schematic` takes them: each group's members, and its
# level.
Matching = Mapping[tuple[str, ...], Level]


class SchematicError(ValueError):
    """A schematic is malformed: unknown parts, unconnected pins, ..."""


def level(value: circuit_pb2.MatchGroup.Level) -> Level:
    """The level that a `MatchGroup.Level` field of a block's parameters
    gives, for variants of one schematic that set their groups' levels in
    their parameters, with `matching=` a function of them (as the OTA's
    do). A level that isn't set is an error, as a group without one says
    nothing that a check can act on.
    """
    for name, number in _LEVELS.items():
        if number == value:
            return name
    raise SchematicError(
        f"no matching level {circuit_pb2.MatchGroup.Level.Name(value)} (MINIMAL, "
        "MODERATE or PRECISE)"
    )


@dataclass(frozen=True)
class PortSpec:
    """A port: its name, direction and role, and where a parent joins it in
    a layout (`edge`): at the cell's top or bottom edge, or, if None,
    anywhere along the cell's height. The edge is intent, which the block's
    layout must keep (its rows' pins must reach it) and a parent may rely
    on; it has no effect on simulation."""

    name: str
    direction: Direction = circuit_pb2.Port.INOUT
    role: Role = circuit_pb2.Port.SIGNAL
    edge: Edge | None = None

    def proto(self) -> circuit_pb2.Port:
        port = circuit_pb2.Port(
            name=self.name, direction=self.direction, role=self.role
        )
        if self.edge is not None:
            if self.edge not in _EDGES:
                raise SchematicError(
                    f"port {self.name}'s edge is {self.edge!r}; a port's edge is "
                    '"top" or "bottom", or None for anywhere'
                )
            port.edge = _EDGES[self.edge]
        return port


def inp(name: str, *, edge: Edge | None = None) -> PortSpec:
    """An input signal port."""
    return PortSpec(name, circuit_pb2.Port.INPUT, circuit_pb2.Port.SIGNAL, edge)


def out(name: str, *, edge: Edge | None = None) -> PortSpec:
    """An output signal port."""
    return PortSpec(name, circuit_pb2.Port.OUTPUT, circuit_pb2.Port.SIGNAL, edge)


def inout(name: str, *, edge: Edge | None = None) -> PortSpec:
    """A bidirectional signal port."""
    return PortSpec(name, circuit_pb2.Port.INOUT, circuit_pb2.Port.SIGNAL, edge)


def supply(name: str, *, edge: Edge | None = None) -> PortSpec:
    return PortSpec(name, circuit_pb2.Port.INOUT, circuit_pb2.Port.SUPPLY, edge)


def ground(name: str, *, edge: Edge | None = None) -> PortSpec:
    return PortSpec(name, circuit_pb2.Port.INOUT, circuit_pb2.Port.GROUND, edge)


def bias(name: str, *, edge: Edge | None = None) -> PortSpec:
    return PortSpec(name, circuit_pb2.Port.INPUT, circuit_pb2.Port.BIAS, edge)


def clock(name: str, *, edge: Edge | None = None) -> PortSpec:
    return PortSpec(name, circuit_pb2.Port.INPUT, circuit_pb2.Port.CLOCK, edge)


@dataclass(frozen=True)
class Origin:
    """How a generator made a block: the generator, and a copy of the
    parameters it was given."""

    generator: Generator[Any]
    params: Message


@dataclass(frozen=True)
class Block(Part):
    """A module, together with every module it instantiates.

    Placing a block in a schematic instantiates its module.
    """

    package: circuit_pb2.Package
    # How the block was made, if by a generator; layouts use it to lay out
    # the blocks a block instantiates. Neither this nor `_blocks` is part of
    # the circuit, so blocks of the same circuit are equal however they were
    # made.
    origin: Origin | None = field(default=None, compare=False)
    # The blocks placed in the module, by instance name.
    _blocks: Mapping[str, Block] = field(
        default_factory=dict, compare=False, repr=False
    )
    # Where the fingers of the block's MOSFETs are in its layout, and of
    # those of the blocks it places, for simulations under a gradient (see
    # ic/ledare/sim/gradient.py): given to a block under test that has a
    # layout generator, from its drawn cell before layout and from the
    # extraction after it (ic/ledare/layout/places.py). Not part of the
    # circuit either, which doesn't depend on its layout.
    places: Places | None = field(default=None, compare=False, repr=False)

    @property
    def name(self) -> str:
        return self.package.top

    def instance(self, name: str) -> Block:
        """The block placed in this block's module as instance `name`."""
        block = self._blocks.get(name)
        if block is None:
            known = ", ".join(sorted(self._blocks)) or "none"
            raise SchematicError(
                f"{self.name} has no instance {name!r} (its instances: {known})"
            )
        return block

    @property
    def blocks(self) -> Mapping[str, Block]:
        """The blocks placed in this block's module, by instance name."""
        return MappingProxyType(dict(self._blocks))

    @property
    def module(self) -> circuit_pb2.Module:
        return next(m for m in self.package.modules if m.name == self.package.top)

    @property
    def pins(self) -> tuple[str, ...]:
        return tuple(port.name for port in self.module.ports)

    @property
    def edges(self) -> dict[str, Edge]:
        """The edges that the ports declare, by port: where a parent joins
        them in a layout (see `PortSpec`). Ports that declare none, which a
        parent may join anywhere, are left out."""
        named = {value: edge for edge, value in _EDGES.items()}
        return {
            port.name: named[port.edge]
            for port in self.module.ports
            if port.edge in named
        }

    @property
    def ideal(self) -> bool:
        return self.module.kind != circuit_pb2.Module.MANUFACTURABLE


@dataclass
class Netlist:
    """A module under construction: parts connected to named nets."""

    kind: circuit_pb2.Module.Kind = circuit_pb2.Module.MANUFACTURABLE
    _nets: set[str] = field(default_factory=set)
    _devices: list[circuit_pb2.Device] = field(default_factory=list)
    _instances: list[circuit_pb2.Instance] = field(default_factory=list)
    _modules: dict[str, circuit_pb2.Module] = field(default_factory=dict)
    _constraints: list[circuit_pb2.Constraint] = field(default_factory=list)
    _names: set[str] = field(default_factory=set)
    _blocks: dict[str, Block] = field(default_factory=dict)

    def net(self, name: str) -> str:
        """Declares a net, for example one that is only a port. Returns `name`."""
        self._nets.add(name)
        return name

    def add(self, name: str, part: Part, **nets: str) -> None:
        """Places `part` as `name`, with each pin connected to a net."""
        self.place(name, part, nets)

    def place(self, name: str, part: Part, nets: Mapping[str, str]) -> None:
        """Like `add`, with the connections as a mapping from pin to net."""
        if not _NAME.match(name):
            raise SchematicError(f"invalid part name {name!r}")
        if name in self._names:
            raise SchematicError(f"part {name} is placed more than once")
        unknown = sorted(set(nets) - set(part.pins))
        if unknown:
            raise SchematicError(
                f"part {name} has no pin {', '.join(unknown)} "
                f"(its pins are {', '.join(part.pins)})"
            )
        unconnected = [pin for pin in part.pins if not nets.get(pin)]
        if unconnected:
            raise SchematicError(
                f"pin {', '.join(unconnected)} of part {name} is not connected"
            )
        if part.ideal and self.kind == circuit_pb2.Module.MANUFACTURABLE:
            raise SchematicError(
                f"part {name} is ideal (a testbench element) but this is a "
                "manufacturable block"
            )
        self._names.add(name)
        self._nets.update(nets.values())
        if isinstance(part, DevicePart):
            self._devices.append(part.device(name, nets))
        elif isinstance(part, Block):
            self._add_instance(name, part, nets)
        else:
            raise SchematicError(f"cannot place {type(part).__name__} {name}")

    def _add_instance(self, name: str, block: Block, nets: Mapping[str, str]) -> None:
        for module in block.package.modules:
            existing = self._modules.get(module.name)
            if existing is not None and existing != module:
                raise SchematicError(f"two different modules are named {module.name}")
            self._modules[module.name] = module
        instance = circuit_pb2.Instance(name=name, module=block.name)
        for pin in block.pins:
            instance.connections.add(port=pin, net=nets[pin])
        self._instances.append(instance)
        self._blocks[name] = block

    def match(self, *members: str, level: Level) -> None:
        """Declares that parts must match, at `level`: "minimal",
        "moderate" or "precise", each a set of layout techniques that asks
        for everything the one below it does (see "Symmetry and matching" in
        ic/ledare/docs/concepts.md). The members are two or more parts of
        one kind, each a whole number of one unit: MOSFETs of one polarity,
        cell, finger width and length; PDK resistors or capacitors of one
        cell, width and length; or instances of one module. A member is as
        many units as its fingers times its multiplier (a resistor's or
        capacitor's multiplier), so members of different numbers state a
        ratio, such as a current mirror's 1 : 2. A part may be in more than
        one group, at different levels, but no two groups have the same
        members. A group says how well its members match however a layout
        arranges them; parts that a layout draws as each other's mirror
        image are pairs (see `symmetric` and `mirrored`), whether or not
        they are in a group."""
        if level not in _LEVELS:
            raise SchematicError(
                f"{'/'.join(members)}: no matching level {level!r} (minimal, "
                "moderate or precise)"
            )
        self._constraints.append(
            circuit_pb2.Constraint(
                match=circuit_pb2.MatchGroup(members=members, level=_LEVELS[level])
            )
        )

    def symmetric(self, a: str, b: str) -> None:
        """Declares that two parts are each other's mirror image, such as the
        transistors of a differential pair. The pairs must be a symmetry of
        the circuit (see ic/ledare/circuit/symmetry.py), and post-layout, the
        mirror images of nets must have the same parasitics. Pairs that a
        layout mirrors, but that are no symmetry of the circuit, are mirrored
        pairs (see `mirrored`)."""
        self._constraints.append(
            circuit_pb2.Constraint(symmetry=circuit_pb2.SymmetryPair(a=a, b=b))
        )

    def mirrored(self, a: str, b: str) -> None:
        """Declares that a layout draws two parts as each other's mirror
        image to match them, in a circuit that isn't symmetric about them,
        such as the current-mirror load of a five-transistor OTA, whose
        diode is on one side. The parts must be alike, and in no symmetry of
        the circuit, as a differential pair is with its loads (they would be
        symmetric pairs), and post-layout, the nets that they give a mirror
        image must have the same parasitics as it (see `partial` in
        ic/ledare/circuit/symmetry.py)."""
        self._constraints.append(
            circuit_pb2.Constraint(mirrored=circuit_pb2.MirroredPair(a=a, b=b))
        )

    def build(self, base_name: str, ports: Sequence[PortSpec]) -> Block:
        """Finishes the module.

        The module is named `base_name` followed by a hash of its content, so
        that modules with different contents never share a name.
        """
        missing = [port.name for port in ports if port.name not in self._nets]
        if missing:
            raise SchematicError(
                f"port {', '.join(missing)} of {base_name} is not connected to "
                "anything (in a drawing, label the net)"
            )
        module = circuit_pb2.Module(
            kind=self.kind,
            ports=[port.proto() for port in ports],
            netlist=circuit_pb2.Netlist(
                nets=sorted(self._nets),
                instances=self._instances,
                devices=self._devices,
                constraints=self._constraints,
            ),
        )
        package = circuit_pb2.Package(top="", modules=[*self._modules.values(), module])
        digest = canonical.module_hash(package, "")
        module_name = f"{base_name}_{digest[:12]}"
        for candidate in package.modules:
            if candidate.name == "":
                candidate.name = module_name
        package.top = module_name
        package = canonical.canonicalize(package)
        validate.validate(package)
        return Block(package, _blocks=dict(self._blocks))


def draw(
    text: str,
    parts: Mapping[str, Part],
    kind: circuit_pb2.Module.Kind = circuit_pb2.Module.MANUFACTURABLE,
) -> Netlist:
    """Places `parts` (by element name) as connected in the drawing `text`."""
    connectivity = drawing_parser.parse(
        text, {name: part.pins for name, part in parts.items()}
    )
    drawn = {element.name: element for element in connectivity.elements}
    missing = sorted(set(parts) - set(drawn))
    if missing:
        raise SchematicError(f"part {', '.join(missing)} is not in the drawing")
    extra = sorted(set(drawn) - set(parts))
    if extra:
        raise SchematicError(f"element {', '.join(extra)} in the drawing has no part")
    # A pin whose net reaches nothing else (e.g. a pin label without a wire)
    # is almost always a forgotten connection.
    pins_on_net: dict[str, int] = {}
    for element in connectivity.elements:
        for pin in element.pins:
            if pin.net:
                pins_on_net[pin.net] = pins_on_net.get(pin.net, 0) + 1
    labeled = set(connectivity.labeled_nets)
    netlist = Netlist(kind=kind)
    for label in connectivity.labeled_nets:
        netlist.net(label)
    for name in sorted(parts):
        element = drawn[name]
        dangling = [
            pin.pin
            for pin in element.pins
            if pin.net and pin.net not in labeled and pins_on_net[pin.net] == 1
        ]
        if dangling:
            raise SchematicError(
                f"line {element.line}, column {element.column}: pin "
                f"{', '.join(dangling)} of {name} is connected to nothing else"
            )
        unconnected = [pin.pin for pin in element.pins if not pin.net]
        if unconnected:
            raise SchematicError(
                f"line {element.line}, column {element.column}: pin "
                f"{', '.join(unconnected)} of {name} is not connected"
            )
        netlist.place(name, parts[name], {pin.pin: pin.net for pin in element.pins})
    return netlist


P = TypeVar("P", bound=Message)


def _function_name(function: object) -> str:
    name = getattr(function, "__name__", None)
    if not isinstance(name, str):
        raise TypeError(f"{function!r} has no name")
    return name


class Generator(Generic[P]):
    """A schematic generator: a function from parameters and a PDK to a Block.

    Generators are pure, so results are cached by parameters and PDK.
    """

    def __init__(
        self, name: str, params_type: type[P], build: Callable[[P, Pdk], Block]
    ) -> None:
        self.name = name
        # The message type of the generator's parameters.
        self.params_type = params_type
        self._build = build
        self._cache: dict[tuple[str, bytes, str], Block] = {}

    def build_uncached(self, params: P, pdk: Pdk) -> Block:
        """Builds the block without the cache, e.g. to check determinism."""
        self._check(params)
        copy = type(params)()
        copy.CopyFrom(params)
        return dataclasses.replace(self._build(params, pdk), origin=Origin(self, copy))

    def _check(self, params: P) -> None:
        if not isinstance(params, self.params_type):
            raise TypeError(
                f"{self.name} takes {self.params_type.__name__} parameters, "
                f"not {type(params).__name__}"
            )
        # Parameter files are checked when they are read; parameters that a
        # generator computes for another, here.
        missing: list[str] = getattr(params, "FindInitializationErrors")()
        if missing:
            raise SchematicError(
                f"{self.name}: required parameters are not set: {', '.join(missing)}"
            )

    def __call__(self, params: P, pdk: Pdk) -> Block:
        self._check(params)
        key = (
            f"{type(params).__module__}.{type(params).__qualname__}",
            params.SerializeToString(deterministic=True),
            pdk.name,
        )
        block = self._cache.get(key)
        if block is None:
            block = self.build_uncached(params, pdk)
            self._cache[key] = block
        return block


def schematic(
    *,
    params: type[P],
    ports: Sequence[PortSpec],
    drawing: str | Callable[[P], str],
    symmetric: Sequence[tuple[str, str]] = (),
    mirrored: Sequence[tuple[str, str]] = (),
    matching: Matching | Callable[[P], Matching] | None = None,
) -> Callable[[Callable[[P, Pdk], Mapping[str, Part]]], Generator[P]]:
    """Declares a schematic generator drawn as ASCII art.

    `params` is the message type of the generator's parameters. The decorated
    function returns the parts placed in the drawing, by element name. The
    drawing is one for every variant, or a function from the parameters to
    it, for variants that have parts that others don't (the mirror bank's
    schematic dummy, which its layout may draw without). The ports are
    labeled nets in the drawing. `symmetric` are pairs of parts
    that are each other's mirror image (see `Netlist.symmetric`), and
    `mirrored` pairs that a layout mirrors to match them, though they are no
    symmetry of the circuit (see `Netlist.mirrored`). `matching` are the
    matched groups, each group's members with its level
    (`{("M1", "M2"): "precise"}`; see `Netlist.match`), or a function from
    the parameters to them, for variants of one schematic that set their
    levels in their parameters.
    """

    def decorator(function: Callable[[P, Pdk], Mapping[str, Part]]) -> Generator[P]:
        name = _function_name(function)

        def build(params: P, pdk: Pdk) -> Block:
            text = drawing if isinstance(drawing, str) else drawing(params)
            netlist = draw(text, function(params, pdk))
            for a, b in symmetric:
                netlist.symmetric(a, b)
            for a, b in mirrored:
                netlist.mirrored(a, b)
            if matching is None:
                groups: Matching = {}
            elif isinstance(matching, Mapping):
                groups = matching
            else:
                groups = matching(params)
            for members, level in groups.items():
                netlist.match(*members, level=level)
            return netlist.build(name, ports)

        return Generator(name, params, build)

    return decorator


def generator(
    *, params: type[P], ports: Sequence[PortSpec] | Callable[[P], Sequence[PortSpec]]
) -> Callable[[Callable[[P, Pdk, Netlist], None]], Generator[P]]:
    """Declares a schematic generator written as code.

    `params` is the message type of the generator's parameters. The decorated
    function adds parts to the Netlist it is given. `ports` are the block's
    ports, or a function from its parameters to them, for blocks whose ports
    follow from their parameters (e.g. an array's inputs).
    """

    def decorator(function: Callable[[P, Pdk, Netlist], None]) -> Generator[P]:
        name = _function_name(function)

        def build(params: P, pdk: Pdk) -> Block:
            netlist = Netlist()
            function(params, pdk, netlist)
            if isinstance(ports, Sequence):
                return netlist.build(name, ports)
            return netlist.build(name, ports(params))

        return Generator(name, params, build)

    return decorator


GROUND = "gnd"


def testbench(drawing: str, parts: Mapping[str, Part]) -> Block:
    """A testbench drawn as ASCII art. The net labeled [gnd] is ground."""
    return draw(drawing, parts, circuit_pb2.Module.TESTBENCH).build(
        "testbench", [ground(GROUND)]
    )
