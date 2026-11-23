"""The matching test's verdict on its check's report: the rules that the
target lists for the check, `matching` in its `known_violation` entries
(its exceptions file; ledare/listing.py), each item a group and a rule as
the test's failures name them, "M1/M2: dummies" (`known_rules`), marked in the
report (`mark_known`), the report for people (`summary`), and what fails it
(`problems`). Apart from the check's action's program
(ledare/signoff/matching/matching.py), so that an edit of how the test judges
reruns no action (decisions/verification.md, "No action's program
contains a test's judging code"), and from what it measures by: the two
share the rules and how groups are named (matching_rules.py) alone. The
test's command line is ledare/signoff/reading.py's `matching`.
"""

from __future__ import annotations

import math
import re
import textwrap
from collections import defaultdict
from collections.abc import Mapping, Sequence

from ledare import listing
from ledare.signoff import verification_pb2
from ledare.signoff.matching.matching_rules import (
    RULES,
    in_words,
    meets,
    normal_name,
    three_digits,
)

# The key that names the check in `known_violations` (ledare/listing.bzl,
# `CHECKS`).
CHECK = "matching"

# The rules of matched groups that the symmetry test checks, by the check
# that lists them (mirror_rules.RULES).
_PARASITIC = {"same coupling": "symmetry", "same drops": "drops"}


def item(group: str, rule: str) -> str:
    """How `known_violations` names a group's rule for the check, as its
    failures name it, so that an author copies it: "M1/M2: dummies",
    "X1:M1/M2: no unrelated conductors"."""
    return f"{group}: {rule}"


def rules_of(entries: Mapping[str, listing.Entry]) -> dict[str, dict[str, str]]:
    """Matching entries, by item, grouped by normalized group name then rule."""
    known: dict[str, dict[str, str]] = defaultdict(dict)
    for listed, entry in entries.items():
        group, separator, rule = listed.rpartition(": ")
        if not separator:
            raise ValueError(
                f"{CHECK} lists {listed}, which isn't a matched group and a rule"
            )
        group = normal_name(group)
        if rule in known[group]:
            raise ValueError(f"{CHECK} lists {item(group, rule)} twice")
        known[group][rule] = entry.why
    return dict(known)


def known_rules(listed: Sequence[str]) -> dict[str, dict[str, str]]:
    """`--listed` arguments, the target's entries for the check, by group,
    its members in order ("X1:M2/M1" is "X1:M1/M2"), then rule. Raises
    ValueError for a group's rule listed twice, in two orders of its
    members."""
    return rules_of(listing.listed(listed, (CHECK,))[0][CHECK])


def mark_known(
    out: verification_pb2.MatchingReport, known: Mapping[str, Mapping[str, str]]
) -> None:
    """Marks the rules that `known` lists in `out`, by group (its members
    in any order) and rule, and lists the entries that name nothing
    measured, each by its item, in `out.unknown`: the test does, as the
    report action measures without what the block lists."""
    entries = {entry.name: entry for entry in out.groups}
    for name, rules in sorted(known.items()):
        group = normal_name(name)
        entry = entries.get(group)
        for rule, why in sorted(rules.items()):
            listed = f"{item(group, rule)} for {CHECK}"
            if entry is None:
                out.unknown.append(
                    f"{listed}, but {group} is no matched group of {out.cell}"
                )
            elif entry.unchecked:
                out.unknown.append(
                    f"{listed}, but {group} isn't checked: {entry.unchecked}"
                )
            elif rule in _PARASITIC:
                out.unknown.append(
                    f"{listed}, which the symmetry test checks: list it under "
                    f"{_PARASITIC[rule]}"
                    + (f" as {group}" if _PARASITIC[rule] == "drops" else "")
                )
            elif rule not in RULES:
                out.unknown.append(
                    f"{listed}, but {rule!r} is no rule of the check's (see "
                    "matching_rules.RULES)"
                )
            elif rule not in {r.rule for r in entry.rules}:
                out.unknown.append(f"{listed}, which {group}'s intents don't ask for")
            elif inapplicable := next(
                r.inapplicable for r in entry.rules if r.rule == rule
            ):
                out.unknown.append(
                    f"{listed}, which doesn't apply to {group}: {inapplicable}"
                )
            elif not why.strip():
                # A rule is listed by its reason, which says why to people.
                out.unknown.append(f"{listed}, with no reason")
            else:
                next(r for r in entry.rules if r.rule == rule).known = why


# The rules whose figure an estimate may give, each a least that a group's
# value must reach: the non-minimum size's multiple of the least L and W.
_LEAST = ("non-minimum size",)


