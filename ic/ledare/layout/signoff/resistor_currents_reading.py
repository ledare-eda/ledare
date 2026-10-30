"""The resistor current test's verdict on its check's report, from the
report alone (`judge`): its target's opt-out, which must say what the spec
declares (`opt_out_problem`); what kept the check from measuring (`error`);
and a resistor over its figure that the target's `known_violations` doesn't
list for the check, or more over it than the entry accepts, and an entry
that no longer falls short or names no resistor that the check holds to a
figure (`known_problems`), each item as `known_violations` names it, "R1"
or "X1:R1" (ic/ledare/listing.py); and the report for people (`summary`).
Apart from the action's program, resistor_currents_main.py, so that an
edit of how the test judges reruns no action (decisions/verification.md,
"No action's program contains a test's judging code")."""

from __future__ import annotations

from collections.abc import Mapping, Sequence

from ic.ledare import listing
from ic.ledare.layout.signoff import pool_reading, resistor_currents_report_pb2
from ic.ledare.pdk import pdk_pb2

# The key that names the check in `known_violations` and `unchecked`
# (ic/ledare/listing.bzl, `CHECKS`), the hazard's field of `Signoff`.
CHECK = "resistor_currents"

# What a kind of figures is, for people, as the test and the sign-off table
# (table.py) say it.
KINDS = {
    pdk_pb2.VoltageFigures.RELIABILITY: "a limit for a resistor's life",
    pdk_pb2.VoltageFigures.MODEL_VALIDITY: (
        "model validity, not a limit for a resistor's life"
    ),
}

_Finding = resistor_currents_report_pb2.ResistorCurrentFinding


def known(arguments: Sequence[str]) -> dict[str, listing.Entry]:
    """`--known` arguments, the target's entries of `known_violations` for
    the check, "resistor_currents|<item>|<at_most>|<why>", by item."""
    return listing.known(arguments, (CHECK,))[CHECK]


def opted_out(arguments: Sequence[str]) -> str:
    """Why the target's `unchecked` says that the check has nothing to read,
    from `--unchecked` arguments, "resistor_currents|<why>"; "" where it
    doesn't name the check."""
    return listing.unchecked(arguments, (CHECK,)).get(CHECK, "")


def opt_out_problem(
    report: resistor_currents_report_pb2.ResistorCurrentsReport,
    no_check: str,
    target: str,
) -> str | None:
    """What is wrong with why a target's `unchecked` says that the check has
    nothing to read, `no_check` ("" where it doesn't name the check), given
    what its block's spec declares, as `report` says
    (`pool_reading.opt_out_problem`, as the resistor currents' and the
    high-voltage wells' tests hold it)."""
    return pool_reading.opt_out_problem(
        CHECK,
        "the resistor current check",
        "its resistors' currents",
        report.declared,
        report.no_operating_point,
        report.no_activity,
        no_check,
        target,
    )


def _per_um(ma_per_um: float) -> str:
    return f"{ma_per_um * 1e3:.4g} uA/um"


def describe(finding: _Finding) -> str:
    """A resistor's worst current per um against its figure, and where,
    for people."""
    text = (
        f"{finding.item}, {_per_um(finding.ma_per_um)} "
        f"({finding.ma * 1e3:.4g} uA in {finding.width_um:.4g} um)"
    )
    if finding.unchecked:
        text += f", unchecked: {finding.unchecked}"
    else:
        text += f", {finding.ratio:.3g} of {_per_um(finding.limit_ma_per_um)}"
    if finding.state:
        text += f"; {finding.state} at {finding.condition}"
    return text


