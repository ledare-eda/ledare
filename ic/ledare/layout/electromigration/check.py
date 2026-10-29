"""The electromigration check of a target (`check`): its opt-out, which
must say what its spec does (`opt_out_problem`); the steered states of a
block with a differential pair at its inputs, which its spec must declare
or refuse (`steering_problem`); its layout measured at every condition of
its use, or reported as unchecked (`measure_layout`), with how each
steered DC state's pair splits its current (`steered_splits`); and what
fails its report."""

from __future__ import annotations

from collections.abc import Callable, Mapping, Sequence
from typing import Any, NamedTuple

from ic.ledare.circuit import circuit_pb2, symmetry
from ic.ledare.layout import names, verification_pb2
from ic.ledare.layout.cell import Cell
from ic.ledare.layout.electromigration.entering import FLOOR, At, Measured, Waveforms
from ic.ledare.layout.electromigration.measure import measure
from ic.ledare.layout.electromigration.report import (
    Known,
    Placed,
    known_problems,
    mark_inner,
)
from ic.ledare.layout.electromigration.simulation import (
    conditions_of,
    declared,
    described,
)
from ic.ledare.layout.tech import Tech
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


def _refusals(spec_class: type[Spec[Any, Any]]) -> str:
    """Why `spec_class`'s block has no DC state and no activity, as its
    class statement says."""
    return (
        f"no_operating_point={no_operating_point_reason(spec_class)!r}, "
        f"no_activity={no_activity_reason(spec_class)!r}"
    )


def opt_out_problem(
    spec_class: type[Spec[Any, Any]] | None, no_check: str, target: str
) -> str | None:
    """What is wrong with a target's `no_electromigration_check`, `no_check`
    ("" for none), given its block's spec class (None for a block without a
    spec): the check needs it where nothing declares a DC state or an
    activity, and refuses it where the spec declares one, so that it
    can't go stale."""
    hooks = declared(spec_class)
    if hooks and no_check:
        return (
            f"{target} lists no_electromigration_check ({no_check!r}), but its "
            f"spec declares {', '.join(hooks)}, which the check reads: remove it "
            "from its BUILD.bazel"
        )
    if not hooks and not no_check:
        why = (
            "has no spec"
            if spec_class is None
            else "has a spec that declares no DC state and no activity "
            f"({_refusals(spec_class)})"
        )
        return (
            f"{target} {why}, so the electromigration check has nothing to read: "
            'its target says so, with why, in its BUILD.bazel: no_electromigration_check = "why"'
        )
    return None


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
) -> list[verification_pb2.SteeredSplit]:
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
            verification_pb2.SteeredSplit(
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


def measure_layout(
    cell: Cell,
    package: circuit_pb2.Package,
    tech: Tech,
    spec: Spec[Any, Any] | None,
    target: str,
    simulate: Callable[[Spec[Any, Any], Sequence[Condition]], Mapping[At, Measured]],
    no_check: str = "",
) -> tuple[verification_pb2.ElectromigrationReport, list[str]]:
    """The current in the wires and cuts of `cell`, the layout of `package`,
    by `target`, whose block's spec is `spec` (None for a block without
    one), on `tech`'s PDK, at every state and over every activity's period
    at every condition (`conditions_of`), whose currents `simulate` gives,
    a cell that places others with the cells that it places, flat (`Flat`),
    their wires carrying its currents; and what the network can't carry as
    drawn (`measure_entering`), which the report's `error` says too.
    Reported as unchecked: a target that opts out (`no_check`), and a block
    without a DC state or an activity. Raises ValueError
    (ElectromigrationError, RequirementError or TechError) for a PDK without
    limits, a use that states no lifetime, or that no limits cover, and for
    a layout or a circuit that the check can't measure."""
    report = verification_pb2.ElectromigrationReport(cell=cell.name, pdk=tech.name)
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
    return measured, problems


def check(
    cell: Cell,
    package: circuit_pb2.Package,
    tech: Tech,
    spec: Spec[Any, Any] | None,
    spec_class: type[Spec[Any, Any]] | None,
    target: str,
    no_check: str,
    known: Mapping[tuple[str, str], Known],
    simulate: Callable[[Spec[Any, Any], Sequence[Condition]], Mapping[At, Measured]],
    children: Sequence[Placed] = (),
) -> tuple[verification_pb2.ElectromigrationReport, list[str]]:
    """The electromigration check of `cell`, the layout of `package`, by
    `target`, whose block's spec is `spec` (of `spec_class`, both None for a
    block without one), on `tech`'s PDK; its report and what fails it.
    `simulate` gives each DC state's currents and each activity's at each
    condition. Its
    target's opt-out (`no_check`) must say what the spec does
    (`opt_out_problem`), and the spec of a block with a differential pair
    at its inputs must say which of its hooks hold each input above the
    other, or why its use doesn't (`steering_problem`), both before
    anything is measured; a shortfall must be what `known` lists, in a
    child's cell too, which the report marks where the child's own target
    lists it (`children`, `mark_inner`), and a listed one is stale where
    the check measures nothing (`measure_layout`)."""
    report = verification_pb2.ElectromigrationReport(cell=cell.name, pdk=tech.name)
    problem = opt_out_problem(spec_class, no_check, target)
    if problem is None and spec_class is not None and not no_check:
        problem = steering_problem(spec_class, package, target)
    if problem is not None:
        return report, [problem]
    try:
        measured, problems = measure_layout(
            cell, package, tech, spec, target, simulate, no_check
        )
    except ValueError as error:
        # ElectromigrationError (a PDK without limits), RequirementError (a
        # use without a lifetime), or TechError for a use that no limits
        # cover.
        report.error = str(error)
        return report, [str(error)]
    if measured.unchecked:
        stale = [
            f"known_overcurrents lists {layer} of {net}, which the check doesn't "
            f"measure on {tech.name}: {measured.unchecked}"
            for net, layer in sorted(known)
        ]
        return measured, stale
    assert spec is not None
    mark_inner(measured, spec.dut, children)
    return measured, problems + known_problems(measured, known)
