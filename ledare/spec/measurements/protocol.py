"""The protocol's messages (protocol.proto), and what a type sees of them.

A type's program reads a fixture, a condition and parameters as messages,
gives its type a `Fixture`, a `Condition` and the parameters, writes the
simulations that the type plans as plan messages (`simulation_proto`), and
reads their results into `Results`. The deck compiler (compile.py) reads
those plan messages (`simulation_of`) and compiles them into requests as
today's planning does (`planned`, matching `plan_stage` in
ledare/spec/preparation.py). The other way, what makes requests of today's
Python (a test, or a bridge from a bench) makes a fixture's and a
condition's messages (`fixture_proto`, `condition_proto`), and the results
of a planned simulation from its session's (`simulation_result`).
"""

from __future__ import annotations

import numbers
import operator
import os
import re
from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from typing import TypeVar

from google.protobuf import symbol_database
from google.protobuf.message import Message

from ledare.circuit import canonical, circuit_pb2
from ledare.pdk import pdk_pb2
from ledare.pdk.pdk import Pdk
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic.schematic import Block
from ledare.sim import kernel, rawfile, readback, session_pb2
from ledare.sim.gradient import Gradient, Place, Places, Polarity
from ledare.sim.mismatch import Estimated, Unit, Units
from ledare.sim.simulator import Ac, Analysis, Dc, Noise, Op, Result, Tran
from ledare.spec import measurement_pb2, preparation_pb2
from ledare.spec.conditions import Condition
from ledare.spec.measurements import protocol_pb2
from ledare.spec.measurements.measurement_type import (
    Drive,
    Fixture,
    Results,
    Simulation,
)

M = TypeVar("M", bound=Message)

# As ledare/spec/dut/block.py's: where a program ran, and an object's address.
_RUNFILES_ROOT = re.compile(r"[^\s\"']*\.runfiles/")
_EXECUTION_ROOT = re.compile(r"[^\s\"']*/execroot/_main/")
_ADDRESS = re.compile(r"\b0x[0-9a-fA-F]{6,}\b")

# What says something of the machine rather than of a request.
_TRANSIENT = (OSError, MemoryError)


def portable_error(message: str) -> str:
    """`message` with each file named by its path in the runfiles or the
    execution root, and no object's address, as block.py's `portable`."""
    message = message.replace(os.getcwd() + "/", "")
    message = _EXECUTION_ROOT.sub("", _RUNFILES_ROOT.sub("", message))
    return _ADDRESS.sub("0x...", message)


def is_transient(error: BaseException) -> bool:
    """Whether `error` or its cause chain names an OS or memory error, which
    should fail the action rather than be recorded as a call's error."""
    cause: BaseException | None = error
    while cause is not None:
        if isinstance(cause, _TRANSIENT):
            return True
        cause = cause.__cause__
    return False


class ProtocolError(ValueError):
    """A message that isn't what the protocol says it is."""


def pack(message: Message) -> protocol_pb2.Packed:
    """`message` by its type's full name and its bytes."""
    descriptor = message.DESCRIPTOR
    assert descriptor is not None
    return protocol_pb2.Packed(
        type_name=descriptor.full_name,
        payload=message.SerializeToString(deterministic=True),
    )


def unpack(packed: protocol_pb2.Packed, kind: type[M]) -> M:
    """The message of type `kind` that `packed` holds; raises ProtocolError
    where it holds another type's."""
    descriptor = kind.DESCRIPTOR
    assert descriptor is not None
    if packed.type_name != descriptor.full_name:
        raise ProtocolError(
            f"a {packed.type_name or 'message of no type'}, where a "
            f"{descriptor.full_name} is expected"
        )
    return kind.FromString(packed.payload)


def state_proto(state: Message) -> preparation_pb2.WorkflowState:
    """A search's state, as a plan records it."""
    descriptor = state.DESCRIPTOR
    assert descriptor is not None
    return preparation_pb2.WorkflowState(
        type_name=descriptor.full_name,
        payload=state.SerializeToString(deterministic=True),
    )


def state_of(state: preparation_pb2.WorkflowState) -> Message | None:
    """The state that `state` holds, of a type that the program has
    imported, as the type's module imports its state's; None where it is
    unset."""
    if not state.type_name:
        return None
    kind = symbol_database.Default().GetSymbol(state.type_name)
    found = kind()
    found.ParseFromString(state.payload)
    return found


