"""The voltage test's verdict on its check's report, from the report alone
(`judge`): its target's opt-out, which must say what the spec declares
(`opt_out_problem`); what kept the check from measuring (`error`); and an
item over its figure that the target's `known_violations` doesn't list for
the check, or more over it than the entry accepts, and an entry that no
longer falls short or names nothing that the check holds to a figure
(`known_problems`), each item as `known_violations` names it, "M3: V_GS" or
"core: supply" (ic/ledare/listing.py), at the DC states and over the
activities' periods alike; the report for people (`summary`); and what the
target would list to accept what it doesn't, ready to paste (`to_list`).
Apart from the action's program, voltages_main.py, so that an edit of how
the test judges reruns no action (decisions/verification.md, "No action's
program contains a test's judging code")."""

from __future__ import annotations

import math
from collections.abc import Mapping, Sequence

from ic.ledare import listing
from ic.ledare.layout.signoff import voltages_report_pb2
from ic.ledare.pdk import pdk_pb2
from ic.ledare.sim.simulator import STATIC_RELTOL, TRANSIENT_RELTOL, VNTOL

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
    if finding.HasField("time_s"):
        text += f", {finding.time_s * 1e9:.4g} ns into its period"
    return text


def judged(
    report: voltages_report_pb2.VoltagesReport,
) -> list[voltages_report_pb2.VoltageFinding]:
    """What the test holds to what the target lists, an item by its worst,
    the first of the use's supply, the DC states and the activities, where
    it is over its figure, or as bad."""
    found: dict[str, voltages_report_pb2.VoltageFinding] = {}
    for finding in [*report.supplies, *report.terminals, *report.transients]:
        first = found.get(finding.item)
        if first is None or (finding.over, finding.ratio) > (first.over, first.ratio):
            found[finding.item] = finding
    return list(found.values())


def known_problems(
    report: voltages_report_pb2.VoltagesReport,
    known: Mapping[str, listing.Entry],
) -> list[str]:
    """What fails `report` by what `known` lists, by item, held by its worst
    at a DC state or over a period (`judged`): an item over its figure that
    it doesn't list, or more over it than the entry accepts; and an entry of
    an item that is within its figure, that the check holds to none, or
    that the report doesn't have. Marks every finding of a listed item in
    `report` with its entry, at a DC state and over a period alike."""
    problems: list[str] = []
    found = {f.item: f for f in judged(report)}
    for listed, entry in sorted(known.items()):
        for marked in [*report.supplies, *report.terminals, *report.transients]:
            if marked.item == listed:
                marked.known = entry.why
                marked.at_most = entry.at_most or 0.0
        finding = found.get(listed)
        if finding is None:
            problems.append(
                f"known_violations lists {listed}, which the voltage check "
                f"doesn't measure in {report.cell} on {report.pdk}"
            )
            continue
        if finding.unchecked:
            problems.append(
                f"known_violations lists {listed}, which no figure holds: "
                f"{finding.unchecked}"
            )
        elif not finding.over:
            problems.append(
                f"known_violations lists {listed}, which is "
                f"{finding.ratio:.4g} of its figure: remove it from the list"
            )
        elif entry.at_most is None or finding.ratio > entry.at_most:
            problems.append(
                f"{listed} is {finding.ratio:.4g} of its figure, more than the "
                f"{entry.at_most or 0:g} that known_violations accepts: "
                f"{describe(finding)}"
            )
    for finding in found.values():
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


def _worst(
    findings: Sequence[voltages_report_pb2.VoltageFinding],
) -> list[voltages_report_pb2.VoltageFinding]:
    """Each quantity's worst of `findings`, by ratio, then volts."""
    worst: dict[str, voltages_report_pb2.VoltageFinding] = {}
    for finding in findings:
        best = worst.get(finding.quantity)
        if best is None or (finding.ratio, finding.volts) > (best.ratio, best.volts):
            worst[finding.quantity] = finding
    return list(worst.values())


def _over(findings: Sequence[voltages_report_pb2.VoltageFinding]) -> list[str]:
    """How many of `findings` are over their figures, and each, worst first,
    with what the target lists of it."""
    over = sorted(
        (f for f in findings if f.over), key=lambda f: (-f.ratio, -f.volts, f.item)
    )
    lines = [f"  {len(over)} item{'' if len(over) == 1 else 's'} over their figures"]
    for finding in over:
        known = (
            f"; known, at most {finding.at_most:g}: {finding.known}"
            if finding.known
            else ""
        )
        lines.append(f"    {describe(finding)}{known}")
    return lines


