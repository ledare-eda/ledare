"""What the tests of the checks that read the electromigration check's pool
share of their verdicts, the electromigration check's own, the voltage
check's, the resistor currents', the high-voltage wells', the poly checks',
the hot carrier check's and the diode bias check's: what the target lists
for a check, from the test's arguments (`known`, `opted_out`); the verdict
on a target's opt-out, by the check's key, what it reads and whether the
block has what the check holds (`opt_out_problem`); and the verdict where
the opt-out or the block's want of what the check holds decides it
(`opt_out_verdict`). Apart from the actions' programs, as each test's
verdict is (decisions/verification.md, "No action's program contains a
test's judging code")."""

from __future__ import annotations

from collections.abc import Sequence
from typing import Protocol

from ic.ledare import listing


def known(arguments: Sequence[str], check: str) -> dict[str, listing.Entry]:
    """`--known` arguments, the target's entries of `known_violations` for
    `check`, "<check>|<item>|<at_most>|<why>", by item."""
    return listing.known(arguments, (check,))[check]


def opted_out(arguments: Sequence[str], check: str) -> str:
    """Why the target's `unchecked` says that `check` has nothing to read,
    from `--unchecked` arguments, "<check>|<why>"; "" where it doesn't name
    the check."""
    return listing.unchecked(arguments, (check,)).get(check, "")


class Declared(Protocol):
    """A report of a check that reads the pool: what the block's spec
    declares and refuses, as the check's action records it, of which cell
    and process, and why the check has nothing to read, which the test
    marks for the target's opt-out."""

    @property
    def cell(self) -> str: ...

    @property
    def declared(self) -> Sequence[str]: ...

    @property
    def no_operating_point(self) -> str: ...

    @property
    def no_activity(self) -> str: ...

    @property
    def pdk(self) -> str: ...

    unchecked: str


def opt_out_problem(
    report: Declared,
    check: str,
    reads: str,
    *,
    target: str,
    no_check: str,
    absent: str = "",
    unanswered: bool = False,
) -> str | None:
    """What is wrong with why a target's `unchecked` says that `check`, its
    key (`CHECKS` in ic/ledare/listing.bzl), has nothing to read, `no_check`
    ("" where it doesn't name the check), given whether the block has what
    the check holds, and what its spec declares, as `report` says. Where the
    block has none of it (`absent` names it, "MOSFET", as the check's
    reading finds from the report's count), the check has nothing to judge,
    whatever the spec declares, and refuses the opt-out. Else it needs it
    where nothing declares a DC state or an activity (`declared`, and why
    it declares none of either), as the use then states no lifetime whose
    supplies the pool would simulate, but where the PDK answers the hazard
    unchecked (`unanswered`), whose line is then the PDK's, whatever the
    target lists; and refuses it where the spec declares one, at which the
    check reads `reads`, so that it can't go stale. A report without
    declarations and refusals is of a block without a spec, as a spec that
    neither declares nor refuses a hook fails when its class is defined."""
    if absent:
        if not no_check:
            return None
        return (
            f"{target}'s unchecked names {check} ({no_check!r}), but "
            f"{report.cell} has no {absent}, which the check would hold: "
            "remove it from its BUILD.bazel"
        )
    hooks = list(report.declared)
    if hooks and no_check:
        return (
            f"{target}'s unchecked names {check} ({no_check!r}), but its spec "
            f"declares {', '.join(hooks)}, at which the check reads {reads}: "
            "remove it from its BUILD.bazel"
        )
    if not hooks and not no_check and not unanswered:
        why = (
            "has a spec that declares no DC state and no activity "
            f"(no_operating_point={report.no_operating_point!r}, "
            f"no_activity={report.no_activity!r})"
            if report.no_operating_point or report.no_activity
            else "has no spec"
        )
        return (
            f"{target} {why}, so the {check} check has nothing to read: its "
            "target says so, with why, in its BUILD.bazel: "
            f'unchecked = {{"{check}": "why"}}'
        )
    return None


def opt_out_verdict(
    report: Declared,
    check: str,
    reads: str,
    *,
    target: str,
    no_check: str,
    listed: Sequence[str],
    absent: str = "",
    unanswered: bool = False,
) -> list[str] | None:
    """What fails `report`, which `target`'s action wrote, where its target's
    opt-out or the block's want of what the check holds decides it,
    whatever was measured: what is wrong with the opt-out (`no_check`, why
    its `unchecked` names `check`, the check's key; `opt_out_problem`, by
    what the check `reads`, what the block has none of, `absent`, and
    whether the PDK answers the hazard unchecked, `unanswered`);
    where the block has none of what the check holds, each of `listed`, the
    target's entries of `known_violations` for the check, as nothing is at
    risk; else, where the target opts out or the action found nothing to
    read (the report's `unchecked`), each of `listed`, which the check
    doesn't measure, marking `report` unchecked for the opt-out's reason.
    None where the check's findings decide it."""
    problem = opt_out_problem(
        report,
        check,
        reads,
        target=target,
        no_check=no_check,
        absent=absent,
        unanswered=unanswered,
    )
    if absent:
        return [
            f"the target lists {item} for {check}, but {report.cell} has no "
            f"{absent} on {report.pdk}: remove it"
            for item in listed
        ] + ([problem] if problem is not None else [])
    if problem is not None:
        return [problem]
    if no_check:
        report.unchecked = no_check
    if report.unchecked:
        return [
            f"known_violations lists {item}, which the check doesn't measure "
            f"on {report.pdk}: {report.unchecked}"
            for item in listed
        ]
    return None
