"""The poly checks' tests' verdict on their reports, from a report alone
(`judge`): its target's opt-out, the electromigration check's, which it
follows, which must say what the spec declares where the block has what the
check holds (signoff/pool_reading.py's `opt_out_verdict`, as the other
checks that read the electromigration check's pool hold it); what kept the
check from measuring (`error`); what the target takes of Ledare's estimates
of the figures, a decline, whose nets nothing then judges, or its own
figure, which holds each net in the estimate's place (`as_taken`); and a net
whose poly is over its figure that the target's `known_violations` doesn't
list for the check, or more over it than the entry accepts, and an entry
that no longer falls short or names no net that the check measures
(`known_problems`), each item a net, "vdd" or "X1/mid"; and the report for
people (`summary`). It judges both hazards alike, `poly_currents` and the
guideline beside it, `narrow_poly`, each by its own key, whose report its
own action writes. Apart from the actions' programs, poly_currents_main.py
and signoff/narrow_poly_main.py, so that an edit of how the tests judge
reruns no action (decisions/verification.md, "No action's program contains a
test's judging code")."""

from __future__ import annotations

import math
from collections.abc import Mapping

from ledare import listing
from ledare.signoff import holding, pool_reading
from ledare.signoff.electromigration import ties
from ledare.signoff.holding import MA_PER_UM, tolerance
from ledare.signoff.poly_currents import poly_currents_report_pb2
from ledare.sim.tolerances import STATIC_RELTOL

# The keys that name the checks in `known_violations` and `unchecked`
# (ledare/listing.bzl, `CHECKS`), the hazards' fields of `Signoff`: the
# current per um of a run of poly's width, and the guideline beside it,
# the width of a run whose DC drop is critical, which the same code holds
# in an action and a test of their own.
CHECK = "poly_currents"
NARROW = "narrow_poly"

# Each check, for people, as its test and its failures name it.
NAMES = {CHECK: "poly current", NARROW: "narrow poly"}

# What the check reads at the DC states that the spec declares, as its
# opt-out's problem says.
READS = "its poly's currents"

# What the check holds, as its failures name it: a cell without it has
# nothing at risk, and its test needs no opt-out
# (signoff/pool_reading.py's `opt_out_problem`).
SUBJECT = "poly"

# A width that is the figure's, on the grid, isn't narrower than it, and a
# drop at the figure is critical: the action's rule (poly_currents.py).
_EXACT = 1e-9

# The field of `narrow_poly`'s answer that its drop figure is, as an
# estimate's fill names it (`EstimatedFigure.field`).
DROP_FIELD = "drop"

_Report = poly_currents_report_pb2.PolyCurrentsReport
_Net = poly_currents_report_pb2.PolyNet
_Run = poly_currents_report_pb2.PolyRun


def describe_run(run: _Run) -> str:
    """A run of poly's worst cross-section, and where, and its worst drop,
    for people."""
    instance = f", in {run.instance} ({run.instance_net})" if run.instance else ""
    text = (
        f"{run.ma_per_um * 1e3:.4g} uA/um ({run.ma * 1e3:.4g} uA across "
        f"{run.width_um:.4g} um, {run.narrowest_um:.4g} um at its narrowest) "
        f"at ({run.x_um:.4g}, {run.y_um:.4g}) um{instance}; {run.state} at "
        f"{run.condition}, {run.resistances} resistances, {run.exit}"
    )
    if run.drop_state:
        text += (
            f"; a drop of {run.drop_mv * 1e3:.4g} uV between its ends, "
            f"{run.drop_state} at {run.drop_condition}, {run.drop_resistances} "
            "resistances"
        )
    return text


def describe(net: _Net, check: str) -> str:
    """A net's worst run against its figure, for people."""
    worst = net.runs[0]
    if check == NARROW:
        if not worst.critical:
            against = "no run whose drop is critical"
        elif net.over:
            against = (
                f"{net.ratio:.3g}: {worst.narrowest_um:.4g} um, narrower than "
                f"{net.limit:.4g} um"
            )
        else:
            against = (
                f"{net.ratio:.3g}: {worst.narrowest_um:.4g} um, at least "
                f"{net.limit:.4g} um"
            )
    else:
        against = f"{net.ratio:.3g} of {net.limit * 1e3:.4g} uA/um"
    return f"{net.item}, {against}: {describe_run(worst)}"


def judged_of(run: poly_currents_report_pb2.PolyRun) -> tuple[float, float]:
    """The figures that a run's verdicts read, its current per um and its
    drop: those that the check judged, which the report gives apart where
    the run names a cross-section or a state among tied ones
    (`judged_ma_per_um`; poly.py's `Run.judged`), else its own."""
    return (
        run.judged_ma_per_um if run.HasField("judged_ma_per_um") else run.ma_per_um,
        run.judged_drop_mv if run.HasField("judged_drop_mv") else run.drop_mv,
    )


