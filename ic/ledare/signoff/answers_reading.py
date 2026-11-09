"""The tests of a block's layout's checks whose verdicts read the PDK's
sign-off answers, its catalogue (ic/ledare/pdk/signoff.py's `load`): DRC's,
which tells a hazard's rules from DRC's own by the PDK's answers, and the
sign-off checks', which prints their answers' sources. Each reads the
report that its check's action wrote and judges it by what the block
lists, as the other checks' tests do in ic/ledare/signoff/reading.py, a
program that contains none of this one, so that a new hazard, or an edit
of a message of the sign-off file, reruns these tests alone of a
layout's checks', and no action's program contains either
(decisions/verification.md, "The tests of a layout's checks whose
verdicts read the PDK's sign-off answers have a program of their own,
..."). Its name says what its verdicts read, the answers, as a
`<check>_reading.py` names the check that it judges.

    answers_reading drc --report=<rlocation> --files=<rlocation>
        [--known=drc|<rule>||<why> ...] [--known=antenna|<rule>||<why> ...]
    answers_reading signoff --report=<rlocation>
        [--known=tap_distance|<device>|<at_most>|<why> ...]
        [--known=well_bias|<device>||<why> ...]
        [--declined-estimate=<estimate>|<why> ...]
        [--estimate-override=<pdk>|<estimate>|<why> ...]
        [--estimate-figure=<pdk>|<estimate>|<figure>|<value> ...]

`drc` reads the report of DRC (ic/ledare/signoff/drc/drc_check.py's
`drc-report`), and each test judges its report by what the target lists,
`known_violations`, in lines that name each check (ic/ledare/listing.py),
each item as the test's failures name it. `drc` reads `drc`, the rules of
the decks that DRC's action runs, each by its name in its deck's report
("M1.1") or Magic's description of it, and, under its own key, each
hazard of the catalogue that the PDK answers by a deck (`antenna`), whose
rules it tells from DRC's own by the PDK's answer, from the PDK's sign-off
file, which it loads itself (`signoff.load`, `drc_problems`). `signoff`
judges the report of the sign-off checks' action
(ic/ledare/signoff/main.py) by what the target lists for each
hazard that they answer, by a device, "XC:M3" for one of the block placed
as XC: `tap_distance` with the worst ratio to the PDK's figure that it
accepts, `well_bias`, a rule that states none, without
(`signoff_problems`), and what the target takes of Ledare's estimates
that the checks held where the PDK gives no figure, which the report names
(`SignoffReport.estimated`): a decline leaves its hazard unjudged, an
override holds each of its items to the target's own figure, and either is
refused where the check held nothing to the estimate (`as_taken`). Each prints what its report says, and writes it as
textproto to Bazel's undeclared outputs, with KLayout's DRC report, and
fails if the layout doesn't pass.

The tests name their files and get their arguments as reading.py's do
(report_files.py).
"""

from __future__ import annotations

import argparse
import math
import shutil
import sys
from collections.abc import Collection, Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path

from ic.ledare import arguments, listing
from ic.ledare.layout import cell_pb2
from ic.ledare.pdk import estimated_figure_pb2, pdk_pb2, signoff_pb2
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.pdk import signoff as signoff_lib
from ic.ledare.signoff import catalogue, report_pb2, verification_pb2
from ic.ledare.signoff.drc import klayout_report
from ic.ledare.signoff.guidelines import guidelines
from ic.ledare.signoff.report_files import (
    read_report,
    runfile,
    undeclared_outputs,
    write_report,
)


def _corners(rect: cell_pb2.Rect) -> str:
    return (
        f"({rect.x0 / 1000:g}, {rect.y0 / 1000:g}) to "
        f"({rect.x1 / 1000:g}, {rect.y1 / 1000:g}) um"
    )


