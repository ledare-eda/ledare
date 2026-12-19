# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Building circuits: blocks, netlists and schematic generators.

A schematic generator is a pure function from a block's parameters (a proto
message) and a PDK to a `Block`. A block's own schematic is a drawn schematic's
file, `<block>.schi`, or a script, `<block>.schi.star`, whose generator the build
writes (ledare/schematic/procedural/script.py); Ledare's in-process tests and
fixtures write theirs with `schematic_script`
(ledare/schematic/procedural/testing.py) or build a `Generator` and a `Netlist`
directly. A bench's fixture is drawn in
its bench's file (docs/bench_format.md), which the runner builds; a Python
testbench, a fixture's or a test's, is a `Netlist` that `build` makes a block
of, its ground on `GROUND`.
"""

from __future__ import annotations

import dataclasses
import difflib
import re
from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass, field
from types import MappingProxyType
from typing import Any, Generic, Literal, TypeVar

from google.protobuf.message import Message

from ledare import parameters as parameters_lib
from ledare.circuit import canonical, circuit_pb2, validate
from ledare.circuit import intents as circuit_intents
from ledare.circuit import port_groups as circuit_port_groups
from ledare.pdk.pdk import Pdk
from ledare.schematic.intents import EffectiveIntent, Intent, describe
from ledare.schematic.parts import DevicePart, Part
from ledare.sim.gradient import Places
from ledare.sim.mismatch import Units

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
    (`clock`). A port that no pin of its module is on states it with
    `no_connect`, as a capacitor array's `vss`, the substrate under it,
    which no capacitor has a pin on: `ground("vss", no_connect=True)`.
    The circuit holds no mark of it. `group` names the ordered port group
    the port belongs to (empty when ungrouped), set by `port_group(...)`."""

    name: str
    direction: Direction = circuit_pb2.Port.INOUT
    role: Role = circuit_pb2.Port.SIGNAL
    edge: Edge | None = None
    complement: str = ""
    no_connect: bool = False
    group: str = ""

    def proto(self) -> circuit_pb2.Port:
        port = circuit_pb2.Port(
            name=self.name,
            direction=self.direction,
            role=self.role,
            complement=self.complement,
            group=self.group,
        )
        if self.edge is not None:
            if self.edge not in _EDGES:
                raise SchematicError(
                    f"port {self.name}'s edge is {self.edge!r}; a port's edge is "
                    '"top", "bottom", "left" or "right", or None for none'
                )
            port.edge = _EDGES[self.edge]
        return port


def inp(name: str, *, edge: Edge | None = None, no_connect: bool = False) -> PortSpec:
    """An input signal port."""
    return PortSpec(
        name, circuit_pb2.Port.INPUT, circuit_pb2.Port.SIGNAL, edge, "", no_connect
    )


def out(name: str, *, edge: Edge | None = None, no_connect: bool = False) -> PortSpec:
    """An output signal port."""
    return PortSpec(
        name, circuit_pb2.Port.OUTPUT, circuit_pb2.Port.SIGNAL, edge, "", no_connect
    )


def inout(name: str, *, edge: Edge | None = None, no_connect: bool = False) -> PortSpec:
    """A bidirectional signal port."""
    return PortSpec(
        name, circuit_pb2.Port.INOUT, circuit_pb2.Port.SIGNAL, edge, "", no_connect
    )


def supply(
    name: str, *, edge: Edge | None = None, no_connect: bool = False
) -> PortSpec:
    return PortSpec(
        name, circuit_pb2.Port.INOUT, circuit_pb2.Port.SUPPLY, edge, "", no_connect
    )


def ground(
    name: str, *, edge: Edge | None = None, no_connect: bool = False
) -> PortSpec:
    return PortSpec(
        name, circuit_pb2.Port.INOUT, circuit_pb2.Port.GROUND, edge, "", no_connect
    )


