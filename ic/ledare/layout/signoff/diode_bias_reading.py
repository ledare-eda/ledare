"""The diode bias test's verdict on its check's report, from the report
alone (`judge`): its target's opt-out, which must say what the spec
declares where the block has a diode (pool_reading.py's
`opt_out_verdict`, as the other checks that read the electromigration
check's pool hold theirs), and is refused where it has none, as nothing
is then at risk; what kept the check from measuring (`error`); what the
target takes of Ledare's estimate of the figure, which it may override
and not decline (`as_taken`); and a forward-biased diode, over its
junction's figure, which fails the test whatever the target lists, as
its rule, ANT.16's or SkyWater's AntennaDiode's reverse bias, is no
block's to accept (`rule_problems`), each diode named by the path of its
instances, "D1" or "X1:D1"; and the report for people (`summary`). Apart
from the action's program, diode_bias_main.py, so that an edit of how the
test judges reruns no action (decisions/verification.md, "No action's
program contains a test's judging code")."""

from __future__ import annotations

import math
from collections.abc import Mapping

from ic.ledare import listing
from ic.ledare.layout.signoff import diode_bias_report_pb2, holding, pool_reading

# The key that names the check in `unchecked` (ic/ledare/listing.bzl,
# `CHECKS`), the hazard's field of `Signoff`.
CHECK = "diode_bias"

# What the check reads at the DC states and the activities that the spec
# declares, as its opt-out's problem says.
READS = "its diodes' terminals"

_Finding = diode_bias_report_pb2.DiodeFinding
_Report = diode_bias_report_pb2.DiodeBiasReport


def _volts(volts: float) -> str:
    return f"{volts:.4g} V"


def where(finding: _Finding) -> str:
    """Where a diode is at its worst: "typical at tt", or "cycling at tt,
    3.2 ns into its period"."""
    text = f"{finding.state} at {finding.condition}"
    if finding.HasField("time_s"):
        text += f", {finding.time_s * 1e9:.4g} ns into its period"
    return text


def describe(finding: _Finding) -> str:
    """A diode's worst against its figure, for people: "D1, forward-biased
    by 0.45 V, over 0.3 V, the forward bias of `core: nmos`; typical at
    tt"."""
    if finding.volts > 0:
        text = f"{finding.item}, forward-biased by {_volts(finding.volts)}"
    else:
        text = (
            f"{finding.item}, reverse-biased throughout, by at least "
            f"{_volts(abs(finding.volts))}"
        )
    figure = f"the forward bias of {finding.junction}" + (
        f" by {finding.estimate}" if finding.estimate else ""
    )
    if finding.unchecked:
        text += f"; {figure} unchecked: {finding.unchecked}"
    else:
        relation = "over" if finding.over else "within"
        text += f", {relation} {_volts(finding.limit_v)}, {figure}"
    return f"{text}; {where(finding)}"


def _ratio(finding: _Finding) -> str:
    return "∞" if math.isinf(finding.ratio) else f"{finding.ratio:.3g}"


def as_taken(report: _Report, taken: listing.Taken) -> list[str]:
    """`report` as the target takes Ledare's estimate of the figure that
    held its diodes (`DiodeBiasReport.estimated`), `taken`, and what is
    wrong with what it takes: a diode whose junction's figure it gives its
    own figure for is held to that figure, as the action held it to the
    estimate's, by its forward bias beyond its tolerance (`beyond_v`), and
    the estimate's own figure is refused; a decline of an estimate that
    holds a diode is refused, as the rule needs a figure and no block
    declines it. Whether a decline or an override holds nothing in the
    block, MOSFET or diode, is the voltage test's to say, which counts both
    (`VoltagesReport.junction_diodes`), so that a block without a diode
    needs no entry of its own here."""
    problems: list[str] = []
    held: dict[str, int] = {}
    for found in report.estimated:
        held[found.estimate] = held.get(found.estimate, 0) + found.held
    for name, diodes in held.items():
        if diodes and name in taken.declined:
            problems.append(
                f"the target declines {name} on {report.pdk}, which holds "
                f"{diodes} diode{'' if diodes == 1 else 's'} to {report.rule}'s "
                "reverse bias, a rule that no block declines: give its own "
                "figure in estimate_overrides in its place, with why"
            )
    for finding in report.findings:
        if not finding.estimate:
            continue
        figure = taken.figures.get(finding.estimate, {}).get(finding.junction)
        if figure is None:
            continue
        if math.isclose(figure, finding.limit_v, rel_tol=1e-9):
            problems.append(
                f"the target gives {finding.estimate}'s own figure of "
                f"{finding.junction!r}, {_volts(figure)}, on {report.pdk}: a "
                "block overrides an estimate with a figure of its own, or takes it"
            )
        holds = holding.held(max(0.0, finding.volts), figure, finding.beyond_v)
        finding.limit_v, finding.ratio, finding.over = (
            holds.limit,
            holds.ratio,
            holds.over,
        )
    return list(dict.fromkeys(problems))


