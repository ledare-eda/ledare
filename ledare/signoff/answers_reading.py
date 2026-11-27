"""The tests of a block's layout's checks whose verdicts read the PDK's
sign-off answers, its catalogue (ledare/pdk/signoff.py's `load`): DRC's,
which tells a hazard's rules from DRC's own by the PDK's answers, and the
sign-off checks', which prints their answers' sources. Each reads the
report that its check's action wrote and judges it by what the block
lists, as the other checks' tests do in ledare/signoff/reading.py, a
program that contains none of this one, so that a new hazard, or an edit
of a message of the sign-off file, reruns these tests alone of a
layout's checks', and no action's program contains either
(decisions/verification.md, "The tests of a layout's checks whose
verdicts read the PDK's sign-off answers have a program of their own,
..."). Its name says what its verdicts read, the answers, as a
`<check>_reading.py` names the check that it judges.

    answers_reading drc --report=<rlocation> --files=<rlocation>
        [--listed=drc|<rlocation> ...] [--listed=antenna|<rlocation> ...]
        [--listed-guidelines=<rlocation> ...]
    answers_reading signoff --report=<rlocation>
        [--listed=<hazard>|<rlocation> ...]
        [--declined-estimate=<estimate>|<why> ...]
        [--estimate-override=<pdk>|<estimate>|<why> ...]
        [--estimate-figure=<pdk>|<estimate>|<figure>|<value> ...]

`drc` reads the report of DRC (the adapter of its action,
ledare/signoff/drc/adapt.rs), and each test judges its report by what the target lists,
`known_violations`, in lines that name each check (ledare/listing.py),
each item as the test's failures name it. `drc` reads `drc`, the rules of
the decks that DRC's action runs, each by its name in its deck's report
("M1.1") or Magic's description of it, and, under its own key, each
hazard of the catalogue that the PDK answers by a deck (`antenna`), whose
rules it tells from DRC's own by the PDK's answer, from the PDK's sign-off
file, which it loads itself (`signoff.load`, `drc_problems`). `signoff`
judges the report of the sign-off checks' action
(ledare/signoff/program) by what the target lists for each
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

The DRC test runs the tests' answers program instead
(ledare/signoff/answers_tests, proposals/layout_in_rust.md, step 16i-12),
which reads its command line as this module's parser reads it; this module
keeps `drc` until 16i-15 deletes it, and judges the sign-off test.

The tests name their files and get their arguments as reading.py's do
(report_files.py).

The verdicts and their words are the crate `answers_reading`'s
(answers_reading.rs), a judge's, which this gives through its binding,
`_answers_reading`, until the tests' program is Rust
(proposals/layout_in_rust.md, step 16i-15): a message crosses as the bytes
of its known fields (`listing.known_fields`), a str as its code points,
and what the target lists and takes as dicts of what they hold. What the
crate marks of a report is made here on the caller's message, in the
Python's order, and what the Python raised is raised here.
"""

from __future__ import annotations

import argparse
import shutil
import sys
from collections.abc import Collection, Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path

from ledare import arguments, listing
from ledare.pdk import estimated_figure_pb2, pdk_pb2, signoff_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import signoff as signoff_lib
from ledare.signoff import _answers_reading, catalogue, report_pb2, verification_pb2
from ledare.signoff.drc import klayout_report
from ledare.signoff.guidelines import guidelines
from ledare.signoff.report_files import (
    read_report,
    runfile,
    undeclared_outputs,
    write_report,
)


def _named(value: object) -> str:
    """The name of `value`'s type for a refusal's words, without a hook
    (`listing.type_name`)."""
    return listing.type_name(value)


def _exactly(value: object, kind: type, what: str) -> None:
    """A TypeError of `value`, `what`, unless it is exactly of `kind`: a
    message of another type would cross as its bytes, read as the other's,
    and a subclass's hooks would run."""
    if type(value) is not kind:
        raise TypeError(f"{what} is a {kind.__name__}, not {_named(value)}")