def describe_antenna(violation: verification_pb2.AntennaViolation) -> str:
    """A violation of Magic's antenna check, for people: where the gate is,
    Magic's ratio and limit on the plane and their ratio, the node's
    figure, and a rectangle of a gate and one of the antenna, in um: "X1:
    a gate at (-0.075, 0.44) to (0.075, 0.86) um, 3439.94 > 400, 8.6 of
    its limit, by metal1 at (...)"."""
    return (
        f"{violation.cell}: a gate at {_corners(violation.gate)}, "
        f"{violation.ratio:g} > {violation.limit:g}, "
        f"{violation.figure:.3g} of its limit, by {violation.plane} at "
        f"{_corners(violation.antenna)}"
    )


# The key of DRC's own rules in `known_violations` (`CHECKS` in
# ic/ledare/listing.bzl): those of no hazard that a deck answers, each of
# which has the key of its field of the catalogue (`antenna`).
DRC = "drc"

# The sign-off checks of a rule whose finding's value is how many of what
# it counts its item names, by what that is, which a decline pins as their
# exact count (`at_most`), as the redundant cuts' pins its stated single
# cuts': the U-shaped diffusion's Us.
COUNTED = {"u_shaped_diffusion": "U"}


def drc_item(rule: verification_pb2.DrcRule) -> str:
    """A rule of DRC's decks as `known_violations` lists it, and this test
    prints it: its name in its deck's report, a KLayout deck's category
    ("M1.1", "ANT.16_i_ANT.2"), or, of a deck that names its rules by
    description alone, Magic's, the description ("Antenna violation
    detected at plane metal1")."""
    return rule.name or rule.description


def _deck(deck: verification_pb2.DrcDeck) -> str:
    """A deck that ran, for people: its kind and its file or style,
    "klayout_drc gf180mcu.drc"."""
    return f"{pdk_pb2.DeckRules.Deck.Name(deck.kind).lower()} {deck.deck}"


@dataclass(frozen=True)
class DrcFinding:
    """A rule of a deck that DRC's action ran that found violations, by the
    key that lists it, `drc` or a hazard's, and its item."""

    key: str
    item: str
    rule: verification_pb2.DrcRule
    deck: str


def drc_finding(
    answers: signoff_pb2.Signoff,
    deck: verification_pb2.DrcDeck,
    rule: verification_pb2.DrcRule,
) -> DrcFinding:
    """`rule` of `deck`, under the key that lists it: the hazard whose
    answer by a deck in `answers`, the PDK's whole catalogue
    (`signoff.load`), claims it (`catalogue.claims`), or `drc`. Raises
    ValueError for a rule that two answers claim, which a descriptor's test
    refuses (`catalogue.unanswered`)."""
    keys = [
        hazard
        for hazard, answer in catalogue.decked(answers).items()
        if catalogue.claims(answer, deck.kind, rule.name)
    ]
    if len(keys) > 1:
        raise ValueError(
            f"the answers to {' and '.join(keys)} each claim {drc_item(rule)}"
        )
    return DrcFinding(keys[0] if keys else DRC, drc_item(rule), rule, _deck(deck))


def drc_findings(
    report: verification_pb2.DrcReport, answers: signoff_pb2.Signoff
) -> list[DrcFinding]:
    """Each rule of `report` that found violations, by deck, under the key
    that lists it (`drc_finding`)."""
    return [
        drc_finding(answers, deck, rule)
        for deck in report.decks
        for rule in deck.rules
        if rule.violations
    ]


