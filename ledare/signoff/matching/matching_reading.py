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

The verdict is the crate `matching_reading`'s (matching_reading.rs), through
its binding, `ledare.signoff.matching._matching_reading`, which this module
gives until the tests' program is Rust (proposals/layout_in_rust.md, step
16i-15), with matching_rules.py's rules and names as the crate
`matching_rules` (matching_rules.rs) copies them: a report goes to it as its
bytes, a str as its code points, and the marks come back, which this module
sets on the caller's message as the Python's verdict set them.
"""

from __future__ import annotations

from collections.abc import Mapping, Sequence

from ledare import listing
from ledare.signoff import verification_pb2
from ledare.signoff.matching import _matching_reading

# The key that names the check in `known_violations` (ledare/listing.bzl,
# `CHECKS`).
CHECK = "matching"


def _code(text: str) -> bytes:
    """`text`'s code points, as the binding takes a str."""
    return text.encode("utf-8", "surrogatepass")


def item(group: str, rule: str) -> str:
    """How `known_violations` names a group's rule for the check, as its
    failures name it, so that an author copies it: "M1/M2: dummies",
    "X1:M1/M2: no unrelated conductors"."""
    return f"{group}: {rule}"


def rules_of(entries: Mapping[str, listing.Entry]) -> dict[str, dict[str, str]]:
    """Matching entries, by item, grouped by normalized group name then
    rule. Raises ValueError for an item that isn't a matched group and a
    rule, a group's rule listed twice, in two orders of its members, and a
    member's name that `int` refuses a number of."""
    rules, refused = _matching_reading.rules_of(
        [(_code(listed), _code(entry.why)) for listed, entry in entries.items()]
    )
    if refused is not None:
        raise ValueError(refused)
    return {group: dict(known) for group, known in rules}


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
    report action measures without what the block lists. Raises ValueError,
    after the marks of the groups before it, for a group's member's name
    that `int` refuses a number of."""
    marks, refused = _matching_reading.mark_known(
        listing.known_fields(out),
        [
            (_code(name), [(_code(rule), _code(why)) for rule, why in rules.items()])
            for name, rules in known.items()
        ],
    )
    # One at a time, in the Python's order, so that a str that the message
    # refuses leaves it as the Python's did.
    for group, rule, words in marks:
        if group is None or rule is None:
            out.unknown.append(words)
        else:
            out.groups[group].rules[rule].known = words
    if refused is not None:
        raise ValueError(refused)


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
    problems, groups = _matching_reading.as_taken(
        listing.known_fields(report),
        [_code(name) for name in taken.declined],
        [_code(name) for name in taken.overridden],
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
    for group, (kept, changes, met) in zip(report.groups, groups, strict=True):
        for at, detail, limit, passed in changes:
            rule = group.rules[at]
            rule.detail, rule.limit, rule.passed = detail, limit, passed
        rules = [group.rules[at] for at in kept]
        del group.rules[:]
        group.rules.extend(rules)
        if met is not None:
            group.meets = met
    return problems


def shortfalls(
    group: verification_pb2.MatchingGroup,
) -> list[verification_pb2.MatchingRule]:
    """The rules of `group` that the layout measured falls short of: not a
    placed block's group's that are its cell's own (`inner`), which its
    block's own test reports."""
    return [
        group.rules[at]
        for at in _matching_reading.shortfalls(listing.known_fields(group))
    ]


def summary(report: verification_pb2.MatchingReport) -> str:
    """What `report` says, for people: each group's shortfalls, the
    groups that weren't checked, and the cells placed that no test of their
    own draws that another block's code made."""
    return _matching_reading.summary(listing.known_fields(report))


def problems(report: verification_pb2.MatchingReport) -> list[str]:
    """Why the matching test fails: a cell placed that another block's code
    made and that no test of its own checks, a rule that falls short that
    the target's `known_violations` doesn't list, a listed one that doesn't
    fall short, or that a placed block's cell falls short of as much by
    itself, an entry that names nothing measured, each by its item, "M1/M2:
    dummies"; none if it passes."""
    return _matching_reading.problems(listing.known_fields(report))