def condition_proto(condition: Condition) -> protocol_pb2.Condition:
    """`condition` as a request holds it: every field of it but its PDK,
    which its requests hold once (`Requests.pdk`)."""
    message = protocol_pb2.Condition(
        corner=condition.corner,
        passive_corner=condition.passive_corner,
        temperature=Quantity(value=condition.temperature_c, unit="degC"),
        supply_scale=Quantity(value=condition.supply_scale, unit="1"),
        supply_class=condition.supply_class,
        sample=condition.sample,
        mismatch=condition.mismatch,
        process=condition.process,
        swept=[
            measurement_pb2.NamedQuantity(
                name=name, quantity=Quantity(value=value, unit=unit)
            )
            for name, value, unit in condition.values
        ],
    )
    gradient = condition.gradient
    if gradient is not None:
        message.gradient.polarity = gradient.polarity
        message.gradient.dx = gradient.dx
        message.gradient.dy = gradient.dy
        match gradient.parameter:
            case "threshold":
                message.gradient.threshold.CopyFrom(
                    Quantity(value=gradient.size, unit="V/m")
                )
            case "current_factor":
                message.gradient.current_factor.CopyFrom(
                    Quantity(value=gradient.size, unit="1/m")
                )
    for estimated in condition.estimated:
        estimate = message.estimated.add(
            name=estimated.name,
            cell=estimated.cell,
            parameter=estimated.parameter,
            parallel=estimated.parallel,
        )
        if estimated.scale is not None:
            estimate.scale = estimated.scale
    return message


def condition_of(message: protocol_pb2.Condition, pdk: Pdk) -> Condition:
    """The condition that `message` holds, on `pdk`: the one that
    `condition_proto` was given, so that its simulator lowers a simulation
    as that one's does."""
    gradient: Gradient | None = None
    if message.HasField("gradient"):
        found = message.gradient
        polarity = _polarity(found.polarity)
        match found.WhichOneof("size"):
            case "threshold":
                gradient = Gradient(
                    "threshold",
                    polarity,
                    found.dx,
                    found.dy,
                    value_in(found.threshold, "V/m"),
                )
            case "current_factor":
                gradient = Gradient(
                    "current_factor",
                    polarity,
                    found.dx,
                    found.dy,
                    value_in(found.current_factor, "1/m"),
                )
            case _:
                raise ProtocolError("a gradient without its size")
    return Condition(
        pdk=pdk,
        corner=message.corner,
        temperature_c=value_in(message.temperature, "degC"),
        supply_scale=value_in(message.supply_scale, "1"),
        supply_class=message.supply_class,
        sample=message.sample,
        mismatch=message.mismatch,
        process=message.process,
        values=tuple(
            (swept.name, swept.quantity.value, swept.quantity.unit)
            for swept in message.swept
        ),
        gradient=gradient,
        passive_corner=message.passive_corner,
        estimated=tuple(
            Estimated(
                name=estimate.name,
                cell=estimate.cell,
                parameter=estimate.parameter,
                parallel=estimate.parallel,
                scale=estimate.scale if estimate.HasField("scale") else None,
            )
            for estimate in message.estimated
        ),
    )


def _blocks(block: Block) -> list[Block]:
    """`block` and every block placed in it, at any depth."""
    found = [block]
    for inner in block.blocks.values():
        found.extend(_blocks(inner))
    return found


def _annotated(block: Block) -> protocol_pb2.Annotated:
    """What `block` carries beside its circuit, by its module: its places
    and units found, which may draw its layout, its scale of the stress,
    and of an extracted block its schematic's circuit, whose nets every
    deck's capture of the operating point keeps."""
    annotated = protocol_pb2.Annotated(module=block.name)
    if block.places is not None:
        annotated.places.SetInParent()
        for place in block.places():
            annotated.places.places.add(
                device=place.device,
                polarity=place.polarity,
                x=Quantity(value=place.x, unit="nm"),
                y=Quantity(value=place.y, unit="nm"),
                instance=place.instance,
            )
    if block.units is not None:
        annotated.units.SetInParent()
        for unit in block.units():
            annotated.units.units.add(
                instance=unit.instance,
                device=unit.device,
                index=unit.index,
                cell=unit.cell,
            )
    if block.stress_scale is not None:
        annotated.stress_scale = block.stress_scale
    if block.schematic is not None:
        annotated.schematic.CopyFrom(block.schematic.package)
    return annotated


