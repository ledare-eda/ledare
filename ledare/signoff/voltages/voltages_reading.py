"""The voltage test's verdict on its check's report, from the report alone
(`judge`): its target's opt-out, the electromigration check's, which it
follows, which must say what the spec declares where the block has what the
check holds (signoff/pool_reading.py's `opt_out_verdict`, as the other
checks that read the electromigration check's pool hold it); what kept the
check from measuring (`error`); the target's own figures for its devices'
transients by class, in place of the figures that hold them at DC, each a
peak and a duty cycle, which an item over its DC figure over a period meets
or doesn't, and which is refused where it holds nothing, in a copy of the
report that keeps what the action measured (`hold`);
and, strict both ways, an item over its figure, at the DC states and over
the activities' periods alike, that no entry of a node that covers it
(`coverage`) for the cause that puts it there, "fn: overshoot", accepts in
the target's `known_violations` for the check, or, where no node puts it
there, no entry of its item, "M3: V_GS" or "core: supply"
(ledare/listing.py), and an entry that covers nothing, no longer falls short
or names nothing that the check holds to a figure (`known_problems`); the
report for people, its items over their figures by the nodes that cover them
(`summary`); and what the target would list to accept what it doesn't, ready
to paste (`to_list`). Apart from the action's program, voltages_report.rs, so
that an edit of how the test judges reruns no action
(decisions/verification.md, "No action's program contains a test's judging
code")."""

from __future__ import annotations

import math
from collections.abc import Mapping, Sequence
from dataclasses import dataclass

from ledare import listing
from ledare.pdk import pdk_pb2
from ledare.signoff import holding, pool_reading
from ledare.signoff.holding import VOLTS, tolerance
from ledare.signoff.voltages import voltages_report_pb2
from ledare.sim.tolerances import STATIC_RELTOL, TRANSIENT_RELTOL, VNTOL

# The key that names the check in `known_violations` and `unchecked`
# (ledare/listing.bzl, `CHECKS`), the hazard's field of `Signoff`.
CHECK = "voltages"

# What the check reads at the DC states and the activities that the spec
# declares, as its opt-out's problem says.
READS = "its devices' terminals' voltages"

# What the check holds, as its failures name it: a block without one has
# nothing at risk, and its test needs no opt-out
# (signoff/pool_reading.py's `opt_out_problem`).
SUBJECT = "device"

# What a kind of figures is, for people, as the test and the sign-off table
# (signoff/table.py) say it.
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


def percent(fraction: float) -> str:
    """A fraction of a period, for people, to two significant figures:
    "2.7 %", "0.41 %", "29 %"."""
    value = fraction * 100
    return f"{value:.0f} %" if value >= 9.95 else f"{value:.2g} %"


# The units of a time past, smallest first, with their seconds.
_TIMES = (("ps", 1e-12), ("ns", 1e-9), ("µs", 1e-6), ("ms", 1e-3), ("s", 1.0))


def duration(seconds: float) -> str:
    """A time, for people, to three significant figures, in the smallest of
    `_TIMES` in which it reads below 1000 once rounded: "382 ps", "1 ns",
    "13.5 ns"."""
    for unit, scale in _TIMES:
        text = f"{seconds / scale:.3g}"
        if abs(float(text)) < 1000:
            return f"{text} {unit}"
    return f"{seconds:.3g} s"


def _past(finding: voltages_report_pb2.VoltageFinding) -> str:
    """How long a finding over its figure over a period stays past it, and
    where, for people; "" of one that has no time past it."""
    if not finding.HasField("past"):
        return ""
    past = finding.past
    return (
        f"past it for {percent(past.fraction)} of a period, "
        f"{duration(past.seconds)}, {past.state} at {past.condition}"
    )


def _own(finding: voltages_report_pb2.VoltageFinding) -> str:
    """What the target's own figure for the finding's class's transients
    makes of it, for people; "" where none holds it."""
    if not finding.HasField("transient_figure"):
        return ""
    figure = finding.transient_figure
    return (
        f"{'within' if figure.met else 'beyond'} the block's own figure for "
        f"{finding.device_class}'s transients, at most {figure.peak:g} of "
        f"{_volts(finding.limit_v)} for at most {percent(figure.duty)} of a period"
    )