def drc_problems(
    report: verification_pb2.DrcReport,
    answers: signoff_pb2.Signoff,
    listed: Mapping[str, Mapping[str, listing.Entry]],
    checked: Collection[str] = (),
) -> dict[str, list[str]]:
    """What fails DRC's report of a layout by what its target lists for
    `drc` and for the hazards that a deck answers, `listed`, by key and
    item, by the key whose check it fails, so that the DRC test and the
    sign-off table, which gives each key a line, read one verdict: a rule
    that fails and that the target doesn't list under its key, its key's
    (`drc_findings`), which says under which where the target lists it
    under another; and a listed one that doesn't fail: of a hazard that the
    PDK's whole catalogue, `answers`, answers by no deck, of another key,
    that no longer
    fails, or that names no rule of the decks. `checked` is every rule that
    a deck checked, by name, where its report lists them (a KLayout deck's
    categories), by which a rule that no longer fails is told from one
    that names none; Magic names its rules by description, and only those
    that fail; each the key's that lists it. A report whose decks' rules
    don't count its violations is refused too, as DRC's (`DRC`)."""
    decked = catalogue.decked(answers)
    found = drc_findings(report, answers)
    problems: dict[str, list[str]] = {}

    def fails(key: str, problem: str) -> None:
        problems.setdefault(key, []).append(problem)

    counted = sum(finding.rule.violations for finding in found)
    if counted != report.violations:
        fails(
            DRC,
            f"the report counts {report.violations} violation(s), but its decks' "
            f"rules {counted}",
        )
    failing = {(finding.key, finding.item) for finding in found}
    keys = {finding.item: finding.key for finding in found}

    def whose(key: str) -> str:
        if key == DRC:
            return f"{DRC}'s, a rule of no hazard that a deck answers on {report.pdk}"
        return f"{key}'s, as {report.pdk}'s answer to {key} claims it"

    for finding in found:
        if finding.item in listed.get(finding.key, {}):
            continue
        elsewhere = sorted(
            key for key, items in listed.items() if finding.item in items
        )
        if elsewhere:
            fails(
                finding.key,
                f"known_violations lists {finding.item} for {', '.join(elsewhere)}, "
                f"but it is {whose(finding.key)}: list it under {finding.key}",
            )
        else:
            fails(
                finding.key,
                f"{finding.item} fails, {finding.rule.violations} violation(s) of "
                f"{finding.deck}, which known_violations doesn't list for "
                f"{finding.key} on {report.pdk}",
            )
    # Of a rule that doesn't fail, the key that names it, where the PDK's
    # answers name their rules (a KLayout deck's), and else DRC's, where a
    # deck checked it.
    named = {rule: hazard for hazard, answer in decked.items() for rule in answer.rules}
    unnamed = any(
        deck.kind in catalogue.UNNAMED | catalogue.WHOLE for deck in report.decks
    )
    for key, items in sorted(listed.items()):
        for item in sorted(items):
            lists = f"known_violations lists {item} for {key}"
            if (key, item) in failing:
                continue
            if item in keys and item not in listed.get(keys[item], {}):
                # It fails under another key, which doesn't list it: the
                # failing rule says where it belongs.
                continue
            owner = keys.get(item) or named.get(item, DRC if item in checked else None)
            if key != DRC and key not in decked:
                fails(
                    key,
                    f"{lists}, but {report.pdk} answers {key} by no deck that "
                    "DRC's action runs, so the DRC test doesn't check it",
                )
            elif item in keys:
                fails(
                    key,
                    f"{lists}, but it is {whose(keys[item])}, which lists it too: "
                    f"remove it from {key}",
                )
            elif owner is not None and owner != key:
                fails(
                    key,
                    f"{lists}, but it is {whose(owner)}, and it no longer fails: "
                    "remove it from the list",
                )
            elif owner is not None:
                fails(key, f"{lists}, which no longer fails: remove it from the list")
            elif unnamed:
                fails(
                    key,
                    f"{lists}, which no deck reports on {report.pdk}: it no longer "
                    "fails, or names no rule of the decks, each by its name in its "
                    "deck's report (\"M1.1\") or Magic's description of it, as this "
                    "test prints it: remove it from the list",
                )
            else:
                fails(
                    key,
                    f"{lists}, which names no rule of the decks that ran on "
                    f"{report.pdk}: {'; '.join(_deck(deck) for deck in report.decks)}",
                )
    return problems