def fixture_proto(testbench: Block) -> protocol_pb2.Fixture:
    """`testbench` as a request holds it: its circuit, and what its blocks
    carry beside it, by module, which finds their places and units, as a
    simulation under a gradient or a sample does; raises ProtocolError
    where two blocks of one module carry different ones, which one
    subcircuit of the module couldn't."""
    found: dict[str, protocol_pb2.Annotated] = {}
    for block in _blocks(testbench):
        annotated = _annotated(block)
        if found.setdefault(block.name, annotated) != annotated:
            raise ProtocolError(
                f"{testbench.name} has blocks of module {block.name} that carry "
                "different places, units, scales of the stress or schematics"
            )
    fixture = protocol_pb2.Fixture(testbench=testbench.package)
    fixture.annotated.extend(
        found[name]
        for name in sorted(found)
        if any(
            found[name].HasField(field)
            for field in ("places", "units", "stress_scale", "schematic")
        )
    )
    return fixture


def _package(package: circuit_pb2.Package, top: str) -> circuit_pb2.Package:
    """The package of module `top` of `package`: it and every module that it
    places, at any depth, in `package`'s order."""
    modules = {module.name: module for module in package.modules}
    reached: set[str] = set()

    def reach(name: str) -> None:
        if name in reached:
            return
        if name not in modules:
            raise ProtocolError(f"the testbench has no module {name!r}")
        reached.add(name)
        if modules[name].WhichOneof("body") == "netlist":
            for instance in modules[name].netlist.instances:
                reach(instance.module)

    reach(top)
    return circuit_pb2.Package(
        top=top, modules=[m for m in package.modules if m.name in reached]
    )


def fixture_of(
    message: protocol_pb2.Fixture, pdk: pdk_pb2.Pdk | None = None
) -> Fixture:
    """The fixture that `message` holds, on `pdk`: its testbench as a
    block, every block placed in it carrying what its module's annotation
    says, as the block that `fixture_proto` was given carried it, so that a
    simulation lowers as that one's does. Its package is a copy of the
    message's, which nothing that changes the block changes."""
    package = circuit_pb2.Package()
    package.CopyFrom(message.testbench)
    if not package.top:
        raise ProtocolError("a fixture without its testbench")
    annotated = {found.module: found for found in message.annotated}
    built: dict[str, Block] = {}

    def block(name: str, own: circuit_pb2.Package | None = None) -> Block:
        if own is None and name in built:
            return built[name]
        whole = own if own is not None else _package(package, name)
        module = next((m for m in whole.modules if m.name == name), None)
        if module is None:
            raise ProtocolError(f"the testbench has no module {name!r}")
        inner = (
            {i.name: block(i.module) for i in module.netlist.instances}
            if module.WhichOneof("body") == "netlist"
            else {}
        )
        found = annotated.get(name)
        made = Block(
            whole,
            _blocks=inner,
            places=_places(found) if found is not None else None,
            units=_units(found) if found is not None else None,
            stress_scale=(
                found.stress_scale
                if found is not None and found.HasField("stress_scale")
                else None
            ),
            schematic=(
                _schematic(found.schematic)
                if found is not None and found.HasField("schematic")
                else None
            ),
        )
        built[name] = made
        return made

    return Fixture(block(package.top, package), pdk)


def _schematic(package: circuit_pb2.Package) -> Block:
    """An extracted block's schematic, of a copy of the message's `package`,
    so that a call's view and the fixture that its program lowers from
    share none of it, nor any with the request."""
    copy = circuit_pb2.Package()
    copy.CopyFrom(package)
    return Block(copy)


def _places(annotated: protocol_pb2.Annotated) -> Places | None:
    if not annotated.HasField("places"):
        return None
    places = tuple(
        Place(
            device=place.device,
            polarity=_polarity(place.polarity),
            x=value_in(place.x, "nm"),
            y=value_in(place.y, "nm"),
            instance=place.instance,
        )
        for place in annotated.places.places
    )
    return Places(lambda: places)


def _polarity(polarity: str) -> Polarity:
    """`polarity`, a gradient's or a place's; raises ProtocolError where it
    is neither "nmos" nor "pmos"."""
    if polarity == "nmos":
        return "nmos"
    if polarity == "pmos":
        return "pmos"
    raise ProtocolError(f"a polarity of {polarity!r}, neither nmos nor pmos")