def _where(finding: voltages_report_pb2.VoltageFinding) -> str:
    """Where an item is worst, for people: the DC state or the activity at
    its condition and, in an activity, how far into its period; "" for a
    class's supply."""
    text = f"{finding.state} at {finding.condition}" if finding.state else ""
    if finding.HasField("time_s"):
        text += f", {finding.time_s * 1e9:.4g} ns into its period"
    return text


def describe(finding: voltages_report_pb2.VoltageFinding) -> str:
    """An item's worst value against its figure, and where, for people, and,
    of one over its figure over a period, how long it stays past it and
    what the target's own figure for its class's transients makes of it."""
    return "; ".join(
        part
        for part in (_value(finding), _where(finding), _past(finding), _own(finding))
        if part
    )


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
# figures at it, a bound for each cause (decided by the user on
# 2026-10-30), "fn: overshoot", "fn: PMOS forward bias": a junction's
# forward bias, by its device's polarity (`FORWARD_BIAS`; the polarity
# named at the user's request, !391), or any other quantity, a node kicked
# past a rail, as blocks/voltages.bzl gives their reasons. A forward
# bias names its polarity, as a PMOS's figure and an NMOS's differ,
# SKY130's 0.1 V and 0.3 V, so that an entry sized for one accepts none of
# the other's. ledare/listing.bzl's `VOLTAGE_CAUSES` is the same, for
# the BUILD files.
FORWARD_BIAS = {"nmos": "NMOS forward bias", "pmos": "PMOS forward bias"}
CAUSES = (*FORWARD_BIAS.values(), "overshoot")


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


def given_figure(
    finding: voltages_report_pb2.VoltageFinding, taken: listing.Taken
) -> float | None:
    """The block's own figure, in volts, that `taken` gives in place of the
    estimate that holds `finding`, by which `_as_taken` holds it again; None
    where it gives none."""
    if not finding.estimate:
        return None
    return taken.figures.get(finding.estimate, {}).get(figure_of(finding))


@dataclass(frozen=True)
class EstimateIssue:
    """An invalid decline or override, scoped to its estimate and, where
    known, class/polarity figure and quantity. No reader parses its words
    to decide which voltage row it fails."""

    estimate: str
    message: str
    figure: str = ""
    quantity: str = ""


@dataclass(frozen=True)
class Held:
    """A report as its target holds it (`hold`): a copy of the report that
    the check's action wrote, its findings held again by what the target
    takes of Ledare's estimates, its own figures for its devices'
    transients and its statements of its forward-biased junctions; and what
    is wrong with what it takes of the estimates (`issues`) and with its own
    figures (`figure_problems`)."""

    report: voltages_report_pb2.VoltagesReport
    issues: tuple[EstimateIssue, ...]
    figure_problems: tuple[str, ...]

    @property
    def problems(self) -> list[str]:
        """What is wrong with what the target takes and gives, messages
        alone, for the check's test and other readers that judge the whole
        check."""
        messages = dict.fromkeys(issue.message for issue in self.issues)
        return [*messages, *self.figure_problems]


def hold(
    report: voltages_report_pb2.VoltagesReport,
    taken: listing.Taken,
    figures: Mapping[str, listing.TransientFigure],
) -> Held:
    """`report` as its target holds it before the test judges it, in a copy:
    by what it takes of Ledare's estimates, `taken` (`_as_taken`), then by
    its own figures for its devices' transients on the report's PDK,
    `figures` (`_own_figures`), then by its statements of its
    forward-biased junctions (`held_statements`). `report` keeps what the
    action measured, each finding's figure, ratio and `over` among it, so
    that holding it again, by the same or by another listing, gives the
    same answer as the first time, and no reader copies it to compare two
    listings."""
    held = voltages_report_pb2.VoltagesReport()
    held.CopyFrom(report)
    issues = _as_taken(held, taken)
    figure_problems = _own_figures(held, figures, taken)
    return Held(held, tuple(issues), tuple(figure_problems))


