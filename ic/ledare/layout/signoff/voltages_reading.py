"""The voltage test's verdict on its check's report, from the report alone
(`judge`): its target's opt-out, which must say what the spec declares
(`opt_out_problem`); what kept the check from measuring (`error`); and an
item over its figure that the target's `known_violations` doesn't list for
the check, or more over it than the entry accepts, and an entry that no
longer falls short or names nothing that the check holds to a figure
(`known_problems`), each item as `known_violations` names it, "M3: V_GS" or
"core: supply" (ic/ledare/listing.py); and the report for people
(`summary`). Apart from the action's program, voltages_main.py, so that an
edit of how the test judges reruns no action (decisions/verification.md,
"No action's program contains a test's judging code")."""

from __future__ import annotations

from collections.abc import Mapping, Sequence

from ic.ledare import listing
from ic.ledare.layout.signoff import voltages_report_pb2
from ic.ledare.pdk import pdk_pb2

# The key that names the check in `known_violations` and `unchecked`
# (ic/ledare/listing.bzl, `CHECKS`), the hazard's field of `Signoff`.
CHECK = "voltages"

# What a kind of figures is, for people, as the sign-off table says it.
_KINDS = {
    pdk_pb2.VoltageFigures.RELIABILITY: "limits for a device's life",
    pdk_pb2.VoltageFigures.MODEL_VALIDITY: (
        "model validity, not limits for a device's life"
    ),
}


def known(arguments: Sequence[str]) -> dict[str, listing.Entry]:
    """`--known` arguments, the target's entries of `known_violations` for
    the check, "voltages|<item>|<at_most>|<why>", by item."""
    return listing.known(arguments, (CHECK,))[CHECK]


def opted_out(arguments: Sequence[str]) -> str:
    """Why the target's `unchecked` says that the check has nothing to read,
    from `--unchecked` arguments, "voltages|<why>"; "" where it doesn't name
    the check."""
    return listing.unchecked(arguments, (CHECK,)).get(CHECK, "")


def opt_out_problem(
    report: voltages_report_pb2.VoltagesReport, no_check: str, target: str
) -> str | None:
    """What is wrong with why a target's `unchecked` says that the check has
    nothing to read, `no_check` ("" where it doesn't name the check), given
    what its block's spec declares, as `report` says: the check needs it
    where nothing declares a DC state or an activity, as the use then states
    no lifetime whose supplies it would read, and refuses it where the spec
    declares one, so that it can't go stale, as the electromigration test
    holds its own."""
    hooks = list(report.declared)
    if hooks and no_check:
        return (
            f"{target}'s unchecked names voltages ({no_check!r}), but its spec "
            f"declares {', '.join(hooks)}, by which the check reads its use's "
            "supplies: remove it from its BUILD.bazel"
        )
    if not hooks and not no_check:
        why = (
            "has a spec that declares no DC state and no activity "
            f"(no_operating_point={report.no_operating_point!r}, "
            f"no_activity={report.no_activity!r})"
            if report.no_operating_point or report.no_activity
            else "has no spec"
        )
        return (
            f"{target} {why}, so the voltage check has nothing to read: its "
            "target says so, with why, in its BUILD.bazel: unchecked = "
            '{"voltages": "why"}'
        )
    return None


def _volts(volts: float) -> str:
    return f"{volts:.4g} V"


def describe(finding: voltages_report_pb2.VoltageFinding) -> str:
    """An item's worst value against its figure, and where, for people."""
    text = f"{finding.item}, {_volts(finding.volts)}"
    if finding.unchecked:
        text += f", unchecked: {finding.unchecked}"
    else:
        text += f", {finding.ratio:.3g} of {_volts(finding.limit_v)}"
        if finding.bound:
            text += f" (its {', '.join(finding.bound)})"
    if finding.state:
        text += f"; {finding.state} at {finding.condition}"
    return text


def known_problems(
    report: voltages_report_pb2.VoltagesReport,
    known: Mapping[str, listing.Entry],
) -> list[str]:
    """What fails `report` by what `known` lists, by item: an item over its
    figure that it doesn't list, or more over it than the entry accepts; and
    an entry of an item that is within its figure, that the check holds to
    none, or that the report doesn't have. Marks each listed item in
    `report` with its entry."""
    problems: list[str] = []
    found = {f.item: f for f in [*report.supplies, *report.terminals]}
    for listed, entry in sorted(known.items()):
        finding = found.get(listed)
        if finding is None:
            problems.append(
                f"known_violations lists {listed}, which the voltage check "
                f"doesn't measure in {report.cell} on {report.pdk}"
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
    for finding in [*report.supplies, *report.terminals]:
        if finding.over and finding.item not in known:
            problems.append(
                f"{finding.item} is over its figure, which known_violations "
                f"doesn't list on {report.pdk}: {describe(finding)}"
            )
    return problems


def judge(
    report: voltages_report_pb2.VoltagesReport,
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
    sees it: unchecked for the opt-out's reason, and each listed item with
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


def summary(report: voltages_report_pb2.VoltagesReport) -> str:
    """What `report` says, for people: the use's highest supply against
    each class, each quantity's worst at the DC states, every item over its
    figure, and what the check left out."""
    head = f"Voltages of {report.cell} on {report.pdk}"
    if report.unchecked:
        return f"{head}: unchecked: {report.unchecked}"
    if report.error:
        return f"{head}: not measured: {report.error}"
    states = ", ".join(report.states) or "none, as its spec declares none"
    lines = [
        f"{head}, held to {report.source} ({_KINDS.get(report.kind, 'figures')})",
        f"  At the use's highest supply, {_volts(report.supply_v)}, each class:",
        *(f"    {describe(finding)}" for finding in report.supplies),
        f"  At the DC states, {states}"
        + (f", at {report.conditions}" if report.states else "")
        + (", the worst of each quantity:" if report.terminals else ""),
    ]
    worst: dict[str, voltages_report_pb2.VoltageFinding] = {}
    for finding in report.terminals:
        best = worst.get(finding.quantity)
        if best is None or (finding.ratio, finding.volts) > (best.ratio, best.volts):
            worst[finding.quantity] = finding
    lines += [f"    {describe(finding)}" for finding in worst.values()]
    over = [f for f in [*report.supplies, *report.terminals] if f.over]
    lines.append(
        f"  {len(over)} item{'' if len(over) == 1 else 's'} over their figures"
    )
    for finding in over:
        known = (
            f"; known, at most {finding.at_most:g}: {finding.known}"
            if finding.known
            else ""
        )
        lines.append(f"    {describe(finding)}{known}")
    if report.activities:
        lines.append(
            f"  The activities {', '.join(report.activities)}: unchecked: "
            f"{report.activities_unchecked}"
        )
    return "\n".join(lines)