def _units(annotated: protocol_pb2.Annotated) -> Units | None:
    if not annotated.HasField("units"):
        return None
    units = tuple(
        Unit(
            instance=unit.instance, device=unit.device, index=unit.index, cell=unit.cell
        )
        for unit in annotated.units.units
    )
    return Units(lambda: units)


def driven(fixture: Fixture, drives: Sequence[Drive]) -> Fixture:
    """`fixture` with each source that `drives` names at its drive's value:
    a fixture of its own, whose testbench is a copy whose top module is
    named by its content, as `Netlist.build` names it, so that it is the
    testbench that a bench would build with those values, and whose blocks
    are `fixture`'s; `fixture` itself where there are none. Raises
    ProtocolError for a drive of what the testbench's own module doesn't
    have as an independent source, or two of one source."""
    if not drives:
        return fixture
    package = circuit_pb2.Package()
    package.CopyFrom(fixture.testbench.package)
    top = next(m for m in package.modules if m.name == package.top)
    devices = {device.name: device for device in top.netlist.devices}
    seen: set[str] = set()
    for found in drives:
        if found.source in seen:
            raise ProtocolError(f"a simulation drives {found.source} twice")
        seen.add(found.source)
        device = devices.get(found.source)
        if device is None:
            raise ProtocolError(
                f"a simulation drives {found.source}, which the fixture lacks"
            )
        kind = device.WhichOneof("kind")
        match kind:
            case "voltage_source":
                device.voltage_source.value.CopyFrom(found.value)
            case "current_source":
                device.current_source.value.CopyFrom(found.value)
            case _:
                raise ProtocolError(
                    f"a simulation drives the fixture's {found.source}, a {kind}, "
                    "which is no independent source"
                )
    base = top.name.rsplit("_", 1)[0]
    top.name = f"{base}_{canonical.module_hash(package, top.name)[:12]}"
    package.top = top.name
    package = canonical.canonicalize(package)
    testbench = fixture.testbench
    return Fixture(
        Block(
            package,
            _blocks=dict(testbench.blocks),
            places=testbench.places,
            units=testbench.units,
            stress_scale=testbench.stress_scale,
        ),
        fixture.pdk,
    )


def _real(value: object, what: str) -> float:
    """`value` as a plain float, converted once; raises ProtocolError where
    it is no real number, as an array, or is a bool."""
    if isinstance(value, bool) or not isinstance(value, numbers.Real):
        raise ProtocolError(f"{what} is a {type(value).__name__}, not a number")
    return float(value)


def _integer(value: object, what: str) -> int:
    """`value` as a plain int, converted once; raises ProtocolError where it
    is no integer, or is a bool."""
    if isinstance(value, bool) or not isinstance(value, numbers.Integral):
        raise ProtocolError(f"{what} is a {type(value).__name__}, not an integer")
    return operator.index(value)


def _uint32(value: object, what: str) -> int:
    """`value` as a plain uint32 int; raises ProtocolError where it is no
    integer, a bool, or outside `[0, 2**32)`."""
    found = _integer(value, what)
    if not 0 <= found < (1 << 32):
        raise ProtocolError(f"{what} is {found}, outside uint32")
    return found


def _text(value: object, what: str) -> str:
    """`value`, a plain str; raises ProtocolError where it is anything else,
    a subclass of str too."""
    if type(value) is not str:
        raise ProtocolError(f"{what} is a {type(value).__name__}, not a str")
    return value


