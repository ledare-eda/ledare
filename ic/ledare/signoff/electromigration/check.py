"""The electromigration check of a target, as its report action measures
it: its layout measured at every condition of its use, or reported as
unchecked (`measure_layout`), with how each steered DC state's pair splits
its current (`steered_splits`), what its spec declares and refuses and
what is wrong with its steered states, where it has a differential pair
at its inputs (`declare`, `steering_problem`), and the wires in a child's
cell named by the child's target (`mark_children`), as the action writes
it (`measure_target`). Its test's verdict is report.py's, which no
action's program contains."""

from __future__ import annotations

from collections.abc import Callable, Mapping, Sequence
from typing import Any, NamedTuple

from ic.ledare.child import Child
from ic.ledare.circuit import circuit_pb2, symmetry
from ic.ledare.layout import names
from ic.ledare.layout.cell import Cell
from ic.ledare.layout.fingers import FingerError
from ic.ledare.layout.tech import Tech, TechError
from ic.ledare.pdk import check_estimates
from ic.ledare.requirements import RequirementError
from ic.ledare.schematic.schematic import Block
from ic.ledare.signoff.electromigration import electromigration_report_pb2
from ic.ledare.signoff.electromigration.at import At
from ic.ledare.signoff.electromigration.entering import FLOOR, Measured, Waveforms
from ic.ledare.signoff.electromigration.measure import measure
from ic.ledare.signoff.electromigration.shapes import ElectromigrationError
from ic.ledare.signoff.electromigration.simulation import (
    Limits,
    conditions_of,
    declared,
    described,
    uncovered,
)
from ic.ledare.spec.conditions import Condition
from ic.ledare.spec.spec import (
    Spec,
    activities,
    dc_states,
    no_activity_reason,
    no_operating_point_reason,
    no_steering_reason,
)

_STEERING_RULE = (
    'decisions/specs.md, "A block with a differential pair at its inputs '
    'declares its steered states, ..."'
)


class DifferentialInput(NamedTuple):
    """A differential pair at a block's inputs: two of its input ports,
    `input` and `image`, mirror images of each other, whose nets reach the
    gates of a source-coupled pair, and that pair's MOSFETs on each, by
    their names in the block's flat netlist, each with the terminal through
    which it carries its side of the tail, its drain."""

    input: str
    image: str
    on_input: tuple[tuple[str, str], ...]
    on_image: tuple[tuple[str, str], ...]


def _flat(path: Sequence[str], name: str) -> str:
    """Device `name` of the block placed at `path`, instance by instance,
    as the top module's flat netlist names it (`names.inside`)."""
    for instance in reversed(path):
        name = names.inside(instance, name)
    return name


def _coupled(
    modules: Mapping[str, circuit_pb2.Module],
    name: str,
    a: str,
    b: str,
    path: tuple[str, ...] = (),
) -> tuple[list[tuple[str, str]], list[tuple[str, str]]]:
    """The MOSFETs of module `name`, placed at `path`, whose gates are on
    its nets `a` and `b`, each with the terminal that carries its current:
    a pair of MOSFETs that its symmetric or mirrored pairs make mirror
    images, one's gate on `a` and the other's on `b`, sharing one end, their
    source, a net other than a supply's or ground's, and not the other,
    their drains apart; and those of each block on its axis, in neither
    pair, whose ports `a` and `b` reach. A pair whose drains are joined
    too, as a replica's that biases a tail, steers nothing, and isn't one,
    nor are two switches whose sources are on a supply, as a clock's."""
    module = modules[name]
    if not module.HasField("netlist"):
        return [], []
    partners = symmetry.pairs(module) | symmetry.mirrored(module)
    devices = {device.name: device for device in module.netlist.devices}
    rails = {
        port.name
        for port in module.ports
        if port.role in (circuit_pb2.Port.SUPPLY, circuit_pb2.Port.GROUND)
    }
    on_a: list[tuple[str, str]] = []
    on_b: list[tuple[str, str]] = []
    for x, y in sorted(partners.items()):
        first, second = devices.get(x), devices.get(y)
        if x > y or first is None or second is None:
            continue
        if (
            first.WhichOneof("kind") != "mosfet"
            or second.WhichOneof("kind") != "mosfet"
        ):
            continue
        one, other = first.mosfet, second.mosfet
        if (one.g, other.g) not in ((a, b), (b, a)):
            continue
        shared = {one.d, one.s} & {other.d, other.s}
        if len(shared) != 1 or shared & ({a, b} | rails):
            continue
        (source,) = shared
        for device, mosfet in ((x, one), (y, other)):
            drain = "s" if mosfet.d == source else "d"
            (on_a if mosfet.g == a else on_b).append((_flat(path, device), drain))
    for instance in module.netlist.instances:
        if instance.name in partners:
            continue
        ports: dict[str, list[str]] = {}
        for connection in instance.connections:
            ports.setdefault(connection.net, []).append(connection.port)
        for port_a in ports.get(a, []):
            for port_b in ports.get(b, []):
                inner_a, inner_b = _coupled(
                    modules, instance.module, port_a, port_b, (*path, instance.name)
                )
                on_a += inner_a
                on_b += inner_b
    return on_a, on_b


