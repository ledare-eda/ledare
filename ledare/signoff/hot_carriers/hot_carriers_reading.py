"""The hot carrier test's verdict on its check's report, from the report alone
(`judge`): its target's opt-out, the electromigration check's, which it
follows, which must say what the spec declares where the block has what the
check holds (signoff/pool_reading.py's `opt_out_verdict`, as the other
checks that read the electromigration check's pool hold it); what kept the
check from measuring (`error`); what the target takes of Ledare's estimates
of the figures, a decline, whose findings nothing then judges, or its own
figure, which holds each finding in the estimate's place (`as_taken`); and a
finding over its figure that the target's `known_violations` doesn't list
for the check, or more over it than the entry accepts, and an entry that no
longer falls short or names no finding that the check measures
(`known_problems`), each item a device and a finding, "M3: V_DS", "X1:M3:
bidirectional", "M3: aging-critical"; and the report for people (`summary`).
Apart from the action's program, hot_carriers_report.rs, so that an edit of
how the test judges reruns no action (decisions/verification.md, "No
action's program contains a test's judging code")."""

from __future__ import annotations

import math
from collections.abc import Iterator, Mapping, Sequence

from ledare import listing
from ledare.signoff import holding, pool_reading
from ledare.signoff.hot_carriers import hot_carriers_report_pb2

# The key that names the check in `known_violations` and `unchecked`
# (ledare/listing.bzl, `CHECKS`), the hazard's field of `Signoff`.
CHECK = "hot_carriers"

# The check, for people, as its test and its failures name it.
NAME = "hot carrier"

# What the check reads at the DC states and the activities that the spec
# declares, as its opt-out's problem says.
READS = "its MOSFETs' currents and voltages"

# What the check holds, as its failures name it: a block without one has
# nothing at risk, and its test needs no opt-out
# (signoff/pool_reading.py's `opt_out_problem`).
SUBJECT = "MOSFET"

# The fields of the answer that its figures are, as an estimate's fill
# names them (`EstimatedFigure.field`): the current's; any other, as an
# estimate that fills the whole answer, the fraction's.
CURRENT_FIELD = "current"

# The findings, as an item names each after its device.
DRAIN = "V_DS"
BIDIRECTIONAL = "bidirectional"
AGING_CRITICAL = "aging-critical"

_Report = hot_carriers_report_pb2.HotCarriersReport
_Device = hot_carriers_report_pb2.HotCarrierDevice
_Finding = hot_carriers_report_pb2.HotCarrierFinding
_Point = hot_carriers_report_pb2.HotCarrierPoint


def of(device: _Device) -> Iterator[_Finding]:
    """Each finding of `device`: its a, then, of an NMOS, its e, and, of a
    device that the block states aging-critical, its b."""
    yield device.drain
    for name in ("bidirectional", "aging_critical"):
        if device.HasField(name):
            yield getattr(device, name)


def findings(report: _Report) -> Iterator[_Finding]:
    """Each finding of `report`, a device's in `of`'s order, in the
    devices' order."""
    for device in report.devices:
        yield from of(device)


def _where(finding: _Finding) -> str:
    if not finding.state:
        return ""
    into = f", {finding.time_s * 1e9:.4g} ns into its period" if finding.time_s else ""
    return f"; {finding.state} at {finding.condition}{into}"


def describe(device: _Device, finding: _Finding) -> str:
    """A finding against its figure, for people."""
    if finding.unchecked:
        return f"{finding.item}: unchecked: {finding.unchecked}"
    size = (
        f"{device.device_class} {device.kind}, {device.width_um:.4g} / "
        f"{device.length_um:.4g} um, conducting at {device.floor_ua:.4g} uA"
    )
    if not finding.current_ua:
        how = "both ways" if finding.item.endswith(BIDIRECTIONAL) else "at all"
        return f"{finding.item}: doesn't conduct {how} ({size})"
    way = " its weaker way" if finding.item.endswith(BIDIRECTIONAL) else ""
    return (
        f"{finding.item}, {finding.ratio:.3g} of {finding.limit:.4g} V: "
        f"{finding.value:.4g} V while it conducts {finding.current_ua:.4g} uA"
        f"{way} ({size})" + _where(finding)
    )


