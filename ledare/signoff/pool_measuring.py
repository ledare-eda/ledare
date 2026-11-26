"""What the checks that read the electromigration check's pool beside it
share of how they measure, the voltage check's, the resistor currents', the
high-voltage wells', the poly checks', the hot carrier check's and the
diode bias check's (each `measure_target`): what the block's spec declares
and refuses, which each report records for its test to hold the target's
opt-out to (`declare`); how many of the devices of a kind the block's
circuit has, at every level, by which a check whose subject is a device
finds the block without it (`count`); why a check has nothing to measure
(`unchecked`); and what the block's use, its circuit or the PDK
gives a check that it can't take, which a report records as its `error`
(`ERRORS`). How each holds a value to a figure is holding.py's. The steps
where the checks differ, what each reads of the pool and of the PDK's
answer, are each check's own. A library that judges nothing, in the
actions' programs alone."""

from __future__ import annotations

from collections.abc import Collection, MutableSequence
from typing import Any, Protocol

from ledare.circuit import circuit_pb2
from ledare.layout.tech import TechError
from ledare.requirements import RequirementError
from ledare.signoff.electromigration.shapes import ElectromigrationError
from ledare.signoff.readings import Readings, declared_names
from ledare.spec.spec import (
    Spec,
    activities,
    dc_states,
    no_activity_reason,
    no_operating_point_reason,
)

# What the block's use (a use without a lifetime, or that the
# electromigration check's limits don't cover, which then simulates
# nothing), its circuit or the PDK's descriptor gives a check that it can't
# take: the report's `error`, beside the check's own error. Anything else,
# as the pool's results that aren't the plan's, keeps the check from
# running, and fails the action.
ERRORS: tuple[type[ValueError], ...] = (
    ElectromigrationError,
    RequirementError,
    TechError,
)


class Declares(Protocol):
    """A report of a check that reads the pool, which records what the
    block's spec declares and refuses that the check reads."""

    @property
    def declared(self) -> MutableSequence[str]: ...

    no_operating_point: str
    no_activity: str
    unanswered: bool


class _Why(Protocol):
    @property
    def reason(self) -> str: ...


class Answer(Protocol):
    """A PDK's answer to a hazard of `Signoff`, which says why where it
    answers it unchecked (`unchecked`)."""

    def WhichOneof(self, oneof_group: str) -> str | None: ...

    @property
    def unchecked(self) -> _Why: ...


def declare(report: Declares, spec_class: type[Spec[Any, Any]] | None) -> None:
    """Records in `report` what `spec_class` declares and refuses that the
    check reads, as the electromigration check's report does, by which the
    test holds the target's opt-out: its DC states and activities
    (`declared`), and why it declares none of either; none for a block
    without a spec. Of the hot carrier check, which reads the spec itself
    (signoff/pool.py's `Given`); the others record their readings'
    (`declare_read`)."""
    if spec_class is None:
        return
    report.declared.extend(
        declared_names(
            [state.name for state in dc_states(spec_class)],
            [found.name for found in activities(spec_class)],
        )
    )
    report.no_operating_point = no_operating_point_reason(spec_class) or ""
    report.no_activity = no_activity_reason(spec_class) or ""


def declare_read(report: Declares, readings: Readings) -> None:
    """Records in `report` what the block's spec declares and refuses, as
    `readings` give it, as `declare` records a spec class's; none for a
    block without a spec."""
    if not readings.given:
        return
    report.declared.extend(readings.declared)
    report.no_operating_point = readings.no_operating_point or ""
    report.no_activity = readings.no_activity or ""


def count(package: circuit_pb2.Package, kinds: Collection[str]) -> int:
    """How many devices of `kinds`, their fields of `Device.kind`
    ("mosfet", "pdk_resistor"), `package`'s top module has, at every level
    of its hierarchy."""
    modules = {module.name: module for module in package.modules}

    def of(name: str) -> int:
        netlist = modules[name].netlist
        own = sum(d.WhichOneof("kind") in kinds for d in netlist.devices)
        return own + sum(of(inner.module) for inner in netlist.instances)

    return of(package.top)


def unchecked(
    report: Declares,
    given: bool,
    pdk: str,
    answer: Answer,
    target: str,
    held: int,
) -> str:
    """Why `target`'s check has nothing to measure, or "": of a block that
    has what the check holds (`held`, how many of it the report counts), a
    block without a spec (`given` false) or a spec that declares no DC state
    and no activity, as `report` records it (`declare`); and `pdk`, whose
    answer to the hazard is `answer`, answering it unchecked, which it
    records in `report` (`unanswered`), by which the test waives the
    target's opt-out. A block without what the check holds has nothing at
    risk, whatever its spec declares: the check measures nothing, and its
    test takes no exception to the target's opt-out, the electromigration
    check's, which each check of the pool follows and which isn't the
    check's own concern then (pool_reading.py's `opt_out_problem`)."""
    report.unanswered = answer.WhichOneof("answer") == "unchecked"
    if held and not given:
        return f"{target} has no spec"
    if held and not report.declared:
        return (
            "its spec declares no DC state and no activity: "
            f"{report.no_operating_point}; {report.no_activity}"
        )
    if report.unanswered:
        return f"{pdk} answers it unchecked: {answer.unchecked.reason}"
    return ""
