"""The voltage test's verdict on its check's report, from the report alone
(`judge`): its target's opt-out, which must say what the spec declares
(pool_reading.py's `opt_out_verdict`, as the other checks that read the
electromigration check's pool hold theirs); what kept the check from
measuring (`error`); and, strict both ways, an item over its figure, at the
DC states and over the activities' periods alike, that no entry of a node
that covers it (`coverage`) for the cause that puts it there, "fn:
overshoot", accepts in the target's `known_violations` for the check, or,
where no node puts it there, no entry of its item, "M3: V_GS" or "core:
supply" (ic/ledare/listing.py), and an entry that covers nothing, no longer
falls short or names nothing that the check holds to a figure
(`known_problems`); the report for people, its items over their figures by
the nodes that cover them (`summary`); and what the target would list to
accept what it doesn't, ready to paste (`to_list`). Apart from the
action's program, voltages_main.py, so that an edit of how the test judges
reruns no action (decisions/verification.md, "No action's program contains
a test's judging code")."""

from __future__ import annotations

import math
from collections.abc import Mapping, Sequence
from dataclasses import dataclass

from ic.ledare import listing
from ic.ledare.layout.signoff import holding, pool_reading, voltages_report_pb2
from ic.ledare.layout.signoff.holding import VOLTS, tolerance
from ic.ledare.pdk import pdk_pb2
from ic.ledare.sim.simulator import STATIC_RELTOL, TRANSIENT_RELTOL, VNTOL

# The key that names the check in `known_violations` and `unchecked`
# (ic/ledare/listing.bzl, `CHECKS`), the hazard's field of `Signoff`.
CHECK = "voltages"

# What the check reads at the DC states and the activities that the spec
# declares, as its opt-out's problem says.
READS = "its devices' terminals' voltages"

# What a kind of figures is, for people, as the test and the sign-off table
# (table.py) say it.
KINDS = {
    pdk_pb2.VoltageFigures.RELIABILITY: "limits for a device's life",
    pdk_pb2.VoltageFigures.MODEL_VALIDITY: (
        "model validity, not limits for a device's life"
    ),
}


def _volts(volts: float) -> str:
    return f"{volts:.4g} V"


def _value(finding: voltages_report_pb2.VoltageFinding) -> str:
    """An item's worst value against its figure, for people."""
    text = f"{finding.item}, {_volts(finding.volts)}"
    if finding.unchecked:
        return text + f", unchecked: {finding.unchecked}"
    text += f", {finding.ratio:.3g} of {_volts(finding.limit_v)}"
    if finding.bound:
        text += f" (its {', '.join(finding.bound)})"
    return text


def _where(finding: voltages_report_pb2.VoltageFinding) -> str:
    """Where an item is worst, for people: the DC state or the activity at
    its condition and, in an activity, how far into its period; "" for a
    class's supply."""
    text = f"{finding.state} at {finding.condition}" if finding.state else ""
    if finding.HasField("time_s"):
        text += f", {finding.time_s * 1e9:.4g} ns into its period"
    return text


def describe(finding: voltages_report_pb2.VoltageFinding) -> str:
    """An item's worst value against its figure, and where, for people."""
    where = _where(finding)
    return _value(finding) + (f"; {where}" if where else "")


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


# A node's entry in `known_violations` bounds what one cause puts over the
# figures at it, "fn: overshoot", "fn: forward bias" (decided by the user on
# 2026-10-30): a junction's forward bias, a PMOS's drain or source above its
# well, or any other quantity, a node kicked past a rail, as
# ic/blocks/voltages.bzl gives their reasons.
CAUSES = ("forward bias", "overshoot")


def figure_of(finding: voltages_report_pb2.VoltageFinding) -> str:
    """The key of the figure that holds `finding` within its estimate, as an
    override names it: its class and polarity, "core: pmos", or a passive's
    class, "poly_high"."""
    if finding.kind in ("nmos", "pmos"):
        return f"{finding.device_class}: {finding.kind}"
    return finding.device_class


def declined(firmness: str, why: str) -> str:
    """What a finding whose estimate the target declines says of it, in the
    words of how far to trust the estimate, as its report gives them:
    "Ledare's rough estimate declined, as its BUILD.bazel lists: ..."."""
    return f"{firmness[:1].upper()}{firmness[1:]} declined, as its BUILD.bazel lists: {why}"