def _worst(way: Sequence[_Point], floor_ua: float) -> _Point | None:
    """Of a way's frontier, the last point at `floor_ua` or above, as the
    action reads it (hot_carriers.py's `worst`)."""
    conducting = [point for point in way if point.current_ua >= floor_ua]
    return conducting[-1] if conducting else None


def _hold(finding: _Finding, point: _Point | None, limit: float) -> None:
    """Holds `finding` at `point` to `limit`, as the action held it
    (hot_carriers.py's `held`), keeping its item and its estimates."""
    kept = finding.item, list(finding.estimates)
    finding.Clear()
    finding.item = kept[0]
    finding.estimates.extend(kept[1])
    finding.limit = limit
    if point is None:
        return
    holds = holding.held(point.volts, limit, point.beyond_v)
    finding.value = point.volts
    finding.beyond_v = point.beyond_v
    finding.ratio = holds.ratio
    finding.over = holds.over
    finding.current_ua = point.current_ua
    finding.state = point.state
    finding.condition = point.condition
    finding.time_s = point.time_s


def _rated(report: _Report, fraction: float, per_square: float) -> None:
    """Holds each finding of `report` to `fraction` of its class's most
    |V_DS| and its device to `per_square` nA a square, the figures that the
    target takes in the estimates' places, from each way's frontier, as the
    action held them (hot_carriers.py's `drain_finding`, a's and b's, and
    `bidirectional_finding`). The report keeps the estimates' figures
    (`fraction`, `na_per_square`), beside which its `own_figures` say whose
    the figures that hold the findings are."""
    for device in report.devices:
        device.floor_ua = per_square * 1e-3 * device.width_um / device.length_um
        ways = [
            _worst(device.forward, device.floor_ua),
            _worst(device.reverse, device.floor_ua),
        ]
        conducting = [point for point in ways if point is not None]
        for finding in of(device):
            if finding.unchecked:
                continue
            most_v = finding.limit / report.fraction
            point: _Point | None = None
            if (
                finding.item.endswith((f": {DRAIN}", f": {AGING_CRITICAL}"))
                and conducting
            ):
                point = max(conducting, key=lambda found: found.beyond_v)
            elif len(conducting) == 2:
                point = min(conducting, key=lambda found: found.beyond_v)
            _hold(finding, point, fraction * most_v)


def as_taken(report: _Report, taken: listing.Taken) -> list[str]:
    """`report` as the target takes Ledare's estimates of its figures,
    `taken`, and what is wrong with what it takes: where it declines one,
    every finding is dropped, as each rests on both figures and nothing
    then judges it; where it gives its own figure, a fraction of the most
    |V_DS| or a current in nA a square, each finding is held to it, as the
    action held it to the estimate's (`_rated`); and a decline or an
    override is refused where the check held nothing to the estimate, where
    it gives the estimate's own figure, or where the report has no such
    estimate."""
    held = {e.estimate: e.held for e in report.estimated}
    problems = listing.stale(taken, held, NAME, report.pdk)
    declined = [e.estimate for e in report.estimated if e.estimate in taken.declined]
    if declined:
        for finding in findings(report):
            if not finding.unchecked:
                item = finding.item
                finding.Clear()
                finding.item = item
                finding.unchecked = "; ".join(
                    f"the target declines {name}: {taken.declined[name]}"
                    for name in declined
                )
        return list(dict.fromkeys(problems))
    fraction, per_square = report.fraction, report.na_per_square
    given = False
    for found in report.estimated:
        figure = taken.figures.get(found.estimate, {}).get("")
        if figure is None:
            continue
        given = True
        if found.field == CURRENT_FIELD:
            mine, unit, per_square = per_square, "nA a square", figure
        else:
            mine, unit, fraction = fraction, "of the most V_DS", figure
        report.own_figures.add(
            estimate=found.estimate,
            estimated=mine,
            figure=figure,
            unit=unit,
            why=taken.overridden.get(found.estimate, ""),
        )
        if math.isclose(figure, mine, rel_tol=1e-9):
            problems.append(
                f"the target gives {found.estimate}'s own figure, {figure:g} "
                f"{unit}, on {report.pdk}: a block overrides an estimate with a "
                "figure of its own, or takes it"
            )
    if given:
        _rated(report, fraction, per_square)
    return list(dict.fromkeys(problems))