def _as_taken(
    report: voltages_report_pb2.VoltagesReport, taken: listing.Taken
) -> list[EstimateIssue]:
    """`report` as the target takes Ledare's estimates that held its devices
    (`VoltagesReport.estimated`), `taken`, and what is wrong with what it
    takes: an item whose estimate it declines is unchecked, with its
    reason; one whose estimate's figure it gives its own figure for is held
    to that figure, as the action held it to the estimate's, by its value
    beyond its tolerance (`beyond_v`); and a decline or an override is
    refused where the check held nothing to the estimate, where it gives
    the estimate's own figure, or a figure that held no item. An item is a
    MOSFET's or a diode's whose junction the figure holds
    (`VoltagesReport.junction_diodes`), which the diode bias check holds to
    the same figure, as its test takes it
    (signoff/diode_bias/diode_bias_reading.py), so that a
    block whose diodes alone rest on a figure may give its own. It writes
    the findings that it holds again, and reads their figures, so it holds
    only the copy that `hold` makes, once."""
    held: dict[str, int] = {}
    firmness: dict[str, str] = {}
    for found in report.estimated:
        held[found.estimate] = held.get(found.estimate, 0) + found.held
        firmness[found.estimate] = found.firmness
    for diodes in report.junction_diodes:
        held[diodes.estimate] = held.get(diodes.estimate, 0) + diodes.diodes
    problems = [
        EstimateIssue(name, message)
        for name in sorted({**taken.declined, **taken.overridden})
        for message in listing.stale(taken.of((name,)), held, CHECK, report.pdk)
    ]
    figures = {(e.estimate, e.figure) for e in report.estimated if e.held}
    figures |= {(d.estimate, d.figure) for d in report.junction_diodes if d.diodes}
    for name, given in sorted(taken.figures.items()):
        for figure in sorted(given):
            if name in held and (name, figure) not in figures:
                problems.append(
                    EstimateIssue(
                        name,
                        f"the target gives its own figure of {name}'s {figure!r} on "
                        f"{report.pdk}, which held no item: remove it",
                        figure=figure,
                    )
                )
    for finding in [*report.terminals, *report.transients]:
        if not finding.estimate:
            continue
        if finding.estimate in taken.declined:
            if report.latchup_marked and finding.quantity.startswith("forward "):
                problems.append(
                    EstimateIssue(
                        finding.estimate,
                        f"the target declines {finding.estimate} on {report.pdk}, "
                        "whose figure tells which junctions are forward-biased, "
                        "which GF180MCU's 14.3 asks a block to state: give the "
                        "figure of the block's own, with why, in its place",
                        figure=figure_of(finding),
                        quantity=finding.quantity,
                    )
                )
            finding.unchecked = declined(
                firmness.get(finding.estimate, "Ledare's estimate"),
                taken.declined[finding.estimate],
            )
            finding.limit_v = finding.ratio = 0.0
            finding.over = False
            continue
        figure = given_figure(finding, taken)
        if figure is None:
            continue
        if math.isclose(figure, finding.limit_v, rel_tol=1e-9):
            problems.append(
                EstimateIssue(
                    finding.estimate,
                    f"the target gives {finding.estimate}'s own figure of "
                    f"{figure_of(finding)!r}, {_volts(figure)}, on {report.pdk}: a "
                    "block overrides an estimate with a figure of its own, or takes it",
                    figure=figure_of(finding),
                    quantity=finding.quantity,
                )
            )
        holds = holding.held(finding.volts, figure, finding.beyond_v)
        finding.limit_v, finding.ratio, finding.over = (
            holds.limit,
            holds.ratio,
            holds.over,
        )
    return list(dict.fromkeys(problems))


def cause(finding: voltages_report_pb2.VoltageFinding) -> str:
    """What puts `finding` over its figure, of `CAUSES`, by its quantity,
    and, of a junction's forward bias, its device's polarity (`kind`): a
    PMOS's drain or source above its well, "PMOS forward bias", or an
    NMOS's below its body, "NMOS forward bias"."""
    if finding.quantity.startswith("forward"):
        return FORWARD_BIAS[finding.kind]
    return "overshoot"


def holds_transients(finding: voltages_report_pb2.VoltageFinding) -> bool:
    """Whether a target's own figure for its class's transients may hold
    `finding`: one over its figure over the activities' periods, whose time
    past it the action measured (`past`, which no finding at a DC state
    has), of a quantity whose figure is a most, any but a junction's forward
    bias, which is another hazard, with its own figure, held as at DC."""
    return finding.HasField("past") and cause(finding) == "overshoot"


