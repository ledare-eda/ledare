"""The high-voltage wells' test's verdict on its check's report, from the
report alone (`judge`): its target's opt-out, the electromigration check's,
which it follows, which must say what the spec declares where the block has
what the check holds (signoff/pool_reading.py's `opt_out_verdict`, as the
other checks that read the electromigration check's pool hold it); what kept
the check from measuring (`error`); and a net above the rule's voltage with
a well that the marker doesn't cover, which the target's `known_violations`
doesn't list for the check, and an entry that no longer falls short or names
no net that a well is on (`known_problems`), each item as `known_violations`
names it, the net, "vdd" or "X1/mid" (ledare/listing.py); and the report for
people (`summary`). The check holds a rule, not a figure, so an entry states
no `at_most`. Apart from the action's program, high_voltage_wells_report.rs,
so that an edit of how the test judges reruns no action
(decisions/verification.md, "No action's program contains a test's judging
code")."""

from __future__ import annotations

from collections.abc import Mapping

from ledare import listing
from ledare.quantity import quantity
from ledare.signoff import pool_reading
from ledare.signoff.high_voltage_wells import high_voltage_wells_report_pb2

# The key that names the check in `known_violations` and `unchecked`
# (ledare/listing.bzl, `CHECKS`), the hazard's field of `Signoff`.
CHECK = "high_voltage_wells"

# What the check reads at the DC states and the activities that the spec
# declares, as its opt-out's problem says.
READS = "its wells' nets"

# What the check holds, as its failures name it: a block without one has
# nothing at risk, and its test needs no opt-out
# (signoff/pool_reading.py's `opt_out_problem`).
SUBJECT = "n-well"

_Finding = high_voltage_wells_report_pb2.WellFinding


def describe(finding: _Finding) -> str:
    """A net's wells against the rule, for people."""
    text = (
        f"{finding.item}, {finding.wells} well{'' if finding.wells == 1 else 's'}"
        f" ({finding.marked} marked), {finding.volts:.4g} V"
    )
    text += (
        f", above {finding.above_v:g} V"
        if finding.high
        else f", within {finding.above_v:g} V"
    )
    if finding.state:
        text += f"; {finding.state} at {finding.condition}"
    if finding.HasField("time_s"):
        text += f", {finding.time_s * 1e9:.4g} ns into its period"
    if finding.falls_short:
        text += f"; unmarked at ({finding.x_um:g}, {finding.y_um:g}) um"
    return text


def known_problems(
    report: high_voltage_wells_report_pb2.HighVoltageWellsReport,
    known: Mapping[str, listing.Entry],
) -> list[str]:
    """What fails `report` by what `known` lists, by item: a net that falls
    short and that it doesn't list; and an entry of a net that no longer
    falls short, or that no well is on. Marks each listed net in `report`
    with its entry."""
    problems: list[str] = []
    found = {f.item: f for f in report.wells}
    for listed, entry in sorted(known.items()):
        finding = found.get(listed)
        if finding is None:
            problems.append(
                f"known_violations lists {listed}, which no well that the check "
                f"measures is on in {report.cell} on {report.pdk}"
            )
            continue
        finding.known = entry.why
        if not finding.falls_short:
            problems.append(
                f"known_violations lists {listed}, which no longer falls short: "
                f"{describe(finding)}; remove it from the list"
            )
    for finding in report.wells:
        if finding.falls_short and finding.item not in known:
            problems.append(
                f"{finding.item}'s wells are above {finding.above_v:g} V without "
                f"{report.rule.marker} over them, which known_violations doesn't "
                f"list on {report.pdk}: {describe(finding)}"
            )
    return problems


def judge(
    report: high_voltage_wells_report_pb2.HighVoltageWellsReport,
    target: str,
    no_check: str,
    known: Mapping[str, listing.Entry],
) -> list[str]:
    """What fails `report`, which `target`'s action wrote, from the report
    alone: its target's opt-out (`no_check`, why the electromigration
    check's `unchecked` entry, which it follows, says that the check has
    nothing to read), no concern of its own where the cell has no n-well
    (`SUBJECT`), which must else say what the spec declares, failing it
    whatever was measured, and a listed net is stale where the check
    measures nothing (`pool_reading.opt_out_verdict`); what kept the check
    from measuring (`error`); and a shortfall must be what `known` lists,
    the target's entries of `known_violations` for the check
    (`known_problems`). It marks `report` as the target sees it: unchecked
    for the opt-out's reason, and each listed net with its entry."""
    verdict = pool_reading.opt_out_verdict(
        report,
        CHECK,
        READS,
        target=target,
        no_check=no_check,
        listed=sorted(known),
        absent="" if report.well_count else SUBJECT,
        unanswered=report.unanswered,
    )
    if verdict is not None:
        return verdict
    if report.error:
        return [report.error]
    return known_problems(report, known)


def summary(report: high_voltage_wells_report_pb2.HighVoltageWellsReport) -> str:
    """What `report` says, for people: each net that a well is on, its
    highest voltage at the rule's supply against the rule, and every one
    that falls short."""
    head = f"High-voltage wells of {report.cell} on {report.pdk}"
    if report.unchecked:
        return f"{head}: unchecked: {report.unchecked}"
    if report.error:
        return f"{head}: not measured: {report.error}"
    rule = report.rule
    lines = [
        f"{head}, held to {report.source}: every {rule.well} on a net above "
        f"{quantity.value_in(rule.above, 'V'):g} V covered by {rule.marker}"
    ]
    read = " and ".join(
        f"{what} {', '.join(names)}"
        for what, names in (
            ("at the DC states", report.states),
            ("over the periods of the activities", report.activities),
        )
        if names
    )
    if not report.wells:
        lines.append(f"  No {rule.well}")
    else:
        lines.append(
            f"  {read[:1].upper()}{read[1:]}, at {report.conditions}, each "
            "net's highest:"
        )
        lines += [f"    {describe(finding)}" for finding in report.wells]
        short = [f for f in report.wells if f.falls_short]
        lines.append(f"  {len(short)} net{'' if len(short) == 1 else 's'} short")
        for finding in short:
            accepted = f"; known: {finding.known}" if finding.known else ""
            lines.append(f"    {describe(finding)}{accepted}")
    return "\n".join(lines)