def differential_inputs(package: circuit_pb2.Package) -> list[DifferentialInput]:
    """The differential pairs at the inputs of `package`'s top module: each
    two of its input ports that its symmetric and mirrored pairs map to
    each other (`symmetry.partial`) and whose nets reach the gates of a
    source-coupled pair (`_coupled`), the first in name order first. Two
    mirrored inputs that reach only capacitors, as a capacitor DAC's plates,
    or switches' gates, as clocks, aren't one. Raises SymmetryError where
    the schematic's pairs are no symmetry."""
    modules = {m.name: m for m in package.modules}
    top = modules[package.top]
    if not top.HasField("netlist"):
        return []
    inputs = {
        port.name for port in top.ports if port.direction == circuit_pb2.Port.INPUT
    }
    images = symmetry.partial(modules, package.top)
    found = []
    for net, image in sorted(images.items()):
        if net not in inputs or image not in inputs or net >= image:
            continue
        on_net, on_image = _coupled(modules, package.top, net, image)
        if on_net and on_image:
            found.append(DifferentialInput(net, image, tuple(on_net), tuple(on_image)))
    return found


def _steered_hooks(spec_class: type[Spec[Any, Any]]) -> dict[str, tuple[str, ...]]:
    """The DC states and the activities of `spec_class` that hold inputs
    above their mirror images, by their methods' names, with those
    inputs."""
    return {
        **{
            state.name: (state.steered,)
            for state in dc_states(spec_class)
            if state.steered is not None
        },
        **{
            found.name: found.steered
            for found in activities(spec_class)
            if found.steered
        },
    }


def steering_problem(
    spec_class: type[Spec[Any, Any]], package: circuit_pb2.Package, target: str
) -> str | None:
    """What is wrong with what `spec_class`, `target`'s spec, says of its
    steered states, given its circuit, `package`: where the schematic has a
    differential pair at its inputs (`differential_inputs`), the spec holds
    each input above the other in a state or an activity that it marks
    `steered`, or says why its use holds neither, `no_steering="why"`; it
    marks no other port, and refuses only where the schematic has a pair,
    so that the refusal can't go stale. Simulates nothing."""
    try:
        pairs = differential_inputs(package)
    except symmetry.SymmetryError as error:
        return (
            f"{target}'s schematic's pairs can't say which inputs are a pair: {error}"
        )
    images = {p.input: p.image for p in pairs} | {p.image: p.input for p in pairs}
    hooks = _steered_hooks(spec_class)
    refusal = no_steering_reason(spec_class)
    named = ", ".join(f"{p.input} and {p.image}" for p in pairs) or "none"
    wrong = sorted(
        f"{hook}'s {name!r}"
        for hook, inputs in hooks.items()
        for name in inputs
        if name not in images
    )
    if wrong:
        return (
            f"{target}'s spec marks {', '.join(wrong)} steered, but no differential "
            f"pair of its schematic has such an input (its pairs of inputs: "
            f"{named}): a steered hook names an input port that the "
            "schematic's symmetric or mirrored pairs map to another input, both "
            f"on the gates of a source-coupled pair ({_STEERING_RULE})"
        )
    if refusal is not None and not pairs:
        return (
            f"{target}'s spec says no_steering={refusal!r}, but its schematic "
            "has no differential pair at its inputs, two input ports that its "
            "symmetric or mirrored pairs map to each other, on the gates of a "
            "source-coupled pair: remove it from the spec's class statement"
        )
    if refusal is not None:
        return None
    held = {name for inputs in hooks.values() for name in inputs}
    missing = [
        name for pair in pairs for name in (pair.input, pair.image) if name not in held
    ]
    if not missing:
        return None
    return (
        f"{target}'s schematic has a differential pair at its inputs ({named}), "
        "but its spec declares no DC state or activity that holds "
        + ", ".join(f"{name} above {images[name]}" for name in missing)
        + ", as wear follows the most current that each side carries: mark the "
        "hook that does, @operating_point(steered=...) or "
        "@activity(steered=...) with the input that it holds high, or say why "
        'its use holds no input apart, no_steering="why" in its class statement '
        f"({_STEERING_RULE})"
    )