def _rebuilt(analysis: object) -> Analysis:
    """`analysis`, one of the framework's, `Op`, `Dc`, `Ac`, `Tran` or `Noise`,
    made again of its fields, each read once and made a plain float, int or
    str, so that nothing that a type holds in it reaches the copy; raises
    ProtocolError for an analysis of another class, whose command the program
    couldn't hold to one text, an `Op` with `sources`, or a field of another
    kind."""
    kind = type(analysis)
    if kind is Op and isinstance(analysis, Op):
        if analysis.sources:
            raise ProtocolError(
                "an operating point with sources is refused; drive sources "
                "with Simulation.drives instead"
            )
        return Op()
    if kind is Dc and isinstance(analysis, Dc):
        return Dc(
            _text(analysis.source, "a DC sweep's source"),
            _real(analysis.start, "a DC sweep's start"),
            _real(analysis.stop, "a DC sweep's stop"),
            _real(analysis.step, "a DC sweep's step"),
        )
    if kind is Ac and isinstance(analysis, Ac):
        return Ac(
            _real(analysis.start_hz, "an AC analysis's start"),
            _real(analysis.stop_hz, "an AC analysis's stop"),
            _uint32(analysis.points_per_decade, "an AC analysis's points a decade"),
        )
    if kind is Tran and isinstance(analysis, Tran):
        max_step = analysis.max_step_s
        method = _text(analysis.method, "a transient's method")
        if method not in ("trapezoidal", "gear"):
            raise ProtocolError(f"a transient's method {method!r}")
        return Tran(
            _real(analysis.step_s, "a transient's step"),
            _real(analysis.stop_s, "a transient's stop"),
            None if max_step is None else _real(max_step, "a transient's step's most"),
            method=method,
        )
    if kind is Noise and isinstance(analysis, Noise):
        return Noise(
            _text(analysis.output, "a noise analysis's output"),
            _text(analysis.source, "a noise analysis's source"),
            _real(analysis.start_hz, "a noise analysis's start"),
            _real(analysis.stop_hz, "a noise analysis's stop"),
            _uint32(analysis.points_per_decade, "a noise analysis's points a decade"),
        )
    raise ProtocolError(
        f"an analysis of {kind.__name__} planned, where the framework's Op, Dc, "
        "Ac, Tran or Noise is"
    )


def taken(simulation: object) -> Simulation:
    """A copy of `simulation`, as a type planned it, that nothing that the
    type holds reaches: each of its analyses one of the framework's, `Op`,
    `Dc`, `Ac`, `Tran` or `Noise`, made again of its fields as plain values
    (`_rebuilt`); its probes, plain strings; and its drives, each its
    source's name and its value's bytes. Each of its fields is read once.
    Raises ProtocolError for a simulation of another class, an analysis of
    another or with a field of another kind, a probe that isn't a plain
    string, or a drive of another class."""
    if type(simulation) is not Simulation:
        raise ProtocolError(
            f"a {type(simulation).__name__} planned, where a Simulation is"
        )
    analyses, probes, drives = (
        tuple(simulation.analyses),
        tuple(simulation.probes),
        tuple(simulation.drives),
    )
    copies = tuple(_rebuilt(analysis) for analysis in analyses)
    names = tuple(_text(probe, "a probe") for probe in probes)
    for found in drives:
        if type(found) is not Drive:
            raise ProtocolError(f"a {type(found).__name__} driven, where a Drive is")
    return Simulation(
        copies,
        names,
        tuple(
            Drive(_text(found.source, "a driven source's name"), found.value)
            for found in drives
        ),
    )


def _analysis_proto(analysis: Analysis) -> protocol_pb2.Analysis:
    """`analysis` (already validated by `_rebuilt`) as a plan message."""
    if type(analysis) is Op and isinstance(analysis, Op):
        return protocol_pb2.Analysis(op=protocol_pb2.Op())
    if type(analysis) is Dc and isinstance(analysis, Dc):
        return protocol_pb2.Analysis(
            dc=protocol_pb2.Dc(
                source=analysis.source,
                start=Quantity(value=analysis.start, unit="V"),
                stop=Quantity(value=analysis.stop, unit="V"),
                step=Quantity(value=analysis.step, unit="V"),
            )
        )
    if type(analysis) is Ac and isinstance(analysis, Ac):
        return protocol_pb2.Analysis(
            ac=protocol_pb2.Ac(
                start=Quantity(value=analysis.start_hz, unit="Hz"),
                stop=Quantity(value=analysis.stop_hz, unit="Hz"),
                points_per_decade=analysis.points_per_decade,
            )
        )
    if type(analysis) is Tran and isinstance(analysis, Tran):
        tran = protocol_pb2.Tran(
            step=Quantity(value=analysis.step_s, unit="s"),
            stop=Quantity(value=analysis.stop_s, unit="s"),
            method=(
                protocol_pb2.Tran.TRAPEZOIDAL
                if analysis.method == "trapezoidal"
                else protocol_pb2.Tran.GEAR
            ),
        )
        if analysis.max_step_s is not None:
            tran.max_step.CopyFrom(Quantity(value=analysis.max_step_s, unit="s"))
        return protocol_pb2.Analysis(tran=tran)
    if type(analysis) is Noise and isinstance(analysis, Noise):
        return protocol_pb2.Analysis(
            noise=protocol_pb2.Noise(
                output=analysis.output,
                source=analysis.source,
                start=Quantity(value=analysis.start_hz, unit="Hz"),
                stop=Quantity(value=analysis.stop_hz, unit="Hz"),
                points_per_decade=analysis.points_per_decade,
            )
        )
    raise ProtocolError(
        f"an analysis of {type(analysis).__name__} planned, where the "
        "framework's Op, Dc, Ac, Tran or Noise is"
    )