def as_taken(
    report: voltages_report_pb2.VoltagesReport, taken: listing.Taken
) -> list[str]:
    """`report` as the target takes Ledare's estimates that held its devices
    (`VoltagesReport.estimated`), `taken`, and what is wrong with what it
    takes: an item whose estimate it declines is unchecked, with its
    reason; one whose estimate's figure it gives its own figure for is held
    to that figure, as the action held it to the estimate's, by its value
    beyond its tolerance (`beyond_v`); and a decline or an override is
    refused where the check held nothing to the estimate, where it gives
    the estimate's own figure, or a figure that held no item."""
    held: dict[str, int] = {}
    firmness: dict[str, str] = {}
    for found in report.estimated:
        held[found.estimate] = held.get(found.estimate, 0) + found.held
        firmness[found.estimate] = found.firmness
    problems = listing.stale(taken, held, CHECK, report.pdk)
    figures = {(e.estimate, e.figure) for e in report.estimated if e.held}
    for name, given in sorted(taken.figures.items()):
        for figure in sorted(given):
            if name in held and (name, figure) not in figures:
                problems.append(
                    f"the target gives its own figure of {name}'s {figure!r} on "
                    f"{report.pdk}, which held no item: remove it"
                )
    for finding in [*report.terminals, *report.transients]:
        if not finding.estimate:
            continue
        if finding.estimate in taken.declined:
            finding.unchecked = declined(
                firmness.get(finding.estimate, "Ledare's estimate"),
                taken.declined[finding.estimate],
            )
            finding.limit_v = finding.ratio = 0.0
            finding.over = False
            continue
        figure = taken.figures.get(finding.estimate, {}).get(figure_of(finding))
        if figure is None:
            continue
        if math.isclose(figure, finding.limit_v, rel_tol=1e-9):
            problems.append(
                f"the target gives {finding.estimate}'s own figure of "
                f"{figure_of(finding)!r}, {_volts(figure)}, on {report.pdk}: a "
                "block overrides an estimate with a figure of its own, or takes it"
            )
        holds = holding.held(finding.volts, figure, finding.beyond_v)
        finding.limit_v, finding.ratio, finding.over = (
            holds.limit,
            holds.ratio,
            holds.over,
        )
    return list(dict.fromkeys(problems))


def cause(finding: voltages_report_pb2.VoltageFinding) -> str:
    """What puts `finding` over its figure, of `CAUSES`, by its quantity."""
    return "forward bias" if finding.quantity.startswith("forward") else "overshoot"


def node_entry(listed: str) -> tuple[str, str] | None:
    """The node and the cause that an entry of `known_violations` for the
    check names, "fn: overshoot", or None for an item, "M3: V_GS", "core:
    supply"."""
    node, separator, what = listed.rpartition(": ")
    return (node, what) if separator and what in CAUSES else None


def _within(cause_of: voltages_report_pb2.VoltageCause, reltol: float) -> float:
    """How far beyond a node's excursion its exact value may be: its reltol
    of its voltage and vntol, at the analysis that gave it
    (`holding.tolerance`)."""
    return tolerance(reltol, VOLTS, cause_of.volts)


def _reltol(finding: voltages_report_pb2.VoltageFinding) -> float:
    """The reltol of the analysis that gave `finding`: the transient's over a
    period, the `Op`'s at a DC state or the supply."""
    return TRANSIENT_RELTOL if finding.HasField("time_s") else STATIC_RELTOL


def coverage(
    report: voltages_report_pb2.VoltagesReport,
) -> dict[str, list[voltages_report_pb2.VoltageCause]]:
    """The nodes that cover each item, by item, each node's furthest cause,
    by name: of the causes of every finding of the item, at a DC state or
    over a period, whose value is as bad as the item's worst within both's
    tolerances (each bounded as `margin` bounds it, at its analysis's
    reltol), each whose excursion beyond its rail is as far as the
    furthest's, within both's tolerances; none where no such finding has a
    cause. So what the solver's noise puts a little further, a reading or a
    finding, chooses none of them."""
    by_item: dict[str, list[voltages_report_pb2.VoltageFinding]] = {}
    for finding in [*report.terminals, *report.transients]:
        if not finding.unchecked:
            by_item.setdefault(finding.item, []).append(finding)
    found: dict[str, list[voltages_report_pb2.VoltageCause]] = {}
    for item, findings in by_item.items():

        def bound(finding: voltages_report_pb2.VoltageFinding) -> float:
            return _reltol(finding) * (finding.volts + 2 * report.supply_v) + (
                2 * VNTOL
            )

        worst = max(findings, key=lambda f: f.volts)
        causes = [
            (cause_of, _reltol(f))
            for f in findings
            if f.volts + bound(f) >= worst.volts - bound(worst)
            for cause_of in f.causes
        ]
        if not causes:
            found[item] = []
            continue
        far, far_reltol = max(causes, key=lambda c: c[0].beyond_v)
        floor = far.beyond_v - _within(far, far_reltol)
        best: dict[str, voltages_report_pb2.VoltageCause] = {}
        for cause_of, reltol in causes:
            if cause_of.beyond_v + _within(cause_of, reltol) < floor:
                continue
            first = best.get(cause_of.node)
            if first is None or cause_of.beyond_v > first.beyond_v:
                best[cause_of.node] = cause_of
        found[item] = [best[node] for node in sorted(best)]
    return found