def steered_splits(
    spec_class: type[Spec[Any, Any]],
    package: circuit_pb2.Package,
    currents: Mapping[At, Measured],
) -> list[electromigration_report_pb2.SteeredSplit]:
    """How the pair splits its current at each DC state of `spec_class`
    that holds an input above its mirror image: of the current through the
    drains of the pair's MOSFETs (`differential_inputs`), in a block on the
    axis too, the share through those on the input held high, at the
    condition of `currents` where it is the most even, for people."""
    pairs = {
        name: (pair, name == pair.input)
        for pair in differential_inputs(package)
        for name in (pair.input, pair.image)
    }
    found = []
    for state in dc_states(spec_class):
        if state.steered is None or state.steered not in pairs:
            continue
        pair, first = pairs[state.steered]
        high, low = (
            (pair.on_input, pair.on_image) if first else (pair.on_image, pair.on_input)
        )
        best: tuple[float, float, float, str] | None = None
        for at, measured in currents.items():
            if at.state != state.name or isinstance(measured, Waveforms):
                continue
            through = sum(abs(measured[name][end]) for name, end in high)
            total = through + sum(abs(measured[name][end]) for name, end in low)
            if total < FLOOR:
                continue
            share = through / total
            even = min(share, 1 - share)
            if best is None or even > best[0]:
                best = (even, share, total, at.condition)
        if best is None:
            continue
        found.append(
            electromigration_report_pb2.SteeredSplit(
                state=state.name,
                input=state.steered,
                image=pair.image if first else pair.input,
                input_devices=[name for name, _ in high],
                image_devices=[name for name, _ in low],
                input_share=best[1],
                amperes=best[2],
                condition=best[3],
            )
        )
    return found


def declare(
    report: electromigration_report_pb2.ElectromigrationReport,
    spec_class: type[Spec[Any, Any]] | None,
    package: circuit_pb2.Package,
    target: str,
) -> None:
    """Records in `report` what `spec_class`, the spec of `target`'s block
    (None for a block without one), whose circuit is `package`, says of what
    the check reads, so that its test judges it from the report alone: the
    DC states and the activities that it declares (`declared`), why it
    declares none of either (`no_operating_point`, `no_activity`), and,
    where it declares either, what is wrong with what it says of its
    steered states (`steering`; `steering_problem`)."""
    if spec_class is None:
        return
    del report.declared[:]
    report.declared.extend(declared(spec_class))
    report.no_operating_point = no_operating_point_reason(spec_class) or ""
    report.no_activity = no_activity_reason(spec_class) or ""
    if report.declared:
        report.steering = steering_problem(spec_class, package, target) or ""


def mark_estimates(
    report: electromigration_report_pb2.ElectromigrationReport, limits: Limits
) -> None:
    """Names in `report` each of Ledare's estimates that gives a limit of
    the column that held it, `limits_c`, of `limits`' fills: on each of
    the nets' layers that it held (`LayerCurrent.estimate`), a figure of a
    layer's ("125 °C: contact") before one of the whole column ("125 °C");
    and, in its words, with how many it held (`estimated`), and, of a
    column's, Ledare's derating (`estimated_derating`)."""
    column = check_estimates.column_figure(report.limits_c)
    whole: check_estimates.Fill | None = None
    layers: dict[str, check_estimates.Fill] = {}
    for fill in limits.filled.of(check_estimates.ELECTROMIGRATION):
        place = fill.place
        if place[0] != column:
            continue
        if len(place) == 1:
            whole = fill
        else:
            layers[place[1]] = fill
    held: dict[int, int] = {}
    for net in report.nets:
        for measured in net.layers:
            fill = layers.get(measured.layer, whole)
            if fill is None or not measured.worst.limit_ma:
                continue
            measured.estimate = fill.name
            held[id(fill)] = held.get(id(fill), 0) + 1
    for fill in [*([whole] if whole is not None else []), *layers.values()]:
        report.estimated.append(fill.words(held.get(id(fill), 0)))
    if whole is not None:
        report.estimated_derating = limits.deratings.get(whole.name, 0.0)