def _own_figures(
    report: voltages_report_pb2.VoltagesReport,
    figures: Mapping[str, listing.TransientFigure],
    taken: listing.Taken,
) -> list[str]:
    """Holds `report` to `figures`, the target's own figures for its
    devices' transients on the report's PDK, by device class
    (`listing.transient_figures`), in place of the figures that hold them
    at DC (decisions/verification.md, "A block may hold its devices'
    transients to a figure of its own, ..."), and says what is wrong. Each
    finding over its figure over a period that a figure may hold
    (`holds_transients`) is marked with its class's figure, and meets it
    where its value beyond its tolerance (`beyond_v`) is at most `peak`
    times the figure that holds it at DC, held as a value is
    (`holding.held`), and its time past that figure (`past`) is at most
    `duty` of a period: one that meets it is no longer over, and needs no
    entry of `known_violations`; one that doesn't stays over, which the
    target lists as it lists one at DC. A finding that the target's own
    figure in place of Ledare's estimate holds (`given_figure`, by which
    `_as_taken`, run first, holds it again) is left as `_as_taken` left it,
    as the action measured its time past the estimate's figure, not the
    block's. A figure is refused where it holds nothing: where no item of
    its class is over its figure over a period, or where none that it holds
    meets it. As it unsets `over` of what meets a figure, it holds only the
    copy that `hold` makes, once."""
    if report.error:
        return []
    held: dict[str, int] = dict.fromkeys(figures, 0)
    met: dict[str, int] = dict.fromkeys(figures, 0)
    for finding in report.transients:
        figure = figures.get(finding.device_class)
        if (
            figure is None
            or not finding.over
            or not holds_transients(finding)
            or given_figure(finding, taken) is not None
        ):
            continue
        peak = holding.held(
            finding.volts, figure.peak * finding.limit_v, finding.beyond_v
        )
        meets = not peak.over and finding.past.fraction <= figure.duty
        finding.transient_figure.CopyFrom(
            voltages_report_pb2.OwnTransientFigure(
                peak=figure.peak, duty=figure.duty, why=figure.why, met=meets
            )
        )
        held[finding.device_class] += 1
        if meets:
            finding.over = False
            met[finding.device_class] += 1
    problems = []
    for device_class in sorted(figures):
        if not held[device_class]:
            problems.append(
                f"the target gives its own figure for {device_class}'s "
                f"transients on {report.pdk}, but no item of the class is over "
                "its DC figure over the activities' periods: remove it"
            )
        elif not met[device_class]:
            problems.append(
                f"the target gives its own figure for {device_class}'s "
                f"transients on {report.pdk}, which none of the "
                f"{_plural(held[device_class], 'item')} that it holds meets: "
                "raise it, with why, or remove it and list them"
            )
    held_statements(report)
    return problems


def held_statements(report: voltages_report_pb2.VoltagesReport) -> None:
    """Holds `report`'s findings, as the target holds them to its own
    figures and estimates (`_as_taken`, `_own_figures`), to the block's
    statements of its forward-biased junctions (`forward_biased`): each
    finding of a stated junction over its figure is the block's, its `over`
    unset and its statement's reason `stated`, as the layout marks the
    diffusion and rings it, which is what GF180MCU's 14.3 asks; and each
    stated junction that no finding, at a DC state or over an activity,
    puts over its figure is stale (`stale_forward_bias`). Again, the same."""
    del report.stale_forward_bias[:]
    found = [*report.terminals, *report.transients]
    for statement in report.forward_biased:
        hits = [f for f in found if f.item == statement.item]
        if any(f.over or f.stated for f in hits):
            for finding in hits:
                if finding.over:
                    finding.over = False
                    finding.stated = statement.why
        else:
            report.stale_forward_bias.add(item=statement.item, why=statement.why)


def needs_statement(
    report: voltages_report_pb2.VoltagesReport,
    finding: voltages_report_pb2.VoltageFinding,
) -> bool:
    """Whether `finding` of `report` is a junction forward-biased past its
    figure on a PDK that marks such a diffusion (`latchup_marked`): one that
    the block must state (`ForwardBiased`), which no entry of
    known_violations waives, so that neither a node's entry nor an item's
    is suggested for it."""
    return (
        report.latchup_marked
        and finding.over
        and finding.quantity.startswith("forward ")
    )


# The terminal of a junction's forward bias, as a statement names it
# (`ForwardBiased`), by the quantity.
_TERMINALS = {"forward V_DB": "d", "forward V_SB": "s"}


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
    """What fails the report by what the target lists, marking its findings
    as `known_issues` does; messages alone for the check's test."""
    return [message for _, message in known_issues(report, known)]