def rule_problems(report: _Report, known: Mapping[str, listing.Entry]) -> list[str]:
    """What fails `report` as its rule holds it, which no block accepts a
    shortfall of: each diode over its figure, and each entry that `known`
    lists for the check, which the BUILD file refuses too
    (ic/ledare/listing.bzl, `CHECKS`)."""
    problems = [
        f"the target lists {item} for {CHECK}, a rule whose shortfall "
        "no block accepts: remove it"
        for item in sorted(known)
    ]
    for finding in report.findings:
        if finding.over:
            problems.append(
                f"{finding.item} is forward-biased beyond its junction's figure, "
                f"at {_ratio(finding)} of it, against {report.rule}'s reverse "
                f"bias on {report.pdk}, a rule that no block accepts a shortfall "
                f"of: {describe(finding)}"
            )
    return problems


def judge(
    report: _Report,
    target: str,
    no_check: str,
    known: Mapping[str, listing.Entry],
    taken: listing.Taken,
) -> list[str]:
    """What fails `report`, which `target`'s action wrote, from the report
    alone: of a block without a diode, an opt-out (`no_check`, why its
    `unchecked` names the check) or an entry of `known`, the target's
    listed shortfalls of the check, each refused as nothing is at risk;
    else its opt-out must say what the spec declares, failing it whatever
    was measured (`pool_reading.opt_out_verdict`); what kept the check from
    measuring (`error`); what is wrong with what the target takes of
    Ledare's estimate (`as_taken`); and, as it takes it, each diode over
    its figure and each listed shortfall, which its rule accepts none of
    (`rule_problems`). It marks `report` as the target sees it: unchecked
    for the opt-out's reason, and each diode held to the block's own
    figure."""
    if not report.diodes and not report.unchecked and not report.error:
        problems = [
            f"the target lists {item} for {CHECK}, but {report.cell} has no "
            f"diode on {report.pdk}: remove it"
            for item in sorted(known)
        ]
        if no_check:
            problems.append(
                f"{target}'s unchecked names {CHECK} ({no_check!r}), but its "
                "circuit has no diode, which the check would hold: remove it "
                "from its BUILD.bazel"
            )
        return problems
    verdict = pool_reading.opt_out_verdict(
        report, CHECK, READS, target=target, no_check=no_check, listed=sorted(known)
    )
    if verdict is not None:
        return verdict
    if report.error:
        return [report.error]
    problems = as_taken(report, taken)
    return problems + rule_problems(report, known)


def summary(report: _Report) -> str:
    """What `report` says, for people: each diode's worst against its
    junction's figure, and every one over it."""
    head = f"Diode bias of {report.cell} on {report.pdk}"
    if report.unchecked:
        return f"{head}: unchecked: {report.unchecked}"
    if report.error:
        return f"{head}: not measured: {report.error}"
    lines = [
        f"{head}, held to {report.rule}, {report.source}: each diode's anode "
        "at most its "
        "junction's forward bias above its cathode, by the voltage check's "
        f"figures, {report.figures_source}"
    ]
    lines += [
        f"  {e.firmness[:1].upper()}{e.firmness[1:]} of the {e.phrase} "
        f"({e.estimate}) holds {e.figure}, as {e.missing}"
        for e in report.estimated
    ]
    if not report.diodes:
        lines.append("  No diode")
        return "\n".join(lines)
    read = " and ".join(
        f"{what} {', '.join(names)}"
        for what, names in (
            ("at the DC states", report.states),
            ("over the periods of the activities", report.activities),
        )
        if names
    )
    lines.append(f"  {read[:1].upper()}{read[1:]}, at {report.conditions}:")
    lines += [f"    {describe(finding)}" for finding in report.findings]
    over = [f for f in report.findings if f.over]
    lines.append(f"  {len(over)} diode{'' if len(over) == 1 else 's'} forward-biased")
    lines += [f"    {describe(finding)}" for finding in over]
    return "\n".join(lines)