def summary(report: voltages_report_pb2.VoltagesReport) -> str:
    """What `report` says, for people: the use's highest supply against
    each class, each quantity's worst at the DC states and over the
    activities' periods, every item over its figure, worst first, and what
    the check left out."""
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
        *(f"    {describe(finding)}" for finding in _worst(report.terminals)),
        *_over([*report.supplies, *report.terminals]),
    ]
    if report.activities:
        lines += [
            f"  Over the periods of the activities {', '.join(report.activities)}, "
            f"at {report.conditions}, the worst of each quantity:",
            *(f"    {describe(finding)}" for finding in _worst(report.transients)),
            *_over(list(report.transients)),
        ]
    return "\n".join(lines)


# How many of an item's tolerances its `at_most` stands above the ratio that
# it accepts, at least, before it is rounded up to a hundredth: two, as two
# solutions of an analysis, the one that the entry lists and a later one,
# may each sit a tolerance from the exact value, on either side, so that
# what convergence moves a ratio by fails no test, and a change of the block
# or of its bench that moves it further does (decisions/verification.md, "A
# switching block lists each excursion of its activities, ...").
TOLERANCES = 2


def margin(
    finding: voltages_report_pb2.VoltageFinding, supply_v: float, reltol: float
) -> float:
    """How far `finding`'s `at_most` stands above its ratio, at least:
    `TOLERANCES` times its tolerance (voltages.py's `tolerance`) as a fraction
    of its figure, at `reltol`, the analysis's that gave it. The report keeps
    the value, not the two nodes' voltages whose difference it is, so the
    tolerance is bounded from what it keeps: reltol × (value + 2 × supply) +
    2 vntol, at the use's highest supply, `supply_v`, which is the tolerance
    exactly where the node nearer ground stands at the supply, as a PMOS's
    well at vdd under its drain or source kicked above it, and above it where
    the nodes straddle ground, or the one nearer ground is within a supply of
    it, as a node kicked past a rail from one at a rail."""
    bound = reltol * (finding.volts + 2 * supply_v) + 2 * VNTOL
    return TOLERANCES * bound / finding.limit_v


def at_most(ratio: float, margin_of: float) -> float:
    """The `at_most` that accepts `ratio`, a finding's ratio to its figure,
    `margin_of` above it (`margin`), rounded up to a hundredth, as the blocks
    list their excursions."""
    return math.ceil(round((ratio + margin_of) * 100, 6)) / 100


def entry_at_most(report: voltages_report_pb2.VoltagesReport, item: str) -> float:
    """The `at_most` that accepts `item` of `report` wherever it is measured:
    the largest of `at_most` over its findings with a figure and a finite
    ratio, each at its own `margin`, at its analysis's reltol, the
    transient's over a period and the `Op`'s at a DC state or the supply, so
    that an item worst at a DC state, whose activity's period reaches nearly
    as far, stands its transient's margin above that too."""
    periods = [f for f in report.transients if f.item == item]
    held = [f for f in [*report.supplies, *report.terminals] if f.item == item]
    return max(
        at_most(f.ratio, margin(f, report.supply_v, reltol))
        for findings, reltol in ((held, STATIC_RELTOL), (periods, TRANSIENT_RELTOL))
        for f in findings
        if not f.unchecked and f.limit_v > 0 and math.isfinite(f.ratio)
    )


def to_list(
    report: voltages_report_pb2.VoltagesReport,
    known: Mapping[str, listing.Entry],
) -> str:
    """What the target would list for the check on the report's PDK to
    accept every item over its figure, where `known` doesn't list one or
    accepts less of it, ready to paste: under a header that names the PDK
    and the check, one line an item, in the form of a block's constant of
    its excursions (`_EXCURSIONS`, ic/blocks/voltages.bzl), each with its
    `at_most` (`entry_at_most`), a listed entry's tightened or loosened to
    it and its why quoted beside
    it, sorted by item as buildifier sorts a dict; "" where `known` accepts
    every item. An item infinitely over its figure, which no entry accepts,
    is left out, and a line says so. Each new item's why is the author's to
    give."""
    found = [f for f in judged(report) if f.over]
    if all(
        f.item in known and (known[f.item].at_most or 0.0) >= f.ratio for f in found
    ):
        return ""
    lines = [
        f"For voltages on {report.pdk}, the {report.pdk} entries of the block's "
        "constant of excursions would be:"
    ]
    for finding in sorted(found, key=lambda f: f.item):
        if not math.isfinite(finding.ratio):
            lines.append(
                f"    # {finding.item} is infinitely over its figure, which no "
                "entry accepts"
            )
            continue
        entry = f'    "{finding.item}": {entry_at_most(report, finding.item):g},'
        if finding.item in known:
            entry += f'  # listed: "{known[finding.item].why}"'
        lines.append(entry)
    return "\n".join(lines)