def simulation_proto(simulation: object) -> protocol_pb2.Simulation:
    """`simulation`, taken as `taken` takes it, as a plan message
    (`protocol.proto`'s `Simulation`), ready to cross the process boundary
    to the deck compiler."""
    checked = taken(simulation)
    if not checked.analyses:
        raise ProtocolError("a simulation needs at least one analysis")
    return protocol_pb2.Simulation(
        analyses=[_analysis_proto(analysis) for analysis in checked.analyses],
        probes=checked.probes,
        drives=[
            protocol_pb2.Drive(source=found.source, value=found.value)
            for found in checked.drives
        ],
    )


def _required_quantity(message: Message, field: str, unit: str, what: str) -> float:
    """The required quantity `field` of `message` converted to `unit`; raises
    ProtocolError where unset."""
    if not message.HasField(field):
        raise ProtocolError(f"{what} is unset")
    return value_in(getattr(message, field), unit)


def _analysis_of(message: protocol_pb2.Analysis) -> Analysis:
    """The simulator `Analysis` that `message` holds; raises ProtocolError
    for an unset kind, an unset required quantity or an unknown transient
    integration method."""
    match message.WhichOneof("kind"):
        case "op":
            return Op()
        case "dc":
            dc = message.dc
            return Dc(
                dc.source,
                _required_quantity(dc, "start", "V", "a DC sweep's start"),
                _required_quantity(dc, "stop", "V", "a DC sweep's stop"),
                _required_quantity(dc, "step", "V", "a DC sweep's step"),
            )
        case "ac":
            ac = message.ac
            return Ac(
                _required_quantity(ac, "start", "Hz", "an AC analysis's start"),
                _required_quantity(ac, "stop", "Hz", "an AC analysis's stop"),
                ac.points_per_decade,
            )
        case "tran":
            tran = message.tran
            if tran.method == protocol_pb2.Tran.TRAPEZOIDAL:
                method = "trapezoidal"
            elif tran.method == protocol_pb2.Tran.GEAR:
                method = "gear"
            else:
                raise ProtocolError(
                    f"a transient's method {tran.method!r} is unspecified or unknown"
                )
            max_step = (
                value_in(tran.max_step, "s") if tran.HasField("max_step") else None
            )
            return Tran(
                _required_quantity(tran, "step", "s", "a transient's step"),
                _required_quantity(tran, "stop", "s", "a transient's stop"),
                max_step,
                method=method,
            )
        case "noise":
            noise = message.noise
            return Noise(
                noise.output,
                noise.source,
                _required_quantity(noise, "start", "Hz", "a noise analysis's start"),
                _required_quantity(noise, "stop", "Hz", "a noise analysis's stop"),
                noise.points_per_decade,
            )
        case _:
            raise ProtocolError("an analysis with no kind")


def simulation_of(message: protocol_pb2.Simulation) -> Simulation:
    """The `Simulation` that `message` holds, for the deck compiler."""
    if not message.analyses:
        raise ProtocolError("a simulation needs at least one analysis")
    return Simulation(
        analyses=tuple(_analysis_of(analysis) for analysis in message.analyses),
        probes=tuple(message.probes),
        drives=tuple(Drive(found.source, found.value) for found in message.drives),
    )


