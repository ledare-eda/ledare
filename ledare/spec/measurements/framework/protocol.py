# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Framework-side helpers for the measurement protocol: building `Fixture`
and `Condition` messages from Python blocks and conditions (`fixture_proto`,
`condition_proto`), reconstructing them for deck compilation (`fixture_of`,
`condition_of`, `driven`), converting plan messages (`simulation_of`), and
compiling plans into solver `PlannedSimulation`s (`planned`).

Kept under `ledare/spec/measurements/framework` so that the measurement API
(`//ledare/spec/measurements`) carries nothing of Ledare's simulator,
schematic, circuit or PDK Python.
"""

from __future__ import annotations

from collections.abc import Mapping, Sequence
from dataclasses import dataclass

from google.protobuf.message import Message

from ledare.circuit import canonical, circuit_pb2
from ledare.pdk import pdk_pb2
from ledare.pdk.pdk import Pdk
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic.schematic import Block
from ledare.sim import kernel, readback, simulator
from ledare.sim.gradient import Gradient, Place, Places, Polarity
from ledare.sim.mismatch import Estimated, Unit, Units
from ledare.spec import measurement_pb2, preparation_pb2
from ledare.spec.conditions import Condition
from ledare.spec.measurements import protocol_pb2
from ledare.spec.measurements.measurement_type import (
    Ac,
    Analysis,
    Dc,
    Drive,
    Noise,
    Op,
    Simulation,
    Tran,
)
from ledare.spec.measurements.protocol import ProtocolError, taken


@dataclass(frozen=True)
class BuiltFixture:
    """A testbench `Block` with its condition's `pdk_pb2.Pdk` descriptor,
    reconstructed by `fixture_of` for deck compilation and tests."""

    testbench: Block
    pdk: pdk_pb2.Pdk | None = None


def condition_proto(condition: Condition) -> protocol_pb2.Condition:
    """`condition` as a `CompileCall` holds it: every field of it but its PDK,
    which `CompileInputs` holds once (`CompileInputs.pdk`)."""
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
) -> BuiltFixture:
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

    return BuiltFixture(block(package.top, package), pdk)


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


def driven(fixture: BuiltFixture, drives: Sequence[Drive]) -> BuiltFixture:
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
    return BuiltFixture(
        Block(
            package,
            _blocks=dict(testbench.blocks),
            places=testbench.places,
            units=testbench.units,
            stress_scale=testbench.stress_scale,
        ),
        fixture.pdk,
    )


def _required_quantity(message: Message, field: str, unit: str, what: str) -> float:
    """The required quantity `field` of `message` converted to `unit`; raises
    ProtocolError where unset."""
    if not message.HasField(field):
        raise ProtocolError(f"{what} is unset")
    return value_in(getattr(message, field), unit)


def _analysis_of(message: protocol_pb2.Analysis) -> Analysis:
    """The API `Analysis` that `message` holds; raises ProtocolError for an
    unset kind, an unset required quantity or an unknown transient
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
    """The API `Simulation` that `message` holds, for the deck compiler."""
    if not message.analyses:
        raise ProtocolError("a simulation needs at least one analysis")
    return Simulation(
        analyses=tuple(_analysis_of(analysis) for analysis in message.analyses),
        probes=tuple(message.probes),
        drives=tuple(Drive(found.source, found.value) for found in message.drives),
    )


def _simulator_analysis(analysis: Analysis) -> simulator.Analysis:
    """Converts a validated API `Analysis` to its `simulator` counterpart for
    deck compilation."""
    if isinstance(analysis, Op):
        return simulator.Op()
    if isinstance(analysis, Dc):
        return simulator.Dc(
            analysis.source, analysis.start, analysis.stop, analysis.step
        )
    if isinstance(analysis, Ac):
        return simulator.Ac(
            analysis.start_hz, analysis.stop_hz, analysis.points_per_decade
        )
    if isinstance(analysis, Tran):
        return simulator.Tran(
            analysis.step_s,
            analysis.stop_s,
            analysis.max_step_s,
            method=analysis.method,
        )
    if isinstance(analysis, Noise):
        return simulator.Noise(
            analysis.output,
            analysis.source,
            analysis.start_hz,
            analysis.stop_hz,
            analysis.points_per_decade,
        )
    raise ProtocolError(f"unsupported analysis {type(analysis).__name__}")


def planned(
    fixture: BuiltFixture,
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
    analyses = tuple(_simulator_analysis(analysis) for analysis in simulation.analyses)
    # As a bench's `Simulation.lowered` lowers it, by the condition's
    # simulator.
    sim = condition._simulator
    lowered = sim.lowered(
        driven(fixture, simulation.drives).testbench,
        analyses,
        simulation.probes,
        read_back=read_back,
        cell_devices=cell_devices,
    )
    request = lowered.request
    digest = kernel.digest(request)
    dealt = sim.mismatch_models
    result = protocol_pb2.PlannedSimulation(
        request=request,
        session=preparation_pb2.PreparedSession(
            digest=digest,
            seed=condition.sample,
            commands=[analysis.command() for analysis in analyses],
            plot_prefixes=[analysis.plot_prefix for analysis in analyses],
            mismatch_models=dealt,
            shared=lowered.shared,
            seams=lowered.seams,
            estimates=sorted(lowered.estimates),
            added=sorted(lowered.added),
            read_back=lowered.read_back,
            mosfets=lowered.mosfets,
            fingers=lowered.fingers,
        ),
        probes=list(simulation.probes),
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