def _nodes(
    covers: Mapping[str, Sequence[voltages_report_pb2.VoltageCause]], item: str
) -> list[str]:
    """The nodes that cover `item`, by name."""
    return [cause_of.node for cause_of in covers.get(item, [])]


def _accepting(
    finding: voltages_report_pb2.VoltageFinding,
    nodes: Sequence[str],
    known: Mapping[str, listing.Entry],
) -> str | None:
    """What of `known` accepts `finding`, an item over its figure that
    `nodes` cover: the first by name of the listed entries of those nodes for
    its cause (`cause`) whose `at_most` its ratio is within; where no node
    puts it there, its item's entry, if the ratio is within it; else None."""
    names = [f"{node}: {cause(finding)}" for node in nodes] or [finding.item]
    for name in names:
        entry = known.get(name)
        if entry is not None and finding.ratio <= (entry.at_most or 0.0):
            return name
    return None


def _mark(
    report: voltages_report_pb2.VoltagesReport,
    item: str,
    by: str,
    entry: listing.Entry,
) -> None:
    """Marks every finding of `item` in `report` with `entry`, which `by`,
    a node or the item, names, at a DC state and over a period alike."""
    for marked in [*report.supplies, *report.terminals, *report.transients]:
        if marked.item == item:
            marked.known = entry.why
            marked.at_most = entry.at_most or 0.0
            marked.known_by = by


def known_problems(
    report: voltages_report_pb2.VoltagesReport,
    known: Mapping[str, listing.Entry],
) -> list[str]:
    """What fails `report` by what `known` lists, each item held by its worst
    at a DC state or over a period (`judged`), strict both ways:
    - an item over its figure is accepted by the entry of a node that covers
      it (`coverage`) for the cause that puts it there (`cause`), "fn:
      overshoot", whose `at_most` its ratio is within, or, where no node puts
      it there, by its item's entry; it fails where no such entry is listed,
      or it is beyond the `at_most` of each that is;
    - a node's entry fails where the node covers no item over its figure of
      its cause;
    - an item's entry fails where the item is within its figure, has no
      figure, isn't measured, or has a node, whose entry is then what is
      listed.
    Marks every finding of an item that an entry accepts, or that its own
    entry or an entry of a node that covers it names, with that entry."""
    problems: list[str] = []
    found = {f.item: f for f in judged(report)}
    over = {item: f for item, f in found.items() if f.over}
    covers = coverage(report)
    nodes = {item: _nodes(covers, item) for item in over}
    for listed, entry in sorted(known.items()):
        named = node_entry(listed)
        if named is not None:
            node, what = named
            if not any(
                node in nodes[item] and cause(f) == what for item, f in over.items()
            ):
                problems.append(
                    f"known_violations lists {listed}, but {node} puts no item "
                    f"over its figure by {what} in {report.cell} on "
                    f"{report.pdk}: remove it from the list"
                )
            continue
        finding = found.get(listed)
        if finding is None:
            problems.append(
                f"known_violations lists {listed}, which the voltage check "
                f"doesn't measure in {report.cell} on {report.pdk}"
            )
            continue
        _mark(report, listed, listed, entry)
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
        elif nodes[listed]:
            problems.append(
                f"known_violations lists {listed}, which {_or(nodes[listed])} "
                "puts over its figure: list the node and its cause, "
                f"{nodes[listed][0]}: {cause(finding)}, not the item"
            )
        elif entry.at_most is None or finding.ratio > entry.at_most:
            problems.append(
                f"{listed} is {finding.ratio:.4g} of its figure, more than the "
                f"{entry.at_most or 0:g} that known_violations accepts: "
                f"{describe(finding)}"
            )
    for item, finding in over.items():
        accepting = _accepting(finding, nodes[item], known)
        entries = [
            name
            for name in (f"{node}: {cause(finding)}" for node in nodes[item])
            if name in known
        ]
        if accepting is not None:
            _mark(report, item, accepting, known[accepting])
        elif entries:
            _mark(report, item, entries[0], known[entries[0]])
            most = max(known[name].at_most or 0.0 for name in entries)
            problems.append(
                f"{item} is {finding.ratio:.4g} of its figure, more than the "
                f"{most:g} that known_violations accepts of {_or(entries)}: "
                f"{describe(finding)}"
            )
        elif nodes[item]:
            problems.append(
                f"{item} is over its figure, which {_or(nodes[item])} puts there "
                f"by {cause(finding)}, which known_violations doesn't list on "
                f"{report.pdk}: {describe(finding)}"
            )
        elif item not in known:
            problems.append(
                f"{item} is over its figure, which no node puts there and "
                f"known_violations doesn't list on {report.pdk}: "
                f"{describe(finding)}"
            )
    return problems