def planned(
    fixture: Fixture,
    condition: Condition,
    simulation: Simulation,
    *,
    read_back: readback.Source | None = None,
    cell_devices: Mapping[str, tuple[str, ...]] | None = None,
) -> protocol_pb2.PlannedSimulation:
    """`simulation` of `fixture` at `condition`, taken as `taken` takes it,
    compiled into its request, of a copy of the fixture whose sources are
    driven as the simulation drives them (`driven`), and its session as
    today's planning records it (`plan_stage`), with what its netlist has
    of Ledare's estimate of each finger's stress."""
    simulation = taken(simulation)
    if not simulation.analyses:
        raise ProtocolError("a simulation needs at least one analysis")
    # As a bench's `Simulation.lowered` lowers it, by the condition's
    # simulator.
    simulator = condition._simulator
    lowered = simulator.lowered(
        driven(fixture, simulation.drives).testbench,
        simulation.analyses,
        simulation.probes,
        read_back=read_back,
        cell_devices=cell_devices,
    )
    request = lowered.request
    digest = kernel.digest(request)
    dealt = simulator.mismatch_models
    result = protocol_pb2.PlannedSimulation(
        request=request,
        session=preparation_pb2.PreparedSession(
            digest=digest,
            seed=condition.sample,
            commands=[analysis.command() for analysis in simulation.analyses],
            plot_prefixes=[analysis.plot_prefix for analysis in simulation.analyses],
            mismatch_models=dealt,
            shared=lowered.shared,
            seams=lowered.seams,
            estimates=sorted(lowered.estimates),
            added=sorted(lowered.added),
            read_back=lowered.read_back,
            mosfets=lowered.mosfets,
            fingers=lowered.fingers,
        ),
    )
    if lowered.stressed:
        result.stressed.CopyFrom(
            preparation_pb2.StressedSession(
                digest=digest,
                mismatch_models=dealt,
                read_back=lowered.read_back,
                mosfets=lowered.mosfets,
                fingers=lowered.fingers,
                modules=[
                    preparation_pb2.StressedModule(
                        module=found.module,
                        instances=found.instances,
                        scaled=found.scaled,
                        scales=sorted(found.scales),
                    )
                    for found in sorted(lowered.stressed, key=lambda f: f.module)
                ],
            )
        )
    return result


@dataclass(frozen=True)
class _Analysis:
    """An analysis as its results name it: its command and its plot's
    prefix, as `Result.analysis` holds it."""

    text: str
    plot_prefix: str

    def command(self) -> str:
        return self.text


def results_of(
    results: Sequence[protocol_pb2.SimulationResult],
    state: preparation_pb2.WorkflowState,
) -> Results:
    """The `Results` of a stage, from its simulations' results and its
    state, each analysis's raw plot read as one plot whose name begins with
    its prefix, as today's reading does (`data_of`), its vectors read-only;
    raises ProtocolError where one isn't."""
    sessions: list[tuple[Result, ...]] = []
    for simulation in results:
        analyses: list[Result] = []
        for analysis in simulation.analyses:
            plots = rawfile.read(analysis.raw)
            if len(plots) != 1 or not plots[0].name.lower().startswith(
                analysis.plot_prefix
            ):
                raise ProtocolError(
                    f"the result of {analysis.command!r} isn't one plot of "
                    f"{analysis.plot_prefix!r}"
                )
            for vector in plots[0].vectors.values():
                vector.setflags(write=False)
            analyses.append(
                Result(_Analysis(analysis.command, analysis.plot_prefix), plots[0])
            )
        sessions.append(tuple(analyses))
    return Results(tuple(sessions), state_of(state))


def simulation_result(
    session: preparation_pb2.PreparedSession, result: session_pb2.SessionResult
) -> protocol_pb2.SimulationResult:
    """The results of the simulation that `session` plans, from the solver's
    result of its request, `result`: of each of its analyses, the output
    that its request names for its seed and the analysis's index; raises
    ProtocolError where `result` is another request's, or lacks one."""
    if result.request_digest != session.digest:
        raise ProtocolError(
            f"the result of {result.request_digest}, where {session.digest}'s is "
            "expected"
        )
    if len(session.commands) != len(session.plot_prefixes):
        raise ProtocolError("a session whose commands and plots don't pair")
    raw = {wave.name: wave.raw for wave in result.waveforms}
    found = protocol_pb2.SimulationResult()
    for index, (command, prefix) in enumerate(
        zip(session.commands, session.plot_prefixes)
    ):
        name = f"{session.seed}_{index}.raw"
        if name not in raw:
            raise ProtocolError(f"{session.digest} has no output {name}")
        found.analyses.add(command=command, plot_prefix=prefix, raw=raw[name])
    return found