def bias(name: str, *, edge: Edge | None = None, no_connect: bool = False) -> PortSpec:
    return PortSpec(
        name, circuit_pb2.Port.INPUT, circuit_pb2.Port.BIAS, edge, "", no_connect
    )


def clock(
    name: str,
    *,
    edge: Edge | None = None,
    complement: str = "",
    no_connect: bool = False,
) -> PortSpec:
    """A clock port; with `complement`, the clock port that is its
    complement, high while it is low, which the gates of the dummy switches
    of the switches that it drives are on (`DummySwitch` in intents.py).
    Both ports state it, each naming the other:

        clock("clk", complement="clkb"), clock("clkb", complement="clk")

    Validation refuses a complement that one port states alone, and one
    that names a third port as its own."""
    return PortSpec(
        name,
        circuit_pb2.Port.INPUT,
        circuit_pb2.Port.CLOCK,
        edge,
        complement,
        no_connect,
    )


@dataclass(frozen=True)
class PortGroup:
    """An ordered, named group of port specifications (`port_group`)."""

    name: str
    ports: tuple[PortSpec, ...]


def port_group(name: str, ports: Sequence[PortSpec]) -> PortGroup:
    """Groups an ordered, non-empty sequence of ports under `name`."""
    if not _NAME.match(name):
        raise SchematicError(f"invalid port group name {name!r}")
    items = tuple(ports)
    if not items:
        raise SchematicError(
            f"port group {name!r} has no ports: a port group must contain at least one port"
        )
    for item in items:
        if isinstance(item, PortGroup):
            raise SchematicError(
                f"port group {name!r} cannot contain nested port group {item.name!r}"
            )
        if not isinstance(item, PortSpec):
            raise SchematicError(
                f"port group {name!r} expects PortSpec entries, got {type(item).__name__}"
            )
        if item.group:
            raise SchematicError(
                f"port {item.name!r} already belongs to port group {item.group!r}"
            )
    return PortGroup(name=name, ports=items)


def _flatten_ports(entries: Sequence[PortSpec | PortGroup]) -> tuple[PortSpec, ...]:
    """Expands `PortGroup` entries in place, refusing duplicate group names."""
    flat: list[PortSpec] = []
    seen_groups: set[str] = set()
    for entry in entries:
        if isinstance(entry, PortGroup):
            if entry.name in seen_groups:
                raise SchematicError(
                    f"port group {entry.name!r} is declared more than once"
                )
            seen_groups.add(entry.name)
            for port in entry.ports:
                if port.group:
                    raise SchematicError(
                        f"port {port.name!r} already belongs to port group {port.group!r}"
                    )
                flat.append(dataclasses.replace(port, group=entry.name))
        elif isinstance(entry, PortSpec):
            if entry.group:
                raise SchematicError(
                    f"port {entry.name!r} sets group={entry.group!r} directly; use port_group(...)"
                )
            flat.append(entry)
        else:
            raise SchematicError(
                f"expected PortSpec or PortGroup, got {type(entry).__name__}"
            )
    return tuple(flat)


@dataclass(frozen=True)
class NoConnect:
    """A pin left open on purpose, in the place of its net (`no_connect`)."""

    name: str = ""