def _or(nodes: Sequence[str]) -> str:
    """Nodes for people: "fn", "fn or fp"."""
    return " or ".join(nodes)


def judge(
    report: voltages_report_pb2.VoltagesReport,
    target: str,
    no_check: str,
    known: Mapping[str, listing.Entry],
) -> list[str]:
    """What fails `report`, which `target`'s action wrote, from the report
    alone: its target's opt-out (`no_check`, why its `unchecked` names the
    check) must say what the spec declares, failing it whatever was
    measured, and a listed item is stale where the check measures nothing
    (`pool_reading.opt_out_verdict`); what kept the check from measuring
    (`error`); and a shortfall must be what `known` lists, the target's
    entries of `known_violations` for the check (`known_problems`). It marks
    `report` as the target sees it: unchecked for the opt-out's reason, and
    each listed item with its entry."""
    verdict = pool_reading.opt_out_verdict(
        report, CHECK, READS, target=target, no_check=no_check, listed=sorted(known)
    )
    if verdict is not None:
        return verdict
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


def _plural(count: int, noun: str) -> str:
    return f"{count} {noun}{'' if count == 1 else 's'}"


def _by_node(
    findings: Sequence[voltages_report_pb2.VoltageFinding],
    covers: Mapping[str, Sequence[voltages_report_pb2.VoltageCause]],
) -> list[str]:
    """How many of `findings` are over their figures, and from how many
    nodes, and each, by the nodes that cover it (`covers`, `coverage`'s),
    "outn or outp" where several do, then by where and when it is worst,
    each group, place and item worst first, with each covering node's
    voltage, the finding's own where the node is among its causes, else
    where it covers the item, and what the target lists of it, the entry
    where several nodes cover it, a why that a group's items share once;
    the items that no node puts there, as the supplies span them, a
    class's supply among them, last."""
    over = sorted(
        (f for f in findings if f.over), key=lambda f: (-f.ratio, -f.volts, f.item)
    )
    groups: dict[
        tuple[str, ...],
        dict[tuple[str, str, float | None], list[voltages_report_pb2.VoltageFinding]],
    ] = {}
    for finding in over:
        place = (
            finding.state,
            finding.condition,
            finding.time_s if finding.HasField("time_s") else None,
        )
        groups.setdefault(tuple(_nodes(covers, finding.item)), {}).setdefault(
            place, []
        ).append(finding)
    nodes = {node for group in groups for node in group}
    lines = [
        f"  {_plural(len(over), 'item')} over their figures"
        + (f", from {_plural(len(nodes), 'node')}" if nodes else "")
    ]
    for group in [*(g for g in groups if g), *([()] if () in groups else [])]:
        places = groups[group]
        whys = {f.known for found in places.values() for f in found}
        count = sum(len(found) for found in places.values())
        shared = next(iter(whys)) if len(whys) == 1 and count > 1 else ""
        lines.append(
            f"    {_or(group)}, {_plural(count, 'item')}:"
            if group
            else f"    no node beyond the supplies, {_plural(count, 'item')}:"
        )
        if shared:
            lines.append(f"      each known: {shared}")
        for found in places.values():
            where = _where(found[0]) or "at the use's highest supply"
            lines.append(f"      {where}:")
            for finding in found:
                own = {cause_of.node: cause_of for cause_of in finding.causes}
                at = "".join(
                    f", {c.node} at {_volts(own.get(c.node, c).volts)}"
                    for c in covers.get(finding.item, [])
                )
                known = ""
                if finding.known:
                    by = finding.known_by
                    named = len(group) > 1 and by != finding.item
                    known = f"; known, at most {finding.at_most:g}" + (
                        f" by {by}" if named else ""
                    )
                    if not shared:
                        known += f": {finding.known}"
                lines.append(f"        {_value(finding)}{at}{known}")
    return lines