def describe_drc_rule(
    finding: DrcFinding, known: Mapping[str, Mapping[str, listing.Entry]]
) -> str:
    """A rule that found violations, for people: how many, and its item as
    `known_violations` lists it, which starts its description, or before
    it, its key where it is a hazard's, and why the target accepts it, if
    it does: "2  M1.1 : min. metal1 width : 0.23µm; known: why",
    "1  Antenna violation detected at plane metal1 (antenna)"."""
    rule = finding.rule
    text = f"{rule.violations:6d}  "
    if rule.description.startswith(finding.item):
        text += rule.description
    else:
        text += f"{finding.item}: {rule.description}"
    if finding.key != DRC:
        text += f" ({finding.key})"
    entry = known.get(finding.key, {}).get(finding.item)
    return text + (f"; known: {entry.why}" if entry is not None else "")


def check_drc(args: argparse.Namespace, outputs: Path) -> bool:
    """The DRC test: the report that its action wrote, by what the target
    lists for `drc` and for the hazards that a deck answers, each under its
    key, which it tells by the PDK's answers, its descriptor's and its
    sign-off file's (`signoff.load`)."""
    report = read_report(verification_pb2.DrcReport, args.report)
    answers = signoff_lib.load(pdk_lib.load(report.pdk))
    known = listing.known(
        args.known, (DRC, *(hazard for hazard, _ in catalogue.hazards(answers)))
    )
    listed = {key: items for key, items in known.items() if items}
    write_report(report, outputs / "drc_report.txtpb")
    shutil.copytree(runfile(args.files), outputs / "drc", dirs_exist_ok=True)
    lyrdb = outputs / "drc" / "drc.lyrdb"
    checked = klayout_report.read_klayout_categories(lyrdb) if lyrdb.exists() else []
    print(f"DRC of {report.cell} on {report.pdk}: {report.violations} violation(s)")
    for deck in report.decks:
        kind = pdk_pb2.DeckRules.Deck.Name(deck.kind).lower()
        print(f"  {' '.join([kind, deck.deck, *deck.options])}: {deck.violations}")
        for rule in deck.rules:
            finding = drc_finding(answers, deck, rule)
            print(f"    {describe_drc_rule(finding, listed)}")
            # Magic's antenna check's, under the rule of their plane.
            for violation in deck.antennas:
                if rule.description == (
                    f"Antenna violation detected at plane {violation.plane}"
                ):
                    print(f"            {describe_antenna(violation)}")
    if report.violations and lyrdb.exists():
        print("Where each violation is: drc/drc.lyrdb in the test's outputs")
    problems = [
        problem
        for found in drc_problems(report, answers, listed, checked).values()
        for problem in found
    ]
    # The package's guideline IDs that Ledare's checks judge, the PDK's.
    matched = {item.guideline for item in answers.package_guidelines.matched_cuts}
    problems += guidelines.problems(
        report,
        guidelines.declines(getattr(args, "guideline_decline", [])),
        matched | set(answers.package_guidelines.redundant_cuts),
        matched,
        read_report(report_pb2.SignoffReport, args.signoff_report)
        if getattr(args, "signoff_report", "")
        else None,
        answers.package_guidelines.relaxed_widths,
        answers.package_guidelines.end_pads,
    )
    if problems:
        print("\nThe DRC check fails:")
        for problem in problems:
            print(f"  {problem}")
    return not problems


def describe_finding(finding: report_pb2.SignoffFinding) -> str:
    """A sign-off finding as the sign-off test prints it: the item, its worst
    value, its ratio to the figure that holds it, where it is, and what
    chose the figure: "M3: 7.890 um, 1.31 of 6 um, at (-1.18, 8.99) um;
    n-well 1.75 um from n-diffusion". Of a figure that is a least
    (`at_least`), the value's ratio to it, and the figure's to the value, by
    which an entry's `at_most` bounds it: "n-well of M7: 2.689 %, 0.90 of at
    least 3 %, the figure 1.12 of it". A check of a rule that states no
    figure has no value."""
    f = finding
    if not f.limit:
        text = f"{f.item}: breaks the rule"
    elif f.at_least:
        text = (
            f"{f.item}: {f.value:.3f} {f.unit}, {f.value / f.limit:.2f} of at least "
            f"{f.limit:g} {f.unit}, the figure {f.ratio:.2f} of it"
        )
    else:
        text = (
            f"{f.item}: {f.value:.3f} {f.unit}, {f.ratio:.2f} of {f.limit:g} {f.unit}"
        )
    if f.HasField("x_um") and f.HasField("y_um"):
        text += f", at ({f.x_um:.2f}, {f.y_um:.2f}) um"
    if f.state or f.condition:
        text += f", {' at '.join(x for x in (f.state, f.condition) if x)}"
    if f.context:
        text += f"; {f.context}"
    return text


