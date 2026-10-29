"""The matching test's verdict on its check's report: the rules that the
block lists (`known_mismatches` in its BUILD file), marked in the report
(`mark_known`), the report for people (`summary`), and what fails it
(`problems`). Apart from the check's action's program
(ic/ledare/layout/matching.py), so that an edit of how the test judges
reruns no action (decisions/verification.md, "No action's program
contains a test's judging code"); the test's command line is
ic/ledare/layout/reading.py's `matching`.
"""

from __future__ import annotations

import re
import textwrap
from collections import defaultdict
from collections.abc import Mapping, Sequence

from ic.ledare.layout import verification_pb2
from ic.ledare.layout.matching import RULES, in_words, normal_name, three_digits


def known_mismatches(entries: Sequence[str]) -> dict[str, dict[str, str]]:
    """`--known` arguments, "<group>|<rule>|<why>", by group and rule."""
    known: dict[str, dict[str, str]] = defaultdict(dict)
    for entry in entries:
        group, rule, why = entry.split("|", 2)
        known[group][rule] = why
    return dict(known)


def mark_known(
    out: verification_pb2.MatchingReport, known: Mapping[str, Mapping[str, str]]
) -> None:
    """Marks the rules that `known` lists in `out`, and lists the entries
    that name nothing measured: the test does, as the report action
    measures without what the block lists."""
    entries = {entry.name: entry for entry in out.groups}
    for name, rules in sorted(known.items()):
        entry = entries.get(normal_name(name))
        if entry is None:
            out.unknown.append(f"{name}: no such group")
            continue
        if entry.unchecked:
            out.unknown.append(f"{name}: not checked, as {entry.unchecked}")
            continue
        measured = {r.rule: r for r in entry.rules}
        for rule, why in sorted(rules.items()):
            if rule not in RULES:
                # The symmetry test's rules don't reach this test (see
                # ledare.bzl), so a rule of neither test's is misspelt.
                out.unknown.append(
                    f"{name}: no rule {rule!r} (see matching.RULES, and "
                    "mirror.RULES for the symmetry test's)"
                )
            elif rule not in measured:
                out.unknown.append(
                    f"{name}: {rule} is not required by this group's intents"
                )
            elif not why.strip():
                # A rule is listed by its reason, which says why to people.
                out.unknown.append(f"{name}: no reason for {rule}")
            else:
                measured[rule].known = why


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
            f"Matching of {report.cell} on {report.pdk}: its fingers couldn't be "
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
    `known_mismatches` doesn't list, a listed one that doesn't fall short,
    an entry that names nothing measured; none if it passes."""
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
            if not r.passed and not r.inner and not r.known:
                found.append(
                    f"{g.name} falls short of {r.rule}, which known_mismatches "
                    "doesn't list"
                )
            elif r.known and r.passed:
                found.append(
                    f"{g.name} meets {r.rule}, which known_mismatches lists as a "
                    "shortfall"
                )
            elif r.known and r.inner:
                found.append(
                    f"{g.name} falls short of {r.rule} as much in {_holder(g)}'s "
                    "cell by itself, which its block's own test checks: list it "
                    "there, not in this block's known_mismatches"
                )
    found += [f"known_mismatches: {entry}" for entry in report.unknown]
    return found
