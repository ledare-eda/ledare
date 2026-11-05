"""What the checks that read the electromigration check's pool beside it
share of how they measure, the voltage check's, the resistor currents', the
high-voltage wells' and the poly checks' (each `measure_target`): what the
block's spec declares and refuses, which each report records for its test
to hold the target's opt-out to (`declare`); why a check has nothing to
measure (`unchecked`); and what the block's use, its circuit or the PDK
gives a check that it can't take, which a report records as its `error`
(`ERRORS`). How each holds a value to a figure is holding.py's. The steps
where the checks differ, what each reads of the pool and of the PDK's
answer, are each check's own. A library that judges nothing, in the
actions' programs alone."""

from __future__ import annotations

from collections.abc import MutableSequence
from typing import Any, Protocol

from ic.ledare.layout.electromigration.shapes import ElectromigrationError
from ic.ledare.layout.electromigration.simulation import declared
from ic.ledare.layout.tech import TechError
from ic.ledare.requirements import RequirementError
from ic.ledare.spec.spec import Spec, no_activity_reason, no_operating_point_reason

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
    without a spec."""
    if spec_class is None:
        return
    report.declared.extend(declared(spec_class))
    report.no_operating_point = no_operating_point_reason(spec_class) or ""
    report.no_activity = no_activity_reason(spec_class) or ""


def unchecked(
    report: Declares,
    spec: Spec[Any, Any] | None,
    pdk: str,
    answer: Answer,
    target: str,
) -> str:
    """Why `target`'s check has nothing to measure, or "": a block without a
    spec (`spec` None), a spec that declares no DC state and no activity, as
    `report` records it (`declare`), or `pdk`, whose answer to the hazard is
    `answer`, answering it unchecked."""
    if spec is None:
        return f"{target} has no spec"
    if not report.declared:
        return (
            "its spec declares no DC state and no activity: "
            f"{report.no_operating_point}; {report.no_activity}"
        )
    if answer.WhichOneof("answer") == "unchecked":
        return f"{pdk} answers it unchecked: {answer.unchecked.reason}"
    return ""
