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
from ic.ledare.circuit import intents as circuit_intents
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic import drawing as drawing_parser
from ic.ledare.schematic.intents import EffectiveIntent, Intent, describe
from ic.ledare.schematic.parts import DevicePart, Part
from ic.ledare.sim.gradient import Places
from ic.ledare.sim.mismatch import Units

Direction = circuit_pb2.Port.Direction
Role = circuit_pb2.Port.Role
# Where a parent joins a port in a layout (see `PortSpec`).
Edge = Literal["top", "bottom", "left", "right"]

_NAME = re.compile(r"^[A-Za-z_][A-Za-z0-9_]*$")
_EDGES: Mapping[Edge, circuit_pb2.Port.Edge] = {
    "top": circuit_pb2.Port.TOP,
    "bottom": circuit_pb2.Port.BOTTOM,
    "left": circuit_pb2.Port.LEFT,
    "right": circuit_pb2.Port.RIGHT,
}


class SchematicError(ValueError):
    """A schematic is malformed: unknown parts, unconnected pins, ..."""


@dataclass(frozen=True)
class PortSpec:
    """A port: its name, direction and role, and where a parent joins it in
    a layout (`edge`): at the cell's top, bottom, left or right edge, or, if
    None, where the layout's pins are, at no edge promised. The edge is
    intent, which the
    block's layout must keep (its pins must reach it) and a parent may rely
    on; it has no effect on simulation. A clock port may state its
    `complement`, the clock port that is high while it is low, which states
    it back, as a dummy switch's gate is on its switch's clock's
    (`clock`)."""

    name: str
    direction: Direction = circuit_pb2.Port.INOUT
    role: Role = circuit_pb2.Port.SIGNAL
    edge: Edge | None = None
    complement: str = ""

    def proto(self) -> circuit_pb2.Port:
        port = circuit_pb2.Port(
            name=self.name,
            direction=self.direction,
            role=self.role,
            complement=self.complement,
        )
        if self.edge is not None:
            if self.edge not in _EDGES:
                raise SchematicError(
                    f"port {self.name}'s edge is {self.edge!r}; a port's edge is "
                    '"top", "bottom", "left" or "right", or None for none'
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


def clock(name: str, *, edge: Edge | None = None, complement: str = "") -> PortSpec:
    """A clock port; with `complement`, the clock port that is its
    complement, high while it is low, which the gates of the dummy switches
    of the switches that it drives are on (`DummySwitch` in intents.py).
    Both ports state it, each naming the other:

        clock("clk", complement="clkb"), clock("clkb", complement="clk")

    Validation refuses a complement that one port states alone, and one
    that names a third port as its own."""
    return PortSpec(
        name, circuit_pb2.Port.INPUT, circuit_pb2.Port.CLOCK, edge, complement
    )


@dataclass(frozen=True)
class Origin:
    """How a generator made a block: the generator, and a copy of the
    parameters it was given."""

    generator: Generator[Any]
    parameters: Message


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
    # Of an extracted block, which unit of which schematic device each of
    # its devices of a cell that varies is, for the mismatch that Monte
    # Carlo samples deal by device (see ic/ledare/sim/mismatch.py): given
    # with its places, from the extraction and the drawn cell.
    units: Units | None = field(default=None, compare=False, repr=False)
    # Of an extracted block, the scale of Ledare's estimate of each finger's
    # stress, which the netlister writes on each of its MOSFETs' instances
    # (see ic/ledare/sim/stress.py): 1 the estimate's own, 0 where the block
    # declines it, or the block's own scale, given by a spec check from the
    # block's choice, or by a tool from what a check's report records of it
    # (ic/ledare/spec/runner.py, `with_stress`, `with_recorded_stress`).
    # On a PDK whose subcircuits take it, the netlister refuses an extracted
    # MOSFET's instance without one. Not part of the circuit, but of a plan's
    # identity (ic/ledare/spec/preparation.py).
    stress_scale: float | None = field(default=None, compare=False, repr=False)

    # The source circuit of an extracted block, for classifications, net names
    # and structural correspondence. It does not change the simulated circuit.
    schematic: Block | None = field(default=None, compare=False, repr=False)

    # Authoring provenance, separate from canonical circuit identity.
    _intent_sources: tuple[EffectiveIntent, ...] = field(
        default=(), compare=False, repr=False
    )

    @property
    def intents(self) -> tuple[EffectiveIntent, ...]:
        """Effective intents with all contributing declarations, in canonical order."""
        if self.schematic is not None:
            return self.schematic.intents
        effective: list[EffectiveIntent] = []
        for intent in self.module.netlist.intents:
            for item in describe(intent):
                sources: set[str] = set()
                for origin in self._intent_sources:
                    if (origin.category, origin.property) != (
                        item.category,
                        item.property,
                    ):
                        continue
                    if item.property.startswith("mirror-equivalent "):
                        contributes = not item.subject or set(origin.subject).issubset(
                            item.subject
                        )
                    else:
                        contributes = set(origin.subject) == set(item.subject)
                    if contributes:
                        sources.update(origin.sources)
                effective.append(
                    dataclasses.replace(item, sources=tuple(sorted(sources)))
                )
        for role, property in ((Role.BIAS, "sensitive"), (Role.CLOCK, "aggressor")):
            for port in sorted(self.module.ports, key=lambda p: p.name):
                if port.role != role:
                    continue
                for index, item in enumerate(effective):
                    if (item.category, item.subject, item.property) == (
                        "coupling",
                        (port.name,),
                        property,
                    ):
                        effective[index] = dataclasses.replace(
                            item,
                            sources=tuple(
                                sorted(
                                    {*item.sources, f"{Role.Name(role).lower()} port"}
                                )
                            ),
                        )
                        break
                else:
                    effective.append(
                        EffectiveIntent(
                            "coupling",
                            (port.name,),
                            property,
                            (f"{Role.Name(role).lower()} port",),
                        )
                    )
        return tuple(effective)

    @property
    def sensitive(self) -> frozenset[str]:
        """Sensitive local nets, including bias ports, from the source schematic."""
        return circuit_intents.classified_nets(
            (self.schematic or self).module, "sensitive"
        )

    @property
    def aggressors(self) -> frozenset[str]:
        """Swinging local nets, including clock ports, from the source schematic."""
        return circuit_intents.classified_nets(
            (self.schematic or self).module, "aggressor"
        )

    @property
    def speed_critical(self) -> frozenset[str]:
        """Local nets that the block states speed-critical, from the source
        schematic."""
        return circuit_intents.speed_critical((self.schematic or self).module)

    @property
    def aging_critical(self) -> frozenset[str]:
        """MOSFETs that the block states aging-critical, from the source
        schematic."""
        return circuit_intents.aging_critical((self.schematic or self).module)

    @property
    def resistance_critical(self) -> frozenset[str]:
        """Local nets that the block states resistance-critical, from the
        source schematic."""
        return circuit_intents.resistance_critical((self.schematic or self).module)

    def describe_intents(self) -> str:
        """A readable inventory generated from the effective intents."""
        return "\n".join(
            f"{item.category}: {'/'.join(item.subject) or 'all mirror-related nets'}: "
            f"{item.property}"
            + (
                " except " + ", ".join(f"{a}–{b}" for a, b in item.exclude_capacitances)
                if item.exclude_capacitances
                else ""
            )
            + (f" (from {', '.join(item.sources)})" if item.sources else "")
            for item in self.intents
        )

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
        them in a layout (see `PortSpec`). Ports that declare none, which
        promise a parent no edge, are left out."""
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
    _intents: list[circuit_pb2.Intent] = field(default_factory=list)
    _intent_sources: list[EffectiveIntent] = field(default_factory=list)
    _names: set[str] = field(default_factory=set)
    _blocks: dict[str, Block] = field(default_factory=dict)

    def net(self, name: str) -> str:
        """Declares a net, for example one that is only a port. Returns `name`."""
        self._nets.add(name)
        return name

    @property
    def nets(self) -> list[str]:
        """The nets declared so far, by `net` or by the parts placed on
        them, sorted."""
        return sorted(self._nets)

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

    def add_intents(self, *values: Intent) -> None:
        """Add schematic intents, including expanded matching presets.

        Intents combine additively and independently of declaration order.
        Use `netlist.add_intents(*precise_match(("M1", "M2")))` in code generators.
        """
        for value in values:
            if not isinstance(value, Intent):
                raise SchematicError(f"expected an Intent, got {type(value).__name__}")
            expanded = value.expand()
            self._intents.extend(expanded)
            for intent in expanded:
                self._intent_sources.extend(
                    dataclasses.replace(
                        item, sources=(value.source or type(value).__name__,)
                    )
                    for item in describe(intent)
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
                intents=self._intents,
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
        return Block(
            package,
            _blocks=dict(self._blocks),
            _intent_sources=tuple(self._intent_sources),
        )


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
        self,
        name: str,
        parameters_type: type[P],
        build: Callable[[P, Pdk], Block],
        module: str | None = None,
    ) -> None:
        self.name = name
        # The message type of the generator's parameters.
        self.parameters_type = parameters_type
        # The module that defines the generator's function, as the
        # decorators give it ("ic.blocks.inverter.inverter"), by which a
        # parent's children test tells the parent's own code from another
        # block's (ic/ledare/children.py); None for one made otherwise.
        self.module = module
        self._build = build
        self._cache: dict[tuple[str, bytes, str], Block] = {}

    def build_uncached(self, parameters: P, pdk: Pdk) -> Block:
        """Builds the block without the cache, e.g. to check determinism."""
        self._check(parameters)
        copy = type(parameters)()
        copy.CopyFrom(parameters)
        return dataclasses.replace(
            self._build(parameters, pdk), origin=Origin(self, copy)
        )

    def _check(self, params: P) -> None:
        if not isinstance(params, self.parameters_type):
            raise TypeError(
                f"{self.name} takes {self.parameters_type.__name__} parameters, "
                f"not {type(params).__name__}"
            )
        # Parameter files are checked when they are read; parameters that a
        # generator computes for another, here.
        missing: list[str] = getattr(params, "FindInitializationErrors")()
        if missing:
            raise SchematicError(
                f"{self.name}: required parameters are not set: {', '.join(missing)}"
            )

    def __call__(self, parameters: P, pdk: Pdk) -> Block:
        self._check(parameters)
        key = (
            f"{type(parameters).__module__}.{type(parameters).__qualname__}",
            parameters.SerializeToString(deterministic=True),
            pdk.name,
        )
        block = self._cache.get(key)
        if block is None:
            block = self.build_uncached(parameters, pdk)
            self._cache[key] = block
        return block


def schematic(
    *,
    parameters: type[P],
    ports: Sequence[PortSpec],
    drawing: str | Callable[[P], str],
    intents: Sequence[Intent] | Callable[[P], Sequence[Intent]] = (),
) -> Callable[[Callable[[P, Pdk], Mapping[str, Part]]], Generator[P]]:
    """Declares a schematic generator drawn as ASCII art.

    `parameters` is the message type of the generator's parameters. The
    decorated function returns the parts placed in the drawing, by element
    name. The drawing is one for every variant, or a function from the
    parameters to it, for variants that have parts that others don't (the
    mirror bank's schematic dummy, which its layout may draw without). The
    ports are labeled nets in the drawing. `intents` states what must hold
    for a valid implementation, checked by validation and verification. It
    is a sequence of typed declarations and expanded presets, or a function
    of the parameters returning them. Structural, geometric and electrical
    intents are explicit and independently inspectable through
    `Block.intents`.
    """

    def decorator(function: Callable[[P, Pdk], Mapping[str, Part]]) -> Generator[P]:
        name = _function_name(function)

        def build(params: P, pdk: Pdk) -> Block:
            text = drawing if isinstance(drawing, str) else drawing(params)
            netlist = draw(text, function(params, pdk))
            if isinstance(intents, Sequence):
                netlist.add_intents(*intents)
            else:
                netlist.add_intents(*intents(params))
            return netlist.build(name, ports)

        return Generator(name, parameters, build, function.__module__)

    return decorator


def generator(
    *,
    parameters: type[P],
    ports: Sequence[PortSpec] | Callable[[P], Sequence[PortSpec]],
) -> Callable[[Callable[[P, Pdk, Netlist], None]], Generator[P]]:
    """Declares a schematic generator written as code.

    `parameters` is the message type of the generator's parameters. The
    decorated function adds parts to the Netlist it is given. `ports` are
    the block's ports, or a function from its parameters to them, for
    blocks whose ports follow from their parameters (e.g. an array's
    inputs).
    """

    def decorator(function: Callable[[P, Pdk, Netlist], None]) -> Generator[P]:
        name = _function_name(function)

        def build(params: P, pdk: Pdk) -> Block:
            netlist = Netlist()
            function(params, pdk, netlist)
            if isinstance(ports, Sequence):
                return netlist.build(name, ports)
            return netlist.build(name, ports(params))

        return Generator(name, parameters, build, function.__module__)

    return decorator


GROUND = "gnd"


def testbench(drawing: str, parts: Mapping[str, Part]) -> Block:
    """A testbench drawn as ASCII art. The net labeled [gnd] is ground."""
    return draw(drawing, parts, circuit_pb2.Module.TESTBENCH).build(
        "testbench", [ground(GROUND)]
    )