def _rated(report: _Report, check: str, limit: float, drop_mv: float) -> None:
    """Holds each net of `report` to `limit`, the figure that the target
    takes in the estimate's place, and `narrow_poly`'s to `drop_mv` too,
    as the action held them (poly_currents.py's `held`): each run's ratio,
    whether its drop is critical and whether it is over, the worst first."""
    for net in report.nets:
        net.limit = limit
        for run in net.runs:
            ma_per_um, drop = judged_of(run)
            if check == NARROW:
                run.ratio = limit / run.narrowest_um
                run.critical = drop >= drop_mv * (1 - _EXACT)
                run.over = run.critical and run.ratio > 1 + _EXACT
            else:
                beyond = ma_per_um - tolerance(STATIC_RELTOL, MA_PER_UM, ma_per_um)
                holds = holding.held(ma_per_um, limit, beyond)
                run.ratio, run.over = holds.ratio, holds.over
        if check == NARROW:
            ordered = sorted(net.runs, key=lambda r: (not r.critical, -r.ratio))
        elif any(math.isnan(r.ratio) for r in net.runs):
            # A NaN orders against none: the whole net as base's sort, and
            # the action's (poly_currents.py's `listed`), listed it.
            ordered = sorted(net.runs, key=lambda r: -r.ratio)
        else:
            # The over first, then the rest, each from the worst down, the
            # first of tied ones in the report's order first, as the action
            # listed them (poly_currents.py's `listed`).
            ratios = [r.ratio for r in net.runs]
            finite = [abs(r) for r in ratios if math.isfinite(r)]
            zero = ties.noise(max(finite, default=0.0))
            ordered = [
                net.runs[k]
                for over in (True, False)
                for k in ties.ordered(
                    [k for k, r in enumerate(net.runs) if r.over == over], ratios, zero
                )
            ]
        copies = [type(r)() for r in ordered]
        for copy, run in zip(copies, ordered):
            copy.CopyFrom(run)
        del net.runs[:]
        net.runs.extend(copies)
        held = [r for r in net.runs if r.critical or check != NARROW]
        net.ratio = max((r.ratio for r in held), default=0.0)
        net.over = any(r.over for r in net.runs)


def as_taken(report: _Report, taken: listing.Taken, check: str = CHECK) -> list[str]:
    """`report`, of `check`, as the target takes Ledare's estimates of its
    figures, `taken`, and what is wrong with what it takes: where it
    declines one, its nets are dropped, as nothing judges them; where it
    gives its own figure, the hazard's in the estimate's unit (a current per
    um, a multiple of the poly layer's least width) or `narrow_poly`'s drop
    in mV, each net is held to it, as the action held it to the estimate's
    (`_rated`); and a decline or an override is refused where the check
    held nothing to the estimate, where it gives the estimate's own figure,
    or where the report has no such estimate."""
    held = {e.estimate: e.held for e in report.estimated}
    problems = listing.stale(taken, held, NAMES[check], report.pdk)
    if any(e.estimate in taken.declined for e in report.estimated):
        del report.nets[:]
        return list(dict.fromkeys(problems))
    limit = report.nets[0].limit if report.nets else 0.0
    drop_mv = report.drop_limit_mv
    given = False
    for found in report.estimated:
        figure = taken.figures.get(found.estimate, {}).get("")
        if figure is None:
            continue
        given = True
        if found.field == DROP_FIELD:
            mine, unit, drop_mv = drop_mv, "mV", figure
        elif check == NARROW:
            mine, unit = limit / (report.least_um or 1), "times the least"
            limit = figure * report.least_um
        else:
            mine, unit, limit = limit, "mA per um", figure
        if math.isclose(figure, mine, rel_tol=1e-9):
            problems.append(
                f"the target gives {found.estimate}'s own figure, {figure:g} "
                f"{unit}, on {report.pdk}: a block overrides an estimate with a "
                "figure of its own, or takes it"
            )
    if given:
        report.drop_limit_mv = drop_mv
        _rated(report, check, limit, drop_mv)
    return list(dict.fromkeys(problems))