def falls_short(finding: report_pb2.SignoffFinding) -> bool:
    """Whether a sign-off finding falls short: over its figure, or, of a
    figure that the value must exceed (`at_least`, GF180MCU's LU.7: "more
    than 3%"), at it too, unless the value may be at it (`may_equal`,
    GF180MCU's CO.6iii: a "minimum" overlap); or, of a check of a rule that
    states none, any."""
    if not finding.limit:
        return True
    if finding.at_least and not finding.may_equal:
        return finding.ratio >= 1
    return finding.ratio > 1


def signoff_problems(
    report: report_pb2.SignoffReport,
    known: Mapping[str, Mapping[str, listing.Entry]],
) -> list[str]:
    """Why the sign-off report fails, by what the target lists for each
    hazard, `known`: none where it passes. A check that couldn't measure the
    cell fails it; so does a finding that falls short unless the target lists
    its item under its hazard, within its `at_most`, and an entry that names
    nothing that falls short, as the report holds what falls short and, of
    a check that holds a figure where nothing does, its worst item alone."""
    problems: list[str] = []
    for error in report.errors:
        problems.append(f"{error.hazard} couldn't measure the cell: {error.reason}")
    short = {(f.hazard, f.item): f for f in report.findings if falls_short(f)}
    stated: dict[tuple[str, str], int] = {}
    for found in report.stated:
        key = ("redundant_cuts", found.item)
        stated[key] = stated.get(key, 0) + found.cuts
    # A statement of a cell's matched devices' least enclosures that waives
    # no cut, each statement on its own, is stale, as an entry that names
    # nothing that falls short is (`matched_cuts.stated`).
    for found in report.stated_matched_cuts:
        if found.cuts:
            continue
        where = f" of {found.path}" if found.path else ""
        devices = ", ".join(found.devices) or "no matched device"
        problems.append(
            f"matched_cuts: no_matched_enclosures{where} ({devices}) waives no "
            "cut, as its devices' cuts meet the figure without it, or are "
            "also a device's that keeps the guideline, or it names none: "
            f"remove it ({found.why})"
        )
    for (_, item), count in stated.items():
        entry = known.get("redundant_cuts", {}).get(item)
        if entry is None:
            problems.append(
                f"redundant_cuts: {item} has {count} stated single cuts; "
                f"use guideline_declines on {report.pdk}"
            )
        elif entry.at_most != count:
            problems.append(
                f"redundant_cuts: {item} has {count} stated single cuts, "
                f"not the {entry.at_most} pinned by guideline_declines"
            )
    for (hazard, item), f in short.items():
        entry = known.get(hazard, {}).get(item)
        if entry is None:
            attribute = (
                "guideline_declines"
                if hazard == "redundant_cuts"
                else "known_violations"
            )
            problems.append(
                f"{hazard}: {describe_finding(f)}, which {attribute} doesn't "
                f"list on {report.pdk}"
            )
        elif hazard in COUNTED:
            if entry.at_most != f.value:
                count = round(f.value)
                problems.append(
                    f"{hazard}: {f.item} has {count} {COUNTED[hazard]}"
                    f"{'' if count == 1 else 's'}, not the "
                    f"{'none' if entry.at_most is None else round(entry.at_most)} "
                    "pinned by guideline_declines"
                )
        elif entry.at_most is not None and f.ratio > entry.at_most:
            problems.append(
                f"{hazard}: {describe_finding(f)}, beyond the {entry.at_most:g} "
                f"that {'guideline_declines' if hazard == 'redundant_cuts' else 'known_violations'} "
                f"accepts on {report.pdk}"
            )
    for hazard, items in known.items():
        for item in items:
            if (hazard, item) not in short and (hazard, item) not in stated:
                problems.append(
                    f"{'guideline_declines' if hazard == 'redundant_cuts' else 'known_violations'} "
                    f"lists {hazard}'s {item} on {report.pdk}, "
                    "which doesn't fall short, or is nothing that the check "
                    "measures: remove it"
                )
    return problems