def known_problems(report: _Report, known: Mapping[str, listing.Entry]) -> list[str]:
    """What fails `report` by what `known` lists, by item: a finding over
    its figure that it doesn't list, or more over it than the entry
    accepts; and an entry of a finding that is within its figure, that
    nothing judges, or that the report doesn't have. Marks each listed
    finding in `report` with its entry."""
    problems: list[str] = []
    devices = {f.item: d for d in report.devices for f in of(d)}
    found = {finding.item: finding for finding in findings(report)}
    for listed, entry in sorted(known.items()):
        finding = found.get(listed)
        if finding is None:
            problems.append(
                f"the exceptions file lists {listed}, which the {NAME} check doesn't "
                f"measure in {report.cell} on {report.pdk}: it measures the "
                "MOSFETs at their classes' least lengths, an NMOS's "
                "bidirectional too, and a stated one's aging-critical"
            )
            continue
        finding.known = entry.why
        finding.at_most = entry.at_most or 0.0
        if finding.unchecked:
            problems.append(
                f"the exceptions file lists {listed}, which nothing judges: "
                f"{finding.unchecked}: remove it from the list"
            )
        elif not finding.over:
            problems.append(
                f"the exceptions file lists {listed}, which is {finding.ratio:.3g} "
                "of its figure: remove it from the list"
            )
        elif entry.at_most is None or finding.ratio > entry.at_most:
            problems.append(
                f"{listed} is {finding.ratio:.3g} of its figure, more than the "
                f"{entry.at_most or 0:g} that the exceptions file accepts: "
                f"{describe(devices[listed], finding)}"
            )
    for device in report.devices:
        for finding in of(device):
            if finding.over and finding.item not in known:
                problems.append(
                    f"{finding.item} is over its figure, which the exceptions file "
                    f"doesn't list on {report.pdk}: {describe(device, finding)}"
                )
    return problems


def judge(
    report: _Report,
    target: str,
    no_check: str,
    known: Mapping[str, listing.Entry],
    taken: listing.Taken | None = None,
) -> list[str]:
    """What fails `report`, which `target`'s action wrote, from the report
    alone: its target's opt-out (`no_check`, why the electromigration
    check's `unchecked` entry, which it follows, says that the check has
    nothing to read), no concern of its own where the block has no MOSFET
    (`SUBJECT`), which must else say what the spec declares, failing it
    whatever was measured, and a listed finding is stale where the check
    measures nothing (`pool_reading.opt_out_verdict`); what kept the check
    from measuring (`error`); what the target takes of Ledare's estimates of
    the figures (`as_taken`), where nothing rests on them without a MOSFET;
    and a shortfall must be what `known` lists, the target's entries of
    `known_violations` for the check (`known_problems`). It marks `report`
    as the target sees it: unchecked for the opt-out's reason, and each
    listed finding with its entry."""
    verdict = pool_reading.opt_out_verdict(
        report,
        CHECK,
        READS,
        target=target,
        no_check=no_check,
        listed=sorted(known),
        absent="" if report.mosfets else SUBJECT,
        unanswered=report.unanswered,
    )
    taken = taken or listing.Taken({}, {}, {})
    if verdict is not None:
        # Without a MOSFET, nothing rests on an estimate either.
        return verdict + ([] if report.mosfets else as_taken(report, taken))
    if report.error:
        return [report.error]
    problems = as_taken(report, taken)
    return problems + known_problems(report, known)


def at_most(finding: _Finding) -> float:
    """What an entry accepts of `finding`: its ratio and two of its
    tolerances, as fractions of its figure, rounded up to a hundredth, so
    that two solutions of the analysis, each a tolerance from the exact
    value, fail no test, as the voltage test's entries stand
    (signoff/voltages/voltages_reading.py's `at_most`)."""
    margin = 2 * (finding.value - finding.beyond_v) / finding.limit
    return math.ceil(round((finding.ratio + margin) * 100, 6)) / 100