def as_taken(
    report: verification_pb2.MatchingReport, taken: listing.Taken
) -> list[str]:
    """`report` as the target takes Ledare's estimates of the PDK's figures
    that held its groups (`MatchingReport.estimated`), `taken`, and what is
    wrong with what it takes: a rule whose estimate it declines is dropped,
    as nothing judges it; one whose estimate it gives its own figure for is
    held to that figure, which its value must reach, its detail saying so;
    the group's level met is recomputed by what is left; and a decline or an
    override is refused where the check held no group to the estimate, or
    where it gives the estimate's own figure."""
    held = {e.estimate: e.held for e in report.estimated}
    problems = listing.stale(taken, held, CHECK, report.pdk)
    for group in report.groups:
        kept = []
        dropped: list[str] = []
        changed = False
        for rule in group.rules:
            if rule.estimate in taken.declined:
                dropped.append(rule.rule)
                continue
            figure = taken.figures.get(rule.estimate, {}).get("")
            if figure is not None and rule.rule in _LEAST:
                if math.isclose(figure, rule.limit, rel_tol=1e-9):
                    problems.append(
                        f"the target gives {rule.estimate}'s own figure, {figure:g}, "
                        f"on {report.pdk}: a block overrides an estimate with a "
                        "figure of its own, or takes it"
                    )
                rule.detail = (
                    f"{rule.detail}; held to {three_digits(figure)} times, the "
                    f"block's own figure, in place of {rule.estimate}'s "
                    f"{three_digits(rule.limit)}"
                )
                rule.limit = figure
                rule.passed = rule.value >= figure
                changed = True
            kept.append(rule)
        del group.rules[:]
        group.rules.extend(kept)
        if (dropped or changed) and group.meets:
            group.meets = meets(
                {r.rule: r.passed for r in group.rules},
                group.level,
                dropped,
            )
    return list(dict.fromkeys(problems))


def shortfalls(
    group: verification_pb2.MatchingGroup,
) -> list[verification_pb2.MatchingRule]:
    """The rules of `group` that the layout measured falls short of: not a
    placed block's group's that are its cell's own (`inner`), which its
    block's own test reports."""
    return [r for r in group.rules if not r.passed and not r.inner]


def _holder(group: verification_pb2.MatchingGroup) -> str:
    """The instance that holds a placed block's group: "X1" for
    "X1/X3:M1/M2"."""
    return group.name.partition(":")[0].partition("/")[0]


def summary(report: verification_pb2.MatchingReport) -> str:
    """What `report` says, for people: each group's shortfalls, the
    groups that weren't checked, and the cells placed that no test of their
    own draws that another block's code made."""
    untested = "".join(
        "\n"
        + textwrap.fill(
            f"placed as a cell that no test of its own checks: {entry}",
            width=79,
            initial_indent="  ",
            subsequent_indent="    ",
            break_on_hyphens=False,
        )
        for entry in report.untested
    )
    if report.error:
        return (
            f"Matching of {report.cell} on {report.pdk}: its devices couldn't be "
            f"recognised:\n{report.error}{untested}"
        )
    if not report.groups:
        return (
            f"{report.cell} has no geometric matching intents, so nothing to "
            f"measure{untested}"
        )
    checked = [g for g in report.groups if not g.unchecked]
    short = [g for g in checked if shortfalls(g)]
    if checked:
        verdict = f"{len(short)} of {len(checked)} groups fall short of their level"
    else:
        verdict = "no group is checked"
    lines = [f"Matching of {report.cell} on {report.pdk}: {verdict}"]
    for g in report.groups:
        head = f"{g.name} ({g.level}): "
        if g.unchecked:
            text = head + f"not checked: {g.unchecked}"
        elif all(r.passed for r in g.rules):
            text = head + (
                "meets its intents" if g.level == "custom" else "meets its level"
            )
        else:
            parts = []
            for r in shortfalls(g):
                part = f"{r.rule}: {r.detail} (limit {_limit(r)})"
                if r.known:
                    part += f", known: {r.known}"
                parts.append(part)
            inner = [r.rule for r in g.rules if not r.passed and r.inner]
            if inner:
                # What they measure, the block's own test prints.
                parts.append(
                    f"as in {_holder(g)}'s cell by itself, which its block's own "
                    f"test checks: {in_words(inner)}"
                )
            text = head + f"meets {g.meets}; " + "; ".join(parts)
        # A number keeps its unit on its line.
        text = re.sub(r"(\d) (um|%)", "\\1\xa0\\2", text)
        wrapped = textwrap.fill(
            text,
            width=79,
            initial_indent="  ",
            subsequent_indent="    ",
            break_on_hyphens=False,
        )
        lines.append(wrapped.replace("\xa0", " "))
    return "\n".join(lines) + untested


def _limit(rule: verification_pb2.MatchingRule) -> str:
    return (
        f"{three_digits(rule.limit)} {rule.unit}"
        if rule.unit
        else three_digits(rule.limit)
    )


def problems(report: verification_pb2.MatchingReport) -> list[str]:
    """Why the matching test fails: a cell placed that another block's code
    made and that no test of its own checks, a rule that falls short that
    the target's `known_violations` doesn't list, a listed one that doesn't
    fall short, or that a placed block's cell falls short of as much by
    itself, an entry that names nothing measured, each by its item, "M1/M2:
    dummies"; none if it passes."""
    found = [
        f"{entry}, is placed as a cell that no test of its own checks, which only "
        "a module of this block's own code may be: place it as a child's target "
        "draws it, at the child's parameters, with its layout (see the children "
        "test)"
        for entry in report.untested
    ]
    if report.error:
        return [report.error, *found]
    for g in report.groups:
        for r in g.rules:
            listed = item(g.name, r.rule)
            if not r.passed and not r.inner and not r.known:
                found.append(
                    f"{listed} falls short, which known_violations doesn't list for "
                    f"{CHECK} on {report.pdk}"
                )
            elif r.known and r.passed:
                found.append(
                    f"known_violations lists {listed} for {CHECK}, which {g.name} "
                    "meets: remove it from the list"
                )
            elif r.known and r.inner:
                found.append(
                    f"known_violations lists {listed} for {CHECK}, which falls short "
                    f"as much in {_holder(g)}'s cell by itself, which its block's "
                    "own test checks: list it there, not in this block's "
                    "known_violations"
                )
    found += [f"known_violations lists {entry}" for entry in report.unknown]
    return found