def known_problems(
    report: _Report, known: Mapping[str, listing.Entry], check: str = CHECK
) -> list[str]:
    """What fails `report`, of `check` (`CHECK` or `NARROW`), by what
    `known` lists, by item: a net over its figure that it doesn't list, or
    more over it than the entry accepts; and an entry of a net that is
    within its figure, or that the report doesn't have. Marks each listed
    net in `report` with its entry."""
    problems: list[str] = []
    found = {net.item: net for net in report.nets}
    for listed, entry in sorted(known.items()):
        net = found.get(listed)
        if net is None:
            problems.append(
                f"known_violations lists {listed}, whose poly the {NAMES[check]} "
                f"check doesn't measure a DC current in, in {report.cell} on "
                f"{report.pdk}"
            )
            continue
        net.known = entry.why
        net.at_most = entry.at_most or 0.0
        if not net.over:
            problems.append(
                f"known_violations lists {listed}, which is {net.ratio:.3g} of "
                "its figure: remove it from the list"
            )
        elif entry.at_most is None or net.ratio > entry.at_most:
            problems.append(
                f"{listed} is {net.ratio:.3g} of its figure, more than the "
                f"{entry.at_most or 0:g} that known_violations accepts: "
                f"{describe(net, check)}"
            )
    for net in report.nets:
        if net.over and net.item not in known:
            problems.append(
                f"{net.item}'s poly is over its figure, which known_violations "
                f"doesn't list on {report.pdk}: {describe(net, check)}"
            )
    return problems


def judge(
    report: _Report,
    target: str,
    no_check: str,
    known: Mapping[str, listing.Entry],
    check: str = CHECK,
    taken: listing.Taken | None = None,
) -> list[str]:
    """What fails `report`, which `target`'s action of `check` (`CHECK` or
    `NARROW`) wrote, from the report alone: its target's opt-out
    (`no_check`, why the electromigration check's `unchecked` entry, which
    it follows, says that the check has nothing to read), no concern of its
    own where the cell has no poly (`SUBJECT`), which must else say what the
    spec declares, failing it whatever was measured, and a listed net is
    stale where the check measures nothing (`pool_reading.opt_out_verdict`);
    what kept the check from measuring (`error`); what the target takes of
    Ledare's estimate of the figure (`as_taken`), where nothing rests on it
    without poly; and a shortfall must be what `known` lists, the target's
    entries of `known_violations` for the check (`known_problems`). It marks
    `report` as the target sees it: unchecked for the opt-out's reason, and
    each listed net with its entry."""
    verdict = pool_reading.opt_out_verdict(
        report,
        check,
        READS,
        target=target,
        no_check=no_check,
        listed=sorted(known),
        absent="" if report.poly_shapes else SUBJECT,
        unanswered=report.unanswered,
    )
    taken = taken or listing.Taken({}, {}, {})
    if verdict is not None:
        # Without poly, nothing rests on an estimate either.
        return verdict + ([] if report.poly_shapes else as_taken(report, taken, check))
    if report.error:
        return [report.error]
    problems = as_taken(report, taken, check)
    return problems + known_problems(report, known, check)


def summary(report: _Report, check: str = CHECK) -> str:
    """What `report`, of `check`, says, for people: each net's worst run of
    poly at the DC states against its figure, a guideline's where the PDK
    states it so, every run over it, and why no activity is read."""
    head = f"{NAMES[check].capitalize()} of {report.cell} on {report.pdk}"
    if report.unchecked:
        return f"{head}: unchecked: {report.unchecked}"
    if report.error:
        return f"{head}: not measured: {report.error}"
    source = report.source + (", a guideline" if report.guideline else "")
    lines = [f"{head}, held to {source}"]
    if not report.poly_shapes:
        lines.append("  No poly")
        return "\n".join(lines)
    if check == NARROW:
        lines.append(
            f"  A run's drop is critical at {report.drop_limit_mv:g} mV or more"
        )
    lines.append(
        f"  Poly at {report.poly_typical_ohms:g} ohms a square, "
        f"{report.poly_high_ohms:g} high and {report.poly_low_ohms:g} low"
    )
    lines += [
        f"  against {e.firmness} ({e.basis}: {e.source}), as {e.missing}"
        for e in report.estimated
    ]
    states = ", ".join(report.states) or "none, as its spec declares none"
    lines.append(
        f"  At the DC states, {states}"
        + (f", at {report.conditions}" if report.states else "")
        + (", each net's worst run of poly:" if report.nets else "")
    )
    if report.states and not report.nets:
        lines.append("    No run of poly carries a DC current")
    lines += [f"    {describe(net, check)}" for net in report.nets]
    over = [net for net in report.nets if net.over]
    lines.append(f"  {len(over)} net{'' if len(over) == 1 else 's'} over the figure")
    for net in over:
        accepted = f"; known, at most {net.at_most:g}: {net.known}" if net.known else ""
        lines.append(f"    {net.item}{accepted}:")
        lines += [f"      {r.ratio:.3g}: {describe_run(r)}" for r in net.runs if r.over]
    if report.activities:
        lines.append(
            f"  The activities {', '.join(report.activities)}: unchecked: "
            f"{report.activities_unchecked}"
        )
    return "\n".join(lines)