def as_taken(report: report_pb2.SignoffReport, taken: listing.Taken) -> list[str]:
    """`report` as the target takes Ledare's estimates that its checks held,
    `taken`, and what is wrong with what it takes: a hazard whose estimate
    it declines has its findings dropped, as nothing judges them; one whose
    estimate it gives its own figure for has each finding held to that
    figure, its ratio to it, as the action held it to the estimate's; and a
    decline or an override is refused where the check held nothing to the
    estimate, where it gives the estimate's own figure, or where no check of
    the report held the estimate at all."""
    held = {e.estimate: e.held for e in report.estimated}
    problems = listing.stale(taken, held, "sign-off", report.pdk)
    kept = []
    for finding in report.findings:
        if finding.estimate in taken.declined:
            continue
        figure = taken.figures.get(finding.estimate, {}).get("")
        if figure is not None:
            if math.isclose(figure, finding.limit, rel_tol=1e-9):
                problems.append(
                    f"the target gives {finding.estimate}'s own figure, {figure:g} "
                    f"{finding.unit}, on {report.pdk}: a block overrides an estimate "
                    "with a figure of its own, or takes it"
                )
            finding.limit = figure
            if finding.at_least:
                finding.ratio = figure / finding.value if finding.value else math.inf
            else:
                finding.ratio = finding.value / figure
        kept.append(finding)
    del report.findings[:]
    report.findings.extend(kept)
    return list(dict.fromkeys(problems))


def _estimated(
    found: estimated_figure_pb2.EstimatedFigure, taken: listing.Taken, unit: str
) -> str:
    """A figure that the check held by Ledare's estimate, for people, with
    what the target takes of it, its own figure in `unit`."""
    text = (
        f"  {found.hazard}: against {found.firmness} ({found.basis}: "
        f"{found.source}), as {found.missing}; {found.held} held"
    )
    if found.estimate in taken.declined:
        text += f"; declined: {taken.declined[found.estimate]}"
    elif found.estimate in taken.overridden:
        figure = taken.figures.get(found.estimate, {}).get("")
        own = f"{figure:g} {unit}".strip() if figure is not None else "none"
        text += f"; its own figure, {own}: {taken.overridden[found.estimate]}"
    return text


def _source(source: str, guideline: bool) -> str:
    """The line under a hazard's finding that names its figure's source."""
    return f"    ({source}{', a guideline' if guideline else ''})"