def _code(text: str, what: str = "a str") -> bytes:
    """`text`'s code points, as the binding takes a str: a TypeError of
    another type, a str's subclass among them."""
    _exactly(text, str, what)
    return text.encode("utf-8", "surrogatepass")


_RAISED = {
    "ValueError": ValueError,
    "OverflowError": OverflowError,
    "ZeroDivisionError": ZeroDivisionError,
}


def _raised(found: tuple) -> object:
    """The binding's value, or the error that the Python raised, by its
    class and words."""
    value, raised = found
    if raised is not None:
        cls, words = raised
        raise _RAISED[cls](words)
    return value


# The collections of names that the binding takes, as the callers give
# them; any other, a str or an iterator among them, would be read otherwise
# than the Python's `in` read it.
_NAMES = (set, frozenset, tuple, list)


def _names(names: Collection[str], what: str) -> list[bytes]:
    """`names` as the binding takes them: a TypeError of a collection of
    another type, or of a name that isn't a str."""
    if not any(type(names) is kind for kind in _NAMES):
        raise TypeError(
            f"{what} are a set, a frozenset, a tuple or a list of strs, "
            f"not {_named(names)}"
        )
    found = list(names)
    if any(type(name) is not str for name in found):
        raise TypeError(f"{what} are strs")
    return [_code(name) for name in found]


def _listed(
    listed: Mapping[str, Mapping[str, listing.Entry]],
) -> list[tuple[bytes, list[tuple[bytes, bytes, float | None]]]]:
    """What a target lists, by key, then item, as the binding takes it: a
    TypeError of a mapping that isn't a dict, at either level, or of an
    entry's `at_most` that isn't a float (`listing.a_pin`)."""
    _exactly(listed, dict, "what is listed")
    found = []
    for key, items in listed.items():
        _exactly(items, dict, "a key's items")
        entries = []
        for item, entry in items.items():
            _exactly(entry, listing.Entry, "an entry")
            entries.append(
                (_code(item), _code(entry.why), listing.a_pin(entry.at_most))
            )
        found.append((_code(key), entries))
    return found


def _taken(taken: listing.Taken) -> tuple[list, list, list]:
    """What a target takes, as the binding takes it: its declines and
    overrides, each `(name, why)`, and its figures, floats
    (`listing.a_float`). A TypeError of a `Taken` that isn't exactly one, or
    of its dicts that aren't."""
    _exactly(taken, listing.Taken, "what is taken")
    for held in (taken.declined, taken.overridden, taken.figures):
        _exactly(held, dict, "what is taken of the estimates")
    for given in taken.figures.values():
        _exactly(given, dict, "an estimate's figures")
    return (
        [(_code(name), _code(why)) for name, why in taken.declined.items()],
        [(_code(name), _code(why)) for name, why in taken.overridden.items()],
        [
            (
                _code(estimate),
                [
                    (_code(figure), listing.a_float(value, "a figure"))
                    for figure, value in given.items()
                ],
            )
            for estimate, given in taken.figures.items()
        ],
    )


def describe_antenna(violation: verification_pb2.AntennaViolation) -> str:
    """A violation of Magic's antenna check, for people: where the gate is,
    Magic's ratio and limit on the plane and their ratio, the node's
    figure, and a rectangle of a gate and one of the antenna, in um: "X1:
    a gate at (-0.075, 0.44) to (0.075, 0.86) um, 3439.94 > 400, 8.6 of
    its limit, by metal1 at (...)"."""
    _exactly(violation, verification_pb2.AntennaViolation, "a violation")
    return _answers_reading.describe_antenna(listing.known_fields(violation))


_DRC, _COUNTED = _answers_reading.constants()

# The key of DRC's own rules in `known_violations` (`CHECKS` in
# ledare/listing.bzl): those of no hazard that a deck answers, each of
# which has the key of its field of the catalogue (`antenna`). The crate's.
DRC = _DRC

# The sign-off checks of a rule whose finding's value is how many of what
# it counts its item names, by what that is, which a decline pins as their
# exact count (`at_most`), as the redundant cuts' pins its stated single
# cuts': the U-shaped diffusion's Us. The crate's.
COUNTED = dict(_COUNTED)