def known_problems(
    report: resistor_currents_report_pb2.ResistorCurrentsReport,
    known: Mapping[str, listing.Entry],
) -> list[str]:
    """What fails `report` by what `known` lists, by item: a resistor over
    its figure that it doesn't list, or more over it than the entry
    accepts; and an entry of a resistor that is within its figure, that no
    figure holds, or that the report doesn't have. Marks each listed
    resistor in `report` with its entry."""
    problems: list[str] = []
    found = {f.item: f for f in report.resistors}
    for listed, entry in sorted(known.items()):
        finding = found.get(listed)
        if finding is None:
            problems.append(
                f"known_violations lists {listed}, which the resistor current "
                f"check doesn't measure at a DC state in {report.cell} on "
                f"{report.pdk}"
            )
            continue
        finding.known = entry.why
        finding.at_most = entry.at_most or 0.0
        if finding.unchecked:
            problems.append(
                f"known_violations lists {listed}, which no figure holds: "
                f"{finding.unchecked}"
            )
        elif not finding.over:
            problems.append(
                f"known_violations lists {listed}, which is "
                f"{finding.ratio:.3g} of its figure: remove it from the list"
            )
        elif entry.at_most is None or finding.ratio > entry.at_most:
            problems.append(
                f"{listed} is {finding.ratio:.3g} of its figure, more than the "
                f"{entry.at_most or 0:g} that known_violations accepts: "
                f"{describe(finding)}"
            )
    for finding in report.resistors:
        if finding.over and finding.item not in known:
            problems.append(
                f"{finding.item} is over its figure, which known_violations "
                f"doesn't list on {report.pdk}: {describe(finding)}"
            )
    return problems


def judge(
    report: resistor_currents_report_pb2.ResistorCurrentsReport,
    target: str,
    no_check: str,
    known: Mapping[str, listing.Entry],
) -> list[str]:
    """What fails `report`, which `target`'s action wrote, from the report
    alone: its target's opt-out (`no_check`, why its `unchecked` names the
    check) must say what the spec declares (`opt_out_problem`), failing it
    whatever was measured; what kept the check from measuring (`error`);
    and a shortfall must be what `known` lists, the target's entries of
    `known_violations` for the check (`known_problems`); a listed one is
    stale where the check measures nothing. It marks `report` as the target
    sees it: unchecked for the opt-out's reason, and each listed resistor
    with its entry."""
    problem = opt_out_problem(report, no_check, target)
    if problem is not None:
        return [problem]
    if no_check:
        report.unchecked = no_check
    if report.unchecked:
        return [
            f"known_violations lists {listed}, which the check doesn't measure "
            f"on {report.pdk}: {report.unchecked}"
            for listed in sorted(known)
        ]
    if report.error:
        return [report.error]
    return known_problems(report, known)


def summary(report: resistor_currents_report_pb2.ResistorCurrentsReport) -> str:
    """What `report` says, for people: each resistor's worst current per
    um at the DC states against its figure, every one over it, and its peak
    over the activities, unchecked."""
    head = f"Resistor currents of {report.cell} on {report.pdk}"
    if report.unchecked:
        return f"{head}: unchecked: {report.unchecked}"
    if report.error:
        return f"{head}: not measured: {report.error}"
    lines = [f"{head}, held to {report.source} ({KINDS.get(report.kind, 'figures')})"]
    if not report.resistors and not report.transients:
        lines.append("  No resistors")
        return "\n".join(lines)
    states = ", ".join(report.states) or "none, as its spec declares none"
    lines.append(
        f"  At the DC states, {states}"
        + (f", at {report.conditions}" if report.states else "")
        + (", each resistor's worst:" if report.resistors else "")
    )
    lines += [f"    {describe(finding)}" for finding in report.resistors]
    over = [f for f in report.resistors if f.over]
    lines.append(
        f"  {len(over)} resistor{'' if len(over) == 1 else 's'} over their figures"
    )
    for finding in over:
        accepted = (
            f"; known, at most {finding.at_most:g}: {finding.known}"
            if finding.known
            else ""
        )
        lines.append(f"    {describe(finding)}{accepted}")
    if report.activities:
        lines.append(
            f"  Over the activities {', '.join(report.activities)}, each "
            "resistor's peak:"
        )
        lines += [
            f"    {finding.item}, {_per_um(finding.ma_per_um)}; "
            f"{finding.state} at {finding.condition}"
            for finding in report.transients
        ]
        lines.append(f"    unchecked: {report.transients_unchecked}")
    return "\n".join(lines)
