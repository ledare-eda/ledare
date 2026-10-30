"""The high-voltage wells' test's verdict on its check's report, from the
report alone (`judge`): its target's opt-out, which must say what the spec
declares (`opt_out_problem`); what kept the check from measuring
(`error`); and a net above the rule's voltage with a well that the marker
doesn't cover, which the target's `known_violations` doesn't list for the
check, and an entry that no longer falls short or names no net that a
well is on (`known_problems`), each item as `known_violations` names it,
the net, "vdd" or "X1/mid" (ic/ledare/listing.py); and the report for
people (`summary`). The check holds a rule, not a figure, so an entry
states no `at_most`. Apart from the action's program,
high_voltage_wells_main.py, so that an edit of how the test judges reruns
no action (decisions/verification.md, "No action's program contains a
test's judging code")."""

from __future__ import annotations

from collections.abc import Mapping, Sequence

from ic.ledare import listing
from ic.ledare.layout.signoff import high_voltage_wells_report_pb2, pool_reading

# The key that names the check in `known_violations` and `unchecked`
# (ic/ledare/listing.bzl, `CHECKS`), the hazard's field of `Signoff`.
CHECK = "high_voltage_wells"

_Finding = high_voltage_wells_report_pb2.WellFinding


def known(arguments: Sequence[str]) -> dict[str, listing.Entry]:
    """`--known` arguments, the target's entries of `known_violations` for
    the check, "high_voltage_wells|<item>||<why>", by item."""
    return listing.known(arguments, (CHECK,))[CHECK]


def opted_out(arguments: Sequence[str]) -> str:
    """Why the target's `unchecked` says that the check has nothing to read,
    from `--unchecked` arguments, "high_voltage_wells|<why>"; "" where it
    doesn't name the check."""
    return listing.unchecked(arguments, (CHECK,)).get(CHECK, "")


def opt_out_problem(
    report: high_voltage_wells_report_pb2.HighVoltageWellsReport,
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
        "the high-voltage wells' check",
        "its wells' nets",
        report.declared,
        report.no_operating_point,
        report.no_activity,
        no_check,
        target,
    )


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
    alone: its target's opt-out (`no_check`, why its `unchecked` names the
    check) must say what the spec declares (`opt_out_problem`), failing it
    whatever was measured; what kept the check from measuring (`error`);
    and a shortfall must be what `known` lists, the target's entries of
    `known_violations` for the check (`known_problems`); a listed one is
    stale where the check measures nothing. It marks `report` as the target
    sees it: unchecked for the opt-out's reason, and each listed net with
    its entry."""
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
        f"{rule.above.volts:g} V covered by {rule.marker}"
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