def measure_layout(
    cell: Cell,
    package: circuit_pb2.Package,
    tech: Tech,
    spec: Spec[Any, Any] | None,
    target: str,
    simulate: Callable[[Spec[Any, Any], Sequence[Condition]], Mapping[At, Measured]],
    no_check: str = "",
    limits: Limits | None = None,
) -> tuple[electromigration_report_pb2.ElectromigrationReport, list[str]]:
    """The current in the wires and cuts of `cell`, the layout of `package`,
    by `target`, whose block's spec is `spec` (None for a block without
    one), on `tech`'s PDK, at every state and over every activity's period
    at every condition (`conditions_of`), whose currents `simulate` gives,
    a cell that places others with the cells that it places, flat (`Flat`),
    their wires carrying its currents; and what the network can't carry as
    drawn (`measure_entering`), which the report's `error` says too; and
    what the spec declares (`declare`); and, where `limits` gives the limits
    that `tech` reads, the PDK's filled from Ledare's estimates, whose each
    one is (`mark_estimates`). Reported as unchecked: a target that
    opts out (`no_check`), and a block without a DC state or an activity.
    Raises ValueError (ElectromigrationError, RequirementError or TechError)
    for a PDK without limits, a use that states no lifetime, or that no
    limits cover, and for a layout or a circuit that the check can't
    measure (FingerError too, for its fingers)."""
    report = electromigration_report_pb2.ElectromigrationReport(
        cell=cell.name, pdk=tech.name
    )
    spec_class = type(spec) if spec is not None else None
    if no_check:
        report.unchecked = no_check
    elif spec is None:
        report.unchecked = f"{target} has no spec"
    elif not declared(type(spec)):
        report.unchecked = (
            "its spec declares no DC state and no activity: "
            f"{no_operating_point_reason(type(spec))}; {no_activity_reason(type(spec))}"
        )
    if report.unchecked:
        declare(report, spec_class, package, target)
        return report, []
    assert spec is not None
    conditions = conditions_of(spec, tech, target)
    currents = simulate(spec, conditions)
    measured, problems = measure(
        cell,
        package,
        tech,
        conditions[0].temperature_c,
        currents,
    )
    measured.conditions = described(conditions)
    measured.steered.extend(steered_splits(type(spec), package, currents))
    measured.error = "\n".join(problems)
    declare(measured, spec_class, package, target)
    if limits is not None:
        mark_estimates(measured, limits)
    return measured, problems


def measure_target(
    cell: Cell,
    package: circuit_pb2.Package,
    tech: Tech,
    spec: Spec[Any, Any] | None,
    target: str,
    simulate: Callable[[Spec[Any, Any], Sequence[Condition]], Mapping[At, Measured]],
    children: Sequence[Child] = (),
    limits: Limits | None = None,
) -> electromigration_report_pb2.ElectromigrationReport:
    """The report that `target`'s check action writes of `cell`, the layout
    of `package`, whose block's spec is `spec` (None for a block without
    one), on `tech`'s PDK: what it measures (`measure_layout`), without what
    the target lists, which its test reads (`judge`); what kept it from
    measuring (a PDK without limits, a use that states no lifetime, or that
    no limits cover, a layout or a circuit that it can't measure) as its
    `error`, which fails the test, naming the column above the PDK's
    hottest that the block declines where that leaves the use uncovered
    (`uncovered`); each wire over its limit in a cell
    that one of `children` draws named by the child's target
    (`mark_children`); and whose each limit is, where `limits` gives them
    (`mark_estimates`)."""
    try:
        measured, _ = measure_layout(
            cell, package, tech, spec, target, simulate, limits=limits
        )
    except (ElectromigrationError, FingerError, RequirementError, TechError) as error:
        # What the block's use, layout or circuit, or the PDK's descriptor,
        # gives the check that it can't take: a PDK without limits, a use
        # without a lifetime or that no limits cover, a layout or a circuit
        # that it can't measure. Anything else, as the pool's results that
        # aren't the plan's, keeps the check from running, and fails the
        # action.
        report = electromigration_report_pb2.ElectromigrationReport(
            cell=cell.name, pdk=tech.name, error=uncovered(str(error), limits)
        )
        declare(report, type(spec) if spec is not None else None, package, target)
        return report
    if spec is not None and not measured.unchecked:
        mark_children(measured, spec.dut, children)
    return measured


def mark_children(
    report: electromigration_report_pb2.ElectromigrationReport,
    schematic: Block,
    children: Sequence[Child],
) -> None:
    """Names, in each wire and cut over its limit in `report` that the cell
    of an instance one level down holds whole (`instance`), the target of
    the child that `schematic`, the parent's, places there as one of
    `children`, by the child's generator at its parameters
    (`WireCurrent.child`): whose own test measures that cell, at its own
    use. It doesn't check that the cell placed is the one that the child's
    own test measures, which the matching test checks ("A cell placed that
    another block's code made is one that a block's own test draws,
    ...")."""
    for net in report.nets:
        for measured in net.layers:
            for wire in measured.over:
                placed = schematic.blocks.get(wire.instance) if wire.instance else None
                origin = placed.origin if placed is not None else None
                if origin is None:
                    continue
                child = next(
                    (
                        c
                        for c in children
                        if c.generator is origin.generator
                        and c.parameters == origin.parameters
                    ),
                    None,
                )
                if child is not None:
                    wire.child = child.target