def to_list(
    report: _Report, known: Mapping[str, listing.Entry], target: str = ""
) -> str:
    """What the target would list to accept every finding over its figure
    that `known` doesn't accept, by item, with `at_most` (`at_most`): new
    items ready to paste as a `guideline_decline` for `hot_carriers` in its
    exceptions file (scoped to `target` when given, so pasting into a shared
    file doesn't collide with sibling targets), and already-listed items
    whose `at_most` is exceeded under a separate update header; "" where
    there is none."""
    new_items: list[str] = []
    update_items: list[str] = []
    for finding in findings(report):
        if not finding.over:
            continue
        item_line = f'  item {{ name: "{finding.item}" at_most: {at_most(finding):g} }}'
        if finding.item not in known:
            new_items.append(item_line)
        elif finding.ratio > (known[finding.item].at_most or 0):
            update_items.append(f'{item_line}  # listed: "{known[finding.item].why}"')
    if not new_items and not update_items:
        return ""
    lines: list[str] = []
    if new_items:
        target_line = [f'  target: "{target}"'] if target else []
        lines += [
            f"To accept them on {report.pdk}, in the target's exceptions file:",
            "guideline_decline {",
            f'  check: "{CHECK}"',
            f'  pdk: "{report.pdk}"',
            *target_line,
            '  why: "<why>"',
            *new_items,
            "}",
        ]
    if update_items:
        lines.append(f"To update existing items for {CHECK} on {report.pdk}:")
        lines += update_items
    return "\n".join(lines)


def applied(report: _Report) -> tuple[float, float]:
    """The fraction of the most |V_DS| and the current a square that hold
    `report`'s findings: the target's own where its test recorded them
    (`own_figures`), else the estimates'."""
    fraction, per_square = report.fraction, report.na_per_square
    own = {figure.estimate: figure.figure for figure in report.own_figures}
    for estimate in report.estimated:
        if estimate.estimate in own:
            if estimate.field == CURRENT_FIELD:
                per_square = own[estimate.estimate]
            else:
                fraction = own[estimate.estimate]
    return fraction, per_square


def summary(report: _Report) -> str:
    """What `report` says, for people: each MOSFET at its least length
    against the figures, a guideline's where the PDK states it so, and
    every finding over them."""
    head = f"Hot carriers of {report.cell} on {report.pdk}"
    if report.unchecked:
        return f"{head}: unchecked: {report.unchecked}"
    if report.error:
        return f"{head}: not measured: {report.error}"
    source = report.source + (", a guideline" if report.guideline else "")
    lines = [f"{head}, held to {source}"]
    if not report.mosfets:
        lines.append("  No MOSFET")
        return "\n".join(lines)
    own = {figure.estimate: figure for figure in report.own_figures}
    fraction, per_square = applied(report)
    if fraction:
        lines.append(
            f"  A least-length MOSFET is stressed where it conducts at a |V_DS| "
            f"above {fraction:g} of its class's most"
        )
    if per_square:
        lines.append(
            f"  It conducts at {per_square:g} nA a square of its "
            "channel or more, in the direction of its V_DS"
        )
    for e in report.estimated:
        if e.estimate in own:
            figure = own[e.estimate]
            lines.append(
                f"  against the block's own figure, {figure.figure:g} {figure.unit}, "
                f"in place of {e.firmness}, {figure.estimated:g} {figure.unit} "
                f"({e.basis}: {e.source}): {figure.why}"
            )
        else:
            lines.append(
                f"  against {e.firmness} ({e.basis}: {e.source}), as {e.missing}"
            )
    states = ", ".join(report.states) or "none"
    switching = ", ".join(report.activities) or "none"
    lines.append(
        f"  At the DC states {states} and over the activities {switching}"
        + (f", at {report.conditions}" if report.conditions else "")
    )
    lines.append(
        "  Stated aging-critical: " + ", ".join(report.aging_critical)
        if report.aging_critical
        else "  No device stated aging-critical"
    )
    lines.append(
        f"  {len(report.devices)} of {report.mosfets} MOSFETs at their classes' "
        f"least lengths, {report.longer} longer" + (":" if report.devices else "")
    )
    for device in report.devices:
        lines += [f"    {describe(device, finding)}" for finding in of(device)]
    over = [f for f in findings(report) if f.over]
    lines.append(f"  {len(over)} finding{'' if len(over) == 1 else 's'} over a figure")
    for finding in over:
        accepted = (
            f"; known, at most {finding.at_most:g}: {finding.known}"
            if finding.known
            else ""
        )
        lines.append(f"    {finding.item}{accepted}")
    return "\n".join(lines)