def summary(report: voltages_report_pb2.VoltagesReport) -> str:
    """What `report` says, for people: the use's highest supply against
    each class, each quantity's worst at the DC states and over the
    activities' periods, every item over its figure, by the nodes that cover
    it and where it is worst, worst first (`_by_node`), and what the check
    left out."""
    head = f"Voltages of {report.cell} on {report.pdk}"
    if report.unchecked:
        return f"{head}: unchecked: {report.unchecked}"
    if report.error:
        return f"{head}: not measured: {report.error}"
    states = ", ".join(report.states) or "none, as its spec declares none"
    covers = coverage(report)
    lines = [
        f"{head}, held to {report.source} ({KINDS.get(report.kind, 'figures')})",
        f"  At the use's highest supply, {_volts(report.supply_v)}, each class:",
        *(f"    {describe(finding)}" for finding in report.supplies),
        f"  At the DC states, {states}"
        + (f", at {report.conditions}" if report.states else "")
        + (", the worst of each quantity:" if report.terminals else ""),
        *(f"    {describe(finding)}" for finding in _worst(report.terminals)),
        *_by_node([*report.supplies, *report.terminals], covers),
    ]
    if report.activities:
        lines += [
            f"  Over the periods of the activities {', '.join(report.activities)}, "
            f"at {report.conditions}, the worst of each quantity:",
            *(f"    {describe(finding)}" for finding in _worst(report.transients)),
            *_by_node(list(report.transients), covers),
        ]
    return "\n".join(lines)


# How many of an item's tolerances its `at_most` stands above the ratio that
# it accepts, at least, before it is rounded up to a hundredth: two, as two
# solutions of an analysis, the one that the entry lists and a later one,
# may each sit a tolerance from the exact value, on either side, so that
# what convergence moves a ratio by fails no test, and a change of the block
# or of its bench that moves it further does (decisions/verification.md, "A
# switching block lists each node that its activities kick past a rail,
# ...").
TOLERANCES = 2


def margin(
    finding: voltages_report_pb2.VoltageFinding, supply_v: float, reltol: float
) -> float:
    """How far `finding`'s `at_most` stands above its ratio, at least:
    `TOLERANCES` times its tolerance (holding.py's `tolerance`) as a fraction
    of its figure, at `reltol`, the analysis's that gave it, bounded from
    the value: reltol × (value + 2 × supply) + 2 vntol, at the use's highest
    supply, `supply_v`, which is the tolerance
    exactly where the node nearer ground stands at the supply, as a PMOS's
    well at vdd under its drain or source kicked above it, and above it where
    the nodes straddle ground, or the one nearer ground is within a supply of
    it, as a node kicked past a rail from one at a rail."""
    bound = reltol * (finding.volts + 2 * supply_v) + 2 * VNTOL
    return TOLERANCES * bound / finding.limit_v


def at_most(ratio: float, margin_of: float) -> float:
    """The `at_most` that accepts `ratio`, a finding's ratio to its figure,
    `margin_of` above it (`margin`), rounded up to a hundredth, as the blocks
    list the nodes that put their items over their figures."""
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


def cover(
    report: voltages_report_pb2.VoltagesReport,
) -> dict[str, list[str]]:
    """A small set of node entries that covers every item over its figure
    with a finite ratio that a node puts there (`coverage`), each a node and
    a cause, by node, then cause: for each cause apart, chosen
    deterministically, the node that covers the most of its items that none
    chosen covers yet, the first by name of those that cover as many, until
    each is covered. The test accepts any entries that cover them."""
    covers = coverage(report)
    by_cause: dict[str, dict[str, list[str]]] = {}
    for finding in judged(report):
        nodes = _nodes(covers, finding.item)
        if finding.over and math.isfinite(finding.ratio) and nodes:
            by_cause.setdefault(cause(finding), {})[finding.item] = nodes
    chosen: dict[str, list[str]] = {}
    for what, items in sorted(by_cause.items()):
        left = set(items)
        while left:
            counts: dict[str, int] = {}
            for item in left:
                for node in items[item]:
                    counts[node] = counts.get(node, 0) + 1
            node = min(counts, key=lambda n: (-counts[n], n))
            chosen.setdefault(node, []).append(what)
            left = {item for item in left if node not in items[item]}
    return {node: sorted(chosen[node]) for node in sorted(chosen)}