def known_issues(
    report: voltages_report_pb2.VoltagesReport,
    known: Mapping[str, listing.Entry],
) -> list[tuple[str, str]]:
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
    Each issue retains the item or listed entry that it concerns, so the
    sign-off table can place it on its quantity's row without reading the
    message. Marks every finding of an item that an entry accepts, or that its own
    entry or an entry of a node that covers it names, with that entry, and
    each stale statement that an item's entry accepts, having cleared what
    an earlier judging marked, so that judging `report` again, by the same
    `known` or another, marks what that listing accepts alone."""
    for finding in [*report.supplies, *report.terminals, *report.transients]:
        finding.ClearField("known")
        finding.ClearField("at_most")
        finding.ClearField("known_by")
    for statement in report.stale_forward_bias:
        statement.ClearField("known")
    problems: list[tuple[str, str]] = []

    def problem(item: str, message: str) -> None:
        problems.append((item, message))

    found = {f.item: f for f in judged(report)}
    over = {item: f for item, f in found.items() if f.over}
    # The block's statements for which the simulations give no evidence
    # (`held_statements`), each a shortfall, unless an entry of its item
    # accepts it with what the bench lacks.
    stale = {s.item: s for s in report.stale_forward_bias}
    for item, statement in sorted(stale.items()):
        if item in known:
            statement.known = known[item].why
        else:
            problem(
                item,
                f"{item} is stated forward-biased ({statement.why}), but no "
                f"condition of the bench forward-biases it past its figure in "
                f"{report.cell} on {report.pdk}: list the item in the "
                "exceptions file with the evidence that the bench lacks, or "
                "remove the statement (ForwardBiased)",
            )
    # On a PDK that marks a forward-biased diffusion, a junction past its
    # figure must be stated, which no entry waives (GF180MCU's 14.3).
    for item, finding in sorted(over.items()):
        if needs_statement(report, finding):
            problem(
                item,
                f"{item} is forward-biased past its figure, which GF180MCU's "
                "14.3 asks a block to state (ForwardBiased), marking its "
                "diffusion and ringing it, and which no entry of the "
                f"exceptions file waives on {report.pdk}: {describe(finding)}",
            )
    over = {item: f for item, f in over.items() if not needs_statement(report, f)}
    covers = coverage(report)
    nodes = {item: _nodes(covers, item) for item in over}
    for listed, entry in sorted(known.items()):
        if listed in stale:
            continue
        named = node_entry(listed)
        if named is not None:
            node, what = named
            if not any(
                node in nodes[item] and cause(f) == what for item, f in over.items()
            ):
                problem(
                    listed,
                    f"known_violations lists {listed}, but {node} puts no item "
                    f"over its figure by {what} in {report.cell} on "
                    f"{report.pdk}: remove it from the list",
                )
            continue
        finding = found.get(listed)
        if finding is None:
            problem(
                listed,
                f"known_violations lists {listed}, which the voltage check "
                f"doesn't measure in {report.cell} on {report.pdk}",
            )
            continue
        _mark(report, listed, listed, entry)
        if finding.unchecked:
            problem(
                listed,
                f"known_violations lists {listed}, which no figure holds: "
                f"{finding.unchecked}",
            )
        elif not finding.over:
            problem(
                listed,
                f"known_violations lists {listed}, which is "
                f"{finding.ratio:.4g} of its figure: remove it from the list",
            )
        elif nodes.get(listed):
            problem(
                listed,
                f"known_violations lists {listed}, which {_or(nodes[listed])} "
                "puts over its figure: list the node and its cause, "
                f"{nodes[listed][0]}: {cause(finding)}, not the item",
            )
        elif entry.at_most is None or finding.ratio > entry.at_most:
            problem(
                listed,
                f"{listed} is {finding.ratio:.4g} of its figure, more than the "
                f"{entry.at_most or 0:g} that known_violations accepts: "
                f"{describe(finding)}",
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
            problem(
                item,
                f"{item} is {finding.ratio:.4g} of its figure, more than the "
                f"{most:g} that known_violations accepts of {_or(entries)}: "
                f"{describe(finding)}",
            )
        elif nodes[item]:
            problem(
                item,
                f"{item} is over its figure, which {_or(nodes[item])} puts there "
                f"by {cause(finding)}, which known_violations doesn't list on "
                f"{report.pdk}: {describe(finding)}",
            )
        elif item not in known:
            problem(
                item,
                f"{item} is over its figure, which no node puts there and "
                f"known_violations doesn't list on {report.pdk}: "
                f"{describe(finding)}",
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
    alone: its target's opt-out (`no_check`, why the electromigration
    check's `unchecked` entry, which it follows, says that the check has
    nothing to read), no concern of its own where the block has no device
    (`SUBJECT`), which must else say what the spec declares, failing it
    whatever was measured, and a listed item is stale where the check
    measures nothing (`pool_reading.opt_out_verdict`); what kept the check
    from measuring (`error`); and a shortfall must be what `known` lists,
    the target's entries of `known_violations` for the check
    (`known_problems`). It marks `report` as the target sees it: unchecked
    for the opt-out's reason, and each listed item with its entry."""
    verdict = pool_reading.opt_out_verdict(
        report,
        CHECK,
        READS,
        target=target,
        no_check=no_check,
        listed=sorted(known),
        absent="" if report.device_count else SUBJECT,
        unanswered=report.unanswered,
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


def _own_lines(report: voltages_report_pb2.VoltagesReport) -> list[str]:
    """The items over their DC figures over the activities' periods that
    the target's own figures for their classes' transients hold, by class,
    each figure with how many of its items meet it and why the target gives
    it, then each item, worst first, for people."""
    by_class: dict[str, list[voltages_report_pb2.VoltageFinding]] = {}
    for finding in report.transients:
        if finding.HasField("transient_figure"):
            by_class.setdefault(finding.device_class, []).append(finding)
    lines = []
    for device_class, found in sorted(by_class.items()):
        figure = found[0].transient_figure
        met = sum(f.transient_figure.met for f in found)
        lines += [
            f"  {device_class}'s transients by the block's own figure, at most "
            f"{figure.peak:g} of the figure that holds each at DC for at most "
            f"{percent(figure.duty)} of a period, in place of it: {met} of "
            f"{_plural(len(found), 'item')} within it; {figure.why}",
            *(
                f"    {describe(f)}"
                for f in sorted(found, key=lambda f: (-f.ratio, f.item))
            ),
        ]
    return lines


def summary(report: voltages_report_pb2.VoltagesReport) -> str:
    """What `report` says, for people: the use's highest supply against
    each class, each quantity's worst at the DC states and over the
    activities' periods, every item over its figure, by the nodes that cover
    it and where it is worst, worst first (`_by_node`), what the check left
    out, and the items that the target's own figures for their classes'
    transients hold (`_own_lines`)."""
    head = f"Voltages of {report.cell} on {report.pdk}"
    if report.unchecked:
        return f"{head}: unchecked: {report.unchecked}"
    if report.error:
        return f"{head}: not measured: {report.error}"
    held = (
        f"{head}, held to {report.source} ({KINDS.get(report.kind, 'figures')})"
        if report.source
        else f"{head}, no published PDK voltage figure"
    )
    if not report.device_count:
        return f"{held}\n  No device"
    states = ", ".join(report.states) or "none, as its spec declares none"
    covers = coverage(report)
    lines = [
        held,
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
            *_own_lines(report),
        ]
    stated = [f for f in [*report.terminals, *report.transients] if f.stated]
    if stated:
        lines.append("  Stated forward-biased, marked and ringed (ForwardBiased):")
        lines += [f"    {describe(f)}: {f.stated}" for f in stated]
    if report.stale_forward_bias:
        lines.append("  Stated forward-biased, for which the bench gives no evidence:")
        lines += [
            f"    {s.item}: {s.why}" + (f"; known: {s.known}" if s.known else "")
            for s in report.stale_forward_bias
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
    `TOLERANCES` times its tolerance (signoff/holding.py's `tolerance`) as
    a fraction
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


def _cover_findings(
    findings: Sequence[voltages_report_pb2.VoltageFinding],
    covers: Mapping[str, Sequence[voltages_report_pb2.VoltageCause]],
) -> dict[str, list[str]]:
    """Greedy deterministic cover of finite node-caused `findings` by cause."""
    by_cause: dict[str, dict[str, list[str]]] = {}
    for finding in findings:
        nodes = _nodes(covers, finding.item)
        if nodes:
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


def cover(
    report: voltages_report_pb2.VoltagesReport,
) -> dict[str, list[str]]:
    """A small set of node entries that covers every item over its figure
    with a finite ratio that a node puts there (`coverage`), but a junction
    that the block must state (`needs_statement`), each a node and a cause,
    by node, then cause: for each cause apart, chosen
    deterministically, the node that covers the most of its items that none
    chosen covers yet, the first by name of those that cover as many, until
    each is covered. The test accepts any entries that cover them."""
    covers = coverage(report)
    eligible = [
        finding
        for finding in judged(report)
        if finding.over
        and math.isfinite(finding.ratio)
        and not needs_statement(report, finding)
    ]
    return _cover_findings(eligible, covers)


# How far above the measured time past its DC figure a suggested own figure
# for a class's transients stands, as a fraction of a period, before it is
# rounded up to a whole percent: a point, above the 0.45 point by which
# holding the logic blocks' items past their figures by three tolerances in
# place of one moved their times past them, so that what the solver's noise
# moves a time by fails no test, as `TOLERANCES` keeps an `at_most` above a
# ratio (decisions/verification.md, "A block may hold its devices'
# transients to a figure of its own, ...").
DUTY_MARGIN = 0.01


def least_figures(
    report: voltages_report_pb2.VoltagesReport, taken: listing.Taken
) -> dict[str, tuple[float, float, int]]:
    """By device class, the least own figure for its transients that would
    hold every item of the class over its figure over the activities'
    periods that a figure may hold (`holds_transients`) with a finite ratio,
    those that a figure that the target gives meets among them (marked
    `transient_figure`), but those whose figure the target gives its own of
    in place of Ledare's estimate, by `taken` (`given_figure`), which no
    figure for the class's transients holds (`_own_figures`), as the test's
    failure suggests it, with how many it would hold; of a class alone of
    which an item that it would hold is still over: a peak the
    largest of their `at_most`s at the transient's reltol, each two of its
    tolerances above its ratio, rounded up to a hundredth, and a duty
    `DUTY_MARGIN` above the longest of their times past their figures,
    rounded up to a whole percent, which may be 1 or more, as no figure can
    be (`to_list` says so); a figure is the author's, with why, which may
    stand above this."""
    by_class: dict[str, list[voltages_report_pb2.VoltageFinding]] = {}
    for finding in report.transients:
        if (
            (finding.over or finding.HasField("transient_figure"))
            and holds_transients(finding)
            and math.isfinite(finding.ratio)
            and given_figure(finding, taken) is None
        ):
            by_class.setdefault(finding.device_class, []).append(finding)
    by_class = {
        device_class: found
        for device_class, found in by_class.items()
        if any(f.over for f in found)
    }
    return {
        device_class: (
            max(
                at_most(f.ratio, margin(f, report.supply_v, TRANSIENT_RELTOL))
                for f in found
            ),
            math.ceil(
                round((max(f.past.fraction for f in found) + DUTY_MARGIN) * 100, 6)
            )
            / 100,
            len(found),
        )
        for device_class, found in sorted(by_class.items())
    }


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
    node and cause (`cover`), then individual items that no node covers,
    whose ratio is infinite or that the block must state
    (`needs_statement`), and the stale statements. The latter still count
    as shortfalls, even though no listing accepts them. A sweep's count uses
    this selection; `to_list` applies the same greedy cover (`_cover_findings`)
    to unaccepted findings alone so it neither duplicates nor re-covers items
    already accepted or updatable."""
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
        if not math.isfinite(finding.ratio)
        or not _nodes(covers, finding.item)
        or needs_statement(report, finding)
    )
    found.extend(Entry(s.item, ()) for s in report.stale_forward_bias)
    return found


def _statement(finding: voltages_report_pb2.VoltageFinding) -> str:
    """The statement of `finding`'s junction (`ForwardBiased`), ready to
    paste into its module's intents: a placed block's device by its name in
    its own module, the instances that place it said beside it."""
    *instances, device = finding.item.rsplit(": ", 1)[0].split(":")
    terminal = _TERMINALS[finding.quantity]
    where = f" in {':'.join(instances)}'s module" if instances else ""
    return (
        f'    ForwardBiased("{device}", "{terminal}", "<why>"),  # '
        f"{describe(finding)}{where}"
    )


def to_list(
    report: voltages_report_pb2.VoltagesReport,
    known: Mapping[str, listing.Entry],
    taken: listing.Taken,
    target: str = "",
) -> str:
    """What the target would list for the check on the report's PDK to
    accept every item over its figure, where `known` doesn't, ready to
    paste into its exceptions file (`known_violation` for `voltages`): new
    node-cause items (`<node>: <cause>`) and individual items that no node
    puts over its figure, each with its `at_most`, inside a `known_violation`
    block (scoped to `target` when given, so pasting into a shared file
    doesn't collide with sibling targets); already-listed items whose
    `at_most` is exceeded, under a separate update header; infinite ratios
    outside any block, as no entry accepts them; and, for each class whose
    items over their figures over the activities' periods a figure of the
    block's own may hold, the least such figure (`least_figures`, by what
    the target takes of Ledare's estimates, `taken`); "" where `known`
    accepts every item. A junction that the block must state
    (`needs_statement`) is no entry's: under a header of its own, its
    statement (`ForwardBiased`) for the schematic's intents, its reason the
    author's to give; and a stale statement, which the test's failure
    explains, is left out."""
    covers = coverage(report)
    over = [f for f in judged(report) if f.over]
    if all(
        not needs_statement(report, f)
        and _accepting(f, _nodes(covers, f.item), known) is not None
        for f in over
    ):
        return ""
    statements: list[str] = []
    infinite_lines: list[str] = []
    update_bounds: dict[str, float] = {}
    uncovered_node_findings: list[voltages_report_pb2.VoltageFinding] = []
    uncovered_individual: list[voltages_report_pb2.VoltageFinding] = []
    for finding in sorted(over, key=lambda f: f.item):
        if needs_statement(report, finding):
            statements.append(_statement(finding))
            continue
        nodes = _nodes(covers, finding.item)
        if _accepting(finding, nodes, known) is not None:
            continue
        if not math.isfinite(finding.ratio):
            infinite_lines.append(
                f"# {finding.item} is infinitely over its figure, which no "
                "entry accepts"
            )
            continue
        # If an existing `known` entry already covers this finding (with too
        # low an `at_most`), suggest raising its bound instead of adding a
        # new entry.
        what = cause(finding)
        existing = [f"{node}: {what}" for node in nodes if f"{node}: {what}" in known]
        if not nodes and finding.item in known:
            existing.append(finding.item)
        if existing:
            key = sorted(existing)[0]
            update_bounds[key] = max(
                update_bounds.get(key, 0.0), entry_at_most(report, finding.item)
            )
        elif nodes:
            uncovered_node_findings.append(finding)
        else:
            uncovered_individual.append(finding)
    new_items: list[str] = []
    for node, causes in _cover_findings(uncovered_node_findings, covers).items():
        for what in causes:
            at_most = max(
                entry_at_most(report, f.item)
                for f in uncovered_node_findings
                if cause(f) == what and node in _nodes(covers, f.item)
            )
            new_items.append(
                f'  item {{ name: "{node}: {what}" at_most: {at_most:g} }}'
            )
    for finding in uncovered_individual:
        at_most = entry_at_most(report, finding.item)
        new_items.append(
            f'  item {{ name: "{finding.item}" at_most: {at_most:g} }}'
            "  # no node puts it over its figure"
        )
    update_items = [
        f'  item {{ name: "{key}" at_most: {bound:g} }}  # listed: "{known[key].why}"'
        for key, bound in sorted(update_bounds.items())
    ]
    lines = []
    if new_items:
        target_line = [f'  target: "{target}"'] if target else []
        lines.append(
            f"For voltages on {report.pdk}, the new known_violation items for "
            "the target's exceptions file would be:"
        )
        lines += [
            "known_violation {",
            '  check: "voltages"',
            f'  pdk: "{report.pdk}"',
            *target_line,
            '  why: "<why>"',
            *new_items,
            "}",
        ]
    if update_items:
        lines.append(f"To update existing items for voltages on {report.pdk}:")
        lines += update_items
    if infinite_lines:
        lines += infinite_lines
    if statements:
        lines.append(
            f"For voltages on {report.pdk}, which marks a forward-biased "
            "diffusion and no exceptions-file entry waives, the block's "
            "schematic would state each junction forward-biased, in its intents, "
            "with why, which marks its diffusion and rings its row:"
        )
        lines += statements
    least = least_figures(report, taken)
    if least:
        lines.append(
            f"Or, for the transients of a class on {report.pdk}, the block's own "
            "figure in place of the DC figures (transient_figures), with why, "
            "which would hold the items over them over the activities' periods "
            "here, at the least:"
        )
        lines += [
            f'    "{device_class}": {{"peak": {peak:g}, "duty": {duty:g}}},'
            f"  # {_plural(count, 'item')}"
            if duty < 1
            else f"    # {device_class}: {_plural(count, 'item')} past their "
            "figures for nearly every period or all of it, which no figure "
            "holds, as a duty is below 1"
            for device_class, (peak, duty, count) in least.items()
        ]
    return "\n".join(lines)