def signoff_summary(
    report: report_pb2.SignoffReport,
    known: Mapping[str, Mapping[str, listing.Entry]],
    answers: signoff_pb2.Signoff,
    declined: Collection[str] = (),
) -> str:
    """What the sign-off report says: by hazard, in the catalogue's order,
    each finding, with what the target lists of it, or, of a check that ran
    and found nothing, that none falls short, with the source of its answer
    in `answers`, the report's PDK's whole catalogue (`signoff.load`), or,
    of a hazard of `declined`, whose estimate the target declines, that it
    is; then each hazard that the PDK answers as unchecked, with its
    reason."""
    lines = [f"Sign-off of {report.cell} on {report.pdk}:"]
    for error in report.errors:
        lines.append(f"  {error.hazard}: couldn't measure the cell: {error.reason}")
    for hazard, answer in catalogue.hazards(answers):
        found = [f for f in report.findings if f.hazard == hazard]
        for f in found:
            line = f"  {f.hazard}: {describe_finding(f)}"
            entry = known.get(f.hazard, {}).get(f.item)
            if entry is not None:
                at_most = (
                    f", at most {entry.at_most:g}" if entry.at_most is not None else ""
                )
                line += f"; known{at_most}: {entry.why}"
            lines.append(line)
            if f.source:
                lines.append(_source(f.source, f.guideline))
        if not found and hazard in report.checked:
            lines.append(
                f"  {hazard}: declined"
                if hazard in declined
                else f"  {hazard}: none falls short"
            )
            if answer is not None and answer.source:
                lines.append(_source(answer.source, answer.guideline))
    for u in report.unchecked:
        lines.append(f"  {u.hazard}: unchecked: {u.reason}")
    return "\n".join(lines)


def check_signoff(args: argparse.Namespace, outputs: Path) -> bool:
    """The sign-off test: the report of the sign-off checks' action, by what
    the target lists for each hazard of the catalogue that the action's
    checks answer, with the sources of the report's PDK's answers, its
    descriptor's and its sign-off file's, which it loads itself
    (`signoff.load`)."""
    report = read_report(report_pb2.SignoffReport, args.report)
    taken = listing.taken(
        args.declined_estimate, args.estimate_override, args.estimate_figure, report.pdk
    )
    answers = signoff_lib.load(pdk_lib.load(report.pdk))
    known = {
        hazard: items
        for hazard, items in listing.known(
            args.known, [hazard for hazard, _ in catalogue.hazards(answers)]
        ).items()
        if items
    }
    write_report(report, outputs / "signoff_report.txtpb")
    units = {f.estimate: f.unit for f in report.findings if f.estimate}
    taking = as_taken(report, taken)
    declined = {e.hazard for e in report.estimated if e.estimate in taken.declined}
    print(signoff_summary(report, known, answers, declined))
    for found in report.estimated:
        print(_estimated(found, taken, units.get(found.estimate, "")))
    problems = taking + signoff_problems(report, known)
    if problems:
        print("\nThe sign-off check fails:")
        for problem in problems:
            print(f"  {problem}")
    return not problems


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(
        description="Judges a check of a block's layout by its report, of the "
        "checks whose verdicts read the PDK's sign-off answers."
    )
    commands = parser.add_subparsers(dest="command", required=True)
    drc = commands.add_parser("drc")
    signoff = commands.add_parser("signoff")
    for command in (drc, signoff):
        command.add_argument("--report", required=True)
    # The directory of KLayout's report of where each violation is, which
    # the test copies to its outputs, for people, and reads the deck's
    # rules from.
    drc.add_argument("--files", required=True)
    drc.add_argument(
        "--known",
        action="append",
        default=[],
        help="drc|<rule>||<why>, or <hazard>|<rule>||<why> of a hazard that a "
        "deck answers, antenna|<rule>||<why>",
    )
    drc.add_argument("--guideline-decline", action="append", default=[])
    drc.add_argument("--signoff-report")
    signoff.add_argument(
        "--known",
        action="append",
        default=[],
        help="<hazard>|<item>|<at_most>|<why>: tap_distance|<device>|<at_most>|<why> "
        "or well_bias|<device>||<why>",
    )
    signoff.add_argument(
        "--declined-estimate", action="append", default=[], help="<estimate>|<why>"
    )
    signoff.add_argument(
        "--estimate-override",
        action="append",
        default=[],
        help="<pdk>|<estimate>|<why>",
    )
    signoff.add_argument(
        "--estimate-figure",
        action="append",
        default=[],
        help="<pdk>|<estimate>|<figure>|<value>",
    )
    # A file of arguments, one a line, is named by its path in the runfiles.
    args = arguments.parse(parser, argv)
    check = {"drc": check_drc, "signoff": check_signoff}
    return 0 if check[args.command](args, undeclared_outputs()) else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