@dataclass(frozen=True)
class Entry:
    """One suggested listing key and the findings it covers. A node's
    entry has its `node` and `cause`; otherwise `key` names the item,
    including an infinite ratio that no listing can accept."""

    key: str
    findings: tuple[voltages_report_pb2.VoltageFinding, ...]
    node: str = ""
    cause: str = ""


def entries(report: voltages_report_pb2.VoltagesReport) -> list[Entry]:
    """The entries needed for the report's shortfalls: a small cover by
    node and cause (`cover`), then individual items that no node covers or
    whose ratio is infinite. The latter still count as shortfalls, even
    though no listing accepts them. Both the pasteable listing and a
    sweep's count use this selection."""
    covers = coverage(report)
    over = [finding for finding in judged(report) if finding.over]
    finite = [finding for finding in over if math.isfinite(finding.ratio)]
    found = [
        Entry(
            f"{node}: {what}",
            tuple(
                finding
                for finding in finite
                if cause(finding) == what and node in _nodes(covers, finding.item)
            ),
            node,
            what,
        )
        for node, causes in cover(report).items()
        for what in causes
    ]
    found.extend(
        Entry(finding.item, (finding,))
        for finding in sorted(over, key=lambda finding: finding.item)
        if not math.isfinite(finding.ratio) or not _nodes(covers, finding.item)
    )
    return found


def to_list(
    report: voltages_report_pb2.VoltagesReport,
    known: Mapping[str, listing.Entry],
) -> str:
    """What the target would list for the check on the report's PDK to
    accept every item over its figure, where `known` doesn't, ready to
    paste: under a header that names the PDK and the check, a line a node of
    `cover`, in the form of a block's constant of its excursions
    (`_EXCURSIONS`, ic/blocks/voltages.bzl), sorted by node as buildifier
    sorts a dict, each with an `at_most` for each of its causes, the largest
    `entry_at_most` of the items over their figures of that cause that it
    covers, from which voltages.bzl makes an entry each, "fn: overshoot",
    with its cause's reason, a listed entry's why quoted beside it; then
    each item that no node puts there, with its `at_most`, for
    `known_violations` with its why, which is the author's to give; "" where
    `known` accepts every item. An item infinitely over its figure, which no
    entry accepts, is left out, and a line says so."""
    covers = coverage(report)
    over = [f for f in judged(report) if f.over]
    if all(_accepting(f, _nodes(covers, f.item), known) is not None for f in over):
        return ""
    lines = [
        f"For voltages on {report.pdk}, the {report.pdk} entries of the block's "
        "constant of excursions would be, a node each, with a bound for each "
        "cause:"
    ]
    suggested = entries(report)
    nodes: dict[str, list[Entry]] = {}
    for entry in suggested:
        if entry.node:
            nodes.setdefault(entry.node, []).append(entry)
    for node, found in nodes.items():
        bounds = []
        listed = []
        for entry in found:
            at_most = max(entry_at_most(report, f.item) for f in entry.findings)
            bounds.append(f'"{entry.cause}": {at_most:g}')
            if entry.key in known:
                listed.append(f'{entry.cause}: "{known[entry.key].why}"')
        entry = f'    "{node}": {{{", ".join(bounds)}}},'
        if listed:
            entry += f"  # listed: {'; '.join(listed)}"
        lines.append(entry)
    for entry in suggested:
        if entry.node:
            continue
        (finding,) = entry.findings
        if not math.isfinite(finding.ratio):
            lines.append(
                f"    # {finding.item} is infinitely over its figure, which no "
                "entry accepts"
            )
        else:
            lines.append(
                f"    # {finding.item}, which no node puts over its figure, at most "
                f"{entry_at_most(report, finding.item):g}: list the item in "
                "known_violations, with its why"
            )
    return "\n".join(lines)