def no_connect(name: str = "") -> NoConnect:
    """States, in a pin's place, that the pin is left open on purpose:
    `netlist.add("XC", comparator, outn=no_connect(), ...)`. The pin is on
    a net of its own, which no other pin is on, named by the pin as a
    drawing names a net without a label (`XC.outn`), or `name`. The
    circuit holds no mark of it, only the net; a gate so left still fails
    validation's floating gates."""
    return NoConnect(name)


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
    # The declared child field name for each instance placed in this block's
    # module, where built from a schematic's declarations. Not part of the
    # circuit identity.
    _child_fields: Mapping[str, str] = field(
        default_factory=dict, compare=False, repr=False
    )
    # Ports explicitly declared `no_connect` on this block's module.
    _no_connect_ports: frozenset[str] = field(
        default_factory=frozenset, compare=False, repr=False
    )
    # Instance pins explicitly left open via `no_connect(...)`, mapping
    # instance name -> sorted `(pin, net)` pairs.
    _open_pins: Mapping[str, tuple[tuple[str, str], ...]] = field(
        default_factory=dict, compare=False, repr=False
    )
    # Where the fingers of the block's MOSFETs are in its layout, and of
    # those of the blocks it places, for simulations under a gradient (see
    # ledare/sim/gradient.py): given to a block under test that has a
    # layout generator, from its drawn cell before layout and from the
    # extraction after it (ledare/layout/places.py). Not part of the
    # circuit either, which doesn't depend on its layout.
    places: Places | None = field(default=None, compare=False, repr=False)
    # Of an extracted block, which unit of which schematic device each of
    # its devices of a cell that varies is, for the mismatch that Monte
    # Carlo samples deal by device (see ledare/sim/mismatch.py): given
    # with its places, from the extraction and the drawn cell.
    units: Units | None = field(default=None, compare=False, repr=False)
    # Of an extracted block, the scale of Ledare's estimate of each finger's
    # stress, which the netlister writes on each of its MOSFETs' instances
    # (see ledare/sim/stress.py): 1 the estimate's own, 0 where the block
    # declines it, or the block's own scale, given by a spec check from the
    # block's choice, or by a tool from what a check's report records of it
    # (ledare/spec/dut/block.py, `with_stress`, `with_recorded_stress`).
    # On a PDK whose subcircuits take it, the netlister refuses an extracted
    # MOSFET's instance without one. Not part of the circuit, but of a plan's
    # identity: a fixture carries it beside the circuit (`Annotated` in
    # ledare/sim/compile/compile.proto), which the runner's round's identity
    # hashes (ledare/spec/runner/rounds.rs).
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

    @property
    def differential_pairs(self) -> frozenset[tuple[str, str]]:
        """MOSFET pairs that the block states as differential pairs, from the
        source schematic."""
        return circuit_intents.differential_pairs((self.schematic or self).module)

    def describe_intents(self) -> str:
        """A readable inventory generated from the effective intents."""
        return "\n".join(
            f"{item.category}: {'+'.join(item.subject) or 'all mirror-related nets'}: "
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
    def child_fields(self) -> Mapping[str, str]:
        """The declared child field name of each instance placed in this
        block's module, where built from a schematic's declarations."""
        return MappingProxyType(dict(self._child_fields))

    @property
    def no_connect_ports(self) -> frozenset[str]:
        """Ports explicitly declared `no_connect` on this block's module."""
        return self._no_connect_ports

    @property
    def open_pins(self) -> Mapping[str, tuple[tuple[str, str], ...]]:
        """Instance pins explicitly left open via `no_connect(...)`, mapping
        instance name to sorted `(pin, net)` pairs."""
        return MappingProxyType(dict(self._open_pins))

    @staticmethod
    def of_package(package: circuit_pb2.Package) -> Block:
        """The block of `package`, a circuit as the build writes it, with
        the block of each instance in it placed, at any depth: each of its
        module's closure in `package` (`canonical.closure`), one block for
        each module, which its instances share. What a program that reads a
        circuit, rather than running the generators that made it, gives a
        layout of a block of blocks, which finds its instances' modules
        through it (`instance`), as a stick diagram's drawing step does.
        `package` stays the block's own, unchanged, and no block made here
        has an origin, as no generator made it."""
        made: dict[str, Block] = {}

        def placed(module: circuit_pb2.Module) -> dict[str, Block]:
            return {i.name: of(i.module) for i in module.netlist.instances}

        def of(name: str) -> Block:
            found = made.get(name)
            if found is None:
                closure = canonical.closure(package, name)
                module = next(m for m in closure.modules if m.name == name)
                found = Block(closure, _blocks=placed(module))
                made[name] = found
            return found

        top = next(m for m in package.modules if m.name == package.top)
        return Block(package, _blocks=placed(top))

    @property
    def module(self) -> circuit_pb2.Module:
        return next(m for m in self.package.modules if m.name == self.package.top)

    @property
    def pins(self) -> tuple[str, ...]:
        return tuple(port.name for port in self.module.ports)

    @property
    def port_groups(self) -> tuple[circuit_port_groups.PortGroup, ...]:
        """The ordered port groups declared on this block's module."""
        return circuit_port_groups.groups(self.module)

    def port_group(self, name: str) -> tuple[circuit_pb2.Port, ...]:
        """The ordered ports of port group `name` on this block's module."""
        return circuit_port_groups.lookup(self.module.ports, name)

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
    # The pins on each net, as (part, pin), in the order placed.
    _pins: dict[str, list[tuple[str, str]]] = field(default_factory=dict)
    # The nets of the pins left open (`no_connect`): how each was stated,
    # and its part and pin.
    _open: dict[str, tuple[str, str, str]] = field(default_factory=dict)

    def net(self, name: str) -> str:
        """Declares a net, as a drawing's label does. Returns `name`. A
        manufacturable module's net that is no port must still be on two
        pins at least (`build`)."""
        self._nets.add(name)
        return name

    @property
    def nets(self) -> list[str]:
        """The nets declared so far, by `net` or by the parts placed on
        them, sorted."""
        return sorted(self._nets)

    def add(self, name: str, part: Part, **nets: str | NoConnect) -> None:
        """Places `part` as `name`, with each pin connected to a net, or
        left open (`no_connect()`)."""
        self.place(name, part, nets)

    def place(self, name: str, part: Part, nets: Mapping[str, str | NoConnect]) -> None:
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
        resolved: dict[str, str] = {}
        for pin in part.pins:
            net = nets[pin]
            if isinstance(net, NoConnect):
                stated = f'no_connect("{net.name}")' if net.name else "no_connect()"
                net = net.name or f"{name}.{pin}"
                self._open[net] = (stated, name, pin)
            resolved[pin] = net
            self._pins.setdefault(net, []).append((name, pin))
        self._names.add(name)
        self._nets.update(resolved.values())
        if isinstance(part, DevicePart):
            self._devices.append(part.device(name, resolved))
        elif isinstance(part, Block):
            self._add_instance(name, part, resolved)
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

    def build(self, base_name: str, ports: Sequence[PortSpec | PortGroup]) -> Block:
        """Finishes the module.

        The module is named `base_name` followed by a hash of its content, so
        that modules with different contents never share a name.
        """
        flat_ports = _flatten_ports(ports)
        missing = [
            port.name
            for port in flat_ports
            if port.name not in self._nets and not port.no_connect
        ]
        if missing:
            raise SchematicError(
                f"port {', '.join(missing)} of {base_name} is not connected to "
                "anything: put a pin on it, or state it no_connect=True"
            )
        self._check_nets(base_name, flat_ports)
        module = circuit_pb2.Module(
            kind=self.kind,
            ports=[port.proto() for port in flat_ports],
            netlist=circuit_pb2.Netlist(
                nets=sorted(
                    self._nets | {port.name for port in flat_ports if port.no_connect}
                ),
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
        open_by_inst: dict[str, list[tuple[str, str]]] = {}
        for net, (_, part, pin) in self._open.items():
            if part in self._blocks:
                open_by_inst.setdefault(part, []).append((pin, net))
        return Block(
            package,
            _blocks=dict(self._blocks),
            _no_connect_ports=frozenset(
                port.name for port in flat_ports if port.no_connect
            ),
            _open_pins={
                inst: tuple(sorted(pins)) for inst, pins in open_by_inst.items()
            },
            _intent_sources=tuple(self._intent_sources),
        )

    def _check_nets(self, base_name: str, ports: Sequence[PortSpec]) -> None:
        """Holds the nets to what the module states of them: a pin left
        open (`no_connect`) is on a net of its own, and a port stated
        `no_connect` has no pin on it, in every module; and in a
        manufacturable one, a net that is no port is on two pins at least,
        and a port on one, so that a mistyped net's name, a second net,
        fails here."""

        def pins(net: str) -> str:
            """The pins on `net`, and the verb that agrees with them."""
            on = [f"{pin} of {part}" for part, pin in self._pins[net]]
            if len(on) == 1:
                return f"pin {on[0]} is"
            return f"pins {', '.join(on[:-1])} and {on[-1]} are"

        def nearest(net: str) -> str:
            others = sorted((self._nets | {p.name for p in ports}) - {net})
            near = difflib.get_close_matches(net, others, n=1, cutoff=0)
            return f" (the nearest net is {near[0]})" if near else ""

        named = {port.name for port in ports}
        errors: list[str] = []
        for net, (stated, part, pin) in sorted(self._open.items()):
            if net in named:
                errors.append(
                    f"pin {pin} of {part} is left open, {stated}, on {net}, "
                    f"which is a port of {base_name}"
                )
            elif len(self._pins[net]) > 1:
                errors.append(
                    f"{pins(net)} on {net}, which {stated} states open: each "
                    "pin left open is on a net of its own"
                )
        for port in ports:
            if port.no_connect and self._pins.get(port.name):
                errors.append(
                    f"port {port.name} of {base_name} is stated no_connect, but "
                    f"{pins(port.name)} on it"
                )
        if self.kind == circuit_pb2.Module.MANUFACTURABLE:
            for net in sorted(self._nets - set(self._open) - named):
                count = len(self._pins.get(net, ()))
                if count == 0:
                    errors.append(
                        f"net {net} of {base_name} is no port and connects no "
                        f"pin{nearest(net)}"
                    )
                elif count == 1:
                    ((part, pin),) = self._pins[net]
                    errors.append(
                        f"pin {pin} of {part} is connected to nothing else: its "
                        f"net, {net}, is no port of {base_name} and on no other "
                        f"pin{nearest(net)}; a pin left open on purpose is on "
                        "no_connect()"
                    )
            for port in ports:
                if not port.no_connect and not self._pins.get(port.name):
                    errors.append(
                        f"port {port.name} of {base_name} connects no pin; a "
                        "port that nothing in the module connects is stated "
                        "so, with no_connect=True"
                    )
        if errors:
            raise SchematicError("\n".join(errors))


P = TypeVar("P", bound=Message)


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
        # The module that defines the generator, as `schematic_script`
        # gives it, by which a parent's children test tells the parent's
        # own code from another block's (ledare/children.py); None for one
        # made otherwise, as one of a block's generator file is
        # (ledare/block.py), which the test tells by its identity.
        self.module = module
        self._build = build
        self._cache: dict[tuple[str, bytes, str], Block] = {}

    @property
    def reference(self) -> str:
        """How a message names the generator: "module:name", or its name
        alone where no module defines it."""
        return f"{self.module}:{self.name}" if self.module else self.name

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
        # generator computes for another, or that code passes it directly,
        # here: their required fields, and their numbers against the ranges
        # that their fields state, so that a value that the field doesn't
        # mean is refused naming the field, never drawn as another.
        missing: list[str] = getattr(params, "FindInitializationErrors")()
        if missing:
            raise SchematicError(
                f"{self.name}: required parameters are not set: {', '.join(missing)}"
            )
        outside = parameters_lib.outside_ranges(params)
        if outside:
            raise SchematicError(f"{self.name}: {'; '.join(outside)}")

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


GROUND = "gnd"
"""The conventional ground net of a `Netlist` testbench: the net that its
sources and its block under test return to, the testbench's one port,
`ground(GROUND)`, which its `build` is given."""
