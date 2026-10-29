"""The electromigration check of a target (`check`): its opt-out, which
must say what its spec does (`opt_out_problem`); its layout measured at
every condition of its use, or reported as unchecked (`measure_layout`);
and what fails its report."""

from __future__ import annotations

from collections.abc import Callable, Mapping, Sequence
from typing import Any

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import verification_pb2
from ic.ledare.layout.cell import Cell
from ic.ledare.layout.electromigration.entering import At, Measured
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
from ic.ledare.spec.spec import Spec, no_activity_reason, no_operating_point_reason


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
    measured, problems = measure(
        cell,
        package,
        tech,
        conditions[0].temperature_c,
        simulate(spec, conditions),
    )
    measured.conditions = described(conditions)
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
    (`opt_out_problem`); a shortfall must be what `known` lists, in a
    child's cell too, which the report marks where the child's own target
    lists it (`children`, `mark_inner`), and a listed one is stale where
    the check measures nothing (`measure_layout`)."""
    report = verification_pb2.ElectromigrationReport(cell=cell.name, pdk=tech.name)
    problem = opt_out_problem(spec_class, no_check, target)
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