def drc_item(rule: verification_pb2.DrcRule) -> str:
    """A rule of DRC's decks as `known_violations` lists it, and this test
    prints it: its name in its deck's report, a KLayout deck's category
    ("M1.1", "ANT.16_i_ANT.2"), or, of a deck that names its rules by
    description alone, Magic's, the description ("Antenna violation
    detected at plane metal1"). The crate's `drc_item`'s choice."""
    return rule.name or rule.description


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
    refuses (`catalogue.unanswered`), and of a deck of a kind that
    `DeckRules.Deck` doesn't name."""
    _exactly(answers, signoff_pb2.Signoff, "a catalogue")
    _exactly(deck, verification_pb2.DrcDeck, "a deck")
    _exactly(rule, verification_pb2.DrcRule, "a rule")
    found = _raised(
        _answers_reading.drc_finding(
            listing.known_fields(answers),
            deck.kind,
            _code(deck.deck),
            listing.known_fields(rule),
        )
    )
    assert isinstance(found, tuple)
    key, item, words = found
    return DrcFinding(key, item, rule, words)


def drc_findings(
    report: verification_pb2.DrcReport, answers: signoff_pb2.Signoff
) -> list[DrcFinding]:
    """Each rule of `report` that found violations, by deck, under the key
    that lists it (`drc_finding`)."""
    _exactly(report, verification_pb2.DrcReport, "a report")
    _exactly(answers, signoff_pb2.Signoff, "a catalogue")
    found = _raised(
        _answers_reading.drc_findings(
            listing.known_fields(report), listing.known_fields(answers)
        )
    )
    assert isinstance(found, list)
    return [
        DrcFinding(key, item, report.decks[d].rules[r], words)
        for d, r, key, item, words in found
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
    that no longer fails, or that names no rule of the decks. `checked` is
    every rule that a deck checked, by name, where its report lists them (a
    KLayout deck's categories), by which a rule that no longer fails is
    told from one that names none; Magic names its rules by description,
    and only those that fail; each the key's that lists it. A report whose
    decks' rules don't count its violations is refused too, as DRC's
    (`DRC`). `listed` is a dict of dicts and `checked` a set, a tuple or a
    list (a TypeError of another)."""
    _exactly(report, verification_pb2.DrcReport, "a report")
    _exactly(answers, signoff_pb2.Signoff, "a catalogue")
    found = _raised(
        _answers_reading.drc_problems(
            listing.known_fields(report),
            listing.known_fields(answers),
            _listed(listed),
            _names(checked, "the rules checked"),
        )
    )
    assert isinstance(found, list)
    return dict(found)


def describe_drc_rule(
    finding: DrcFinding, known: Mapping[str, Mapping[str, listing.Entry]]
) -> str:
    """A rule that found violations, for people: how many, and its item as
    `known_violations` lists it, which starts its description, or before
    it, its key where it is a hazard's, and why the target accepts it, if
    it does: "2  M1.1 : min. metal1 width : 0.23µm; known: why",
    "1  Antenna violation detected at plane metal1 (antenna)"."""
    _exactly(finding, DrcFinding, "a finding")
    _exactly(finding.rule, verification_pb2.DrcRule, "a rule")
    return _answers_reading.describe_drc_rule(
        _code(finding.key),
        _code(finding.item),
        listing.known_fields(finding.rule),
        _listed(known),
    )


def check_drc(args: argparse.Namespace, outputs: Path) -> bool:
    """The DRC test: the report that its action wrote, by what the target
    lists for `drc` and for the hazards that a deck answers, each under its
    key, which it tells by the PDK's answers, its descriptor's and its
    sign-off file's (`signoff.load`)."""
    report = read_report(verification_pb2.DrcReport, args.report)
    answers = signoff_lib.load(pdk_lib.load(report.pdk))
    listed_entries, _ = listing.listed(
        args.listed,
        (DRC, *(hazard for hazard, _ in catalogue.hazards(answers))),
    )
    listed = {key: items for key, items in listed_entries.items() if items}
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
    accepted_declines = guidelines.listed_declines(args.listed_guidelines)
    problems += guidelines.problems(
        report,
        accepted_declines,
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
    _exactly(finding, report_pb2.SignoffFinding, "a finding")
    return _answers_reading.describe_finding(listing.known_fields(finding))


def falls_short(finding: report_pb2.SignoffFinding) -> bool:
    """Whether a sign-off finding falls short: over its figure, or, of a
    figure that the value must exceed (`at_least`, GF180MCU's LU.7: "more
    than 3%"), at it too, unless the value may be at it (`may_equal`,
    GF180MCU's CO.6iii: a "minimum" overlap); or, of a check of a rule that
    states none, any."""
    _exactly(finding, report_pb2.SignoffFinding, "a finding")
    return _answers_reading.falls_short(listing.known_fields(finding))


def signoff_problems(
    report: report_pb2.SignoffReport,
    known: Mapping[str, Mapping[str, listing.Entry]],
) -> list[str]:
    """Why the sign-off report fails, by what the target lists for each
    hazard, `known`: none where it passes. A check that couldn't measure the
    cell fails it; so does a finding that falls short unless the target lists
    its item under its hazard, within its `at_most`, and an entry that names
    nothing that falls short, as the report holds what falls short and, of
    a check that holds a figure where nothing does, its worst item alone.
    Raises what `round` raises of a counted finding's value, or of its pin,
    that isn't finite."""
    _exactly(report, report_pb2.SignoffReport, "a report")
    found = _raised(
        _answers_reading.signoff_problems(listing.known_fields(report), _listed(known))
    )
    assert isinstance(found, list)
    return found


def as_taken(report: report_pb2.SignoffReport, taken: listing.Taken) -> list[str]:
    """`report` as the target takes Ledare's estimates that its checks held,
    `taken`, and what is wrong with what it takes: a hazard whose estimate
    it declines has its findings dropped, as nothing judges them; one whose
    estimate it gives its own figure for has each finding held to that
    figure, its ratio to it, as the action held it to the estimate's; and a
    decline or an override is refused where the check held nothing to the
    estimate, where it gives the estimate's own figure, or where no check of
    the report held the estimate at all. Raises ZeroDivisionError of a
    figure of nought that a finding's value is divided by, with the
    findings before it held."""
    _exactly(report, report_pb2.SignoffReport, "a report")
    problems, changes, kept, raised = _answers_reading.as_taken(
        listing.known_fields(report), *_taken(taken)
    )
    for at, limit, ratio in changes:
        finding = report.findings[at]
        finding.limit = limit
        if ratio is not None:
            finding.ratio = ratio
    _raised((None, raised))
    assert kept is not None
    findings = [report.findings[at] for at in kept]
    del report.findings[:]
    report.findings.extend(findings)
    return problems


def _estimated(
    found: estimated_figure_pb2.EstimatedFigure, taken: listing.Taken, unit: str
) -> str:
    """A figure that the check held by Ledare's estimate, for people, with
    what the target takes of it, its own figure in `unit`."""
    _exactly(found, estimated_figure_pb2.EstimatedFigure, "a figure")
    return _answers_reading.estimated(
        listing.known_fields(found), *_taken(taken), _code(unit)
    )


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
    _exactly(report, report_pb2.SignoffReport, "a report")
    _exactly(answers, signoff_pb2.Signoff, "a catalogue")
    return _answers_reading.signoff_summary(
        listing.known_fields(report),
        _listed(known),
        listing.known_fields(answers),
        _names(declined, "the hazards declined"),
    )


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
    listed_entries, _ = listing.listed(
        args.listed,
        [hazard for hazard, _ in catalogue.hazards(answers)],
    )
    known = {key: items for key, items in listed_entries.items() if items}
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
    drc.add_argument("--listed", action="append", default=[])
    drc.add_argument("--listed-guidelines", action="append", default=[])
    drc.add_argument("--signoff-report")
    signoff.add_argument("--listed", action="append", default=[])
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
