"""The resistor current test's verdict on its check's report, from the report
alone (`judge`): its target's opt-out, the electromigration check's, which
it follows, which must say what the spec declares where the block has what
the check holds (signoff/pool_reading.py's `opt_out_verdict`, as the other
checks that read the electromigration check's pool hold it); what kept the
check from measuring (`error`); and a resistor over its figure that the
target's `known_violations` doesn't list for the check, or more over it than
the entry accepts, and an entry that no longer falls short or names no
resistor that the check holds to a figure (`known_problems`), each item as
`known_violations` names it, "R1" or "X1:R1" (ledare/listing.py); and the
report for people (`summary`). It judges the guideline beside it, the
current that the PDK prefers (`PREFERRED`), alike, by its own key, whose
report its own action writes. Apart from the actions' programs,
resistor_currents_main.py and preferred_resistor_currents_main.py, so that
an edit of how the test judges reruns no action (decisions/verification.md,
"No action's program contains a test's judging code")."""

from __future__ import annotations

from collections.abc import Mapping

from ledare import listing
from ledare.pdk import pdk_pb2
from ledare.signoff import pool_reading
from ledare.signoff.resistor_currents import resistor_currents_report_pb2

# The key that names the check in `known_violations` and `unchecked`
# (ledare/listing.bzl, `CHECKS`), the hazard's field of `Signoff`; and
# the guideline's beside it, the current that the PDK prefers, which the
# same code holds in an action and a test of their own.
CHECK = "resistor_currents"
PREFERRED = "preferred_resistor_currents"

# Each check, for people, as its test and its failures name it.
NAMES = {CHECK: "resistor current", PREFERRED: "preferred resistor current"}

# What the check reads at the DC states and the activities that the spec
# declares, as its opt-out's problem says.
READS = "its resistors' currents"

# What the check holds, as its failures name it: a block without one has
# nothing at risk, and its test needs no opt-out
# (signoff/pool_reading.py's `opt_out_problem`).
SUBJECT = "resistor"

# What a kind of figures is, for people, as the test and the sign-off table
# (signoff/table.py) say it.
KINDS = {
    pdk_pb2.VoltageFigures.RELIABILITY: "a limit for a resistor's life",
    pdk_pb2.VoltageFigures.MODEL_VALIDITY: (
        "model validity, not a limit for a resistor's life"
    ),
    pdk_pb2.VoltageFigures.PREFERRED_USE: (
        "a preference that the source states without a reason, within the "
        "range where its models are valid"
    ),
}

_Finding = resistor_currents_report_pb2.ResistorCurrentFinding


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
    check: str = CHECK,
) -> list[str]:
    """What fails `report`, of `check` (`CHECK` or `PREFERRED`), by what
    `known` lists, by item: a resistor over its figure that it doesn't
    list, or more over it than the entry accepts; and an entry of a
    resistor that is within its figure, that no figure holds, or that the
    report doesn't have. Marks each listed resistor in `report` with its
    entry."""
    problems: list[str] = []
    found = {f.item: f for f in report.resistors}
    for listed, entry in sorted(known.items()):
        finding = found.get(listed)
        if finding is None:
            problems.append(
                f"known_violations lists {listed}, which the {NAMES[check]} "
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
    check: str = CHECK,
) -> list[str]:
    """What fails `report`, which `target`'s action of `check` (`CHECK` or
    `PREFERRED`) wrote, from the report alone: its target's opt-out
    (`no_check`, why the electromigration check's `unchecked` entry, which
    it follows, says that the check has nothing to read), no concern of its
    own where the block has no resistor (`SUBJECT`), which must else say
    what the spec declares, failing it whatever was measured, and a listed
    resistor is stale where the check measures nothing
    (`pool_reading.opt_out_verdict`); what kept the check from measuring
    (`error`); and a shortfall must be what `known` lists, the target's
    entries of `known_violations` for the check (`known_problems`). It marks
    `report` as the target sees it: unchecked for the opt-out's reason, and
    each listed resistor with its entry."""
    verdict = pool_reading.opt_out_verdict(
        report,
        check,
        READS,
        target=target,
        no_check=no_check,
        listed=sorted(known),
        absent="" if report.resistor_count else SUBJECT,
        unanswered=report.unanswered,
    )
    if verdict is not None:
        return verdict
    if report.error:
        return [report.error]
    return known_problems(report, known, check)


def summary(
    report: resistor_currents_report_pb2.ResistorCurrentsReport, check: str = CHECK
) -> str:
    """What `report`, of `check`, says, for people: each resistor's worst
    current per um at the DC states against its figure, a guideline's where
    the PDK states it so, every one over it, and its peak over the
    activities, unchecked."""
    head = f"{NAMES[check].capitalize()}s of {report.cell} on {report.pdk}"
    if report.unchecked:
        return f"{head}: unchecked: {report.unchecked}"
    if report.error:
        return f"{head}: not measured: {report.error}"
    source = report.source + (", a guideline" if report.guideline else "")
    lines = [f"{head}, held to {source} ({KINDS.get(report.kind, 'figures')})"]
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
