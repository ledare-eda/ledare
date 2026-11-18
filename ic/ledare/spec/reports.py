"""What a spec check's report holds beside its measurements and errors: the
summary of each expectation, and the names of the errors that are the
check's own rather than a spec method's.

The runner, which plans a check's simulations and writes its reports
(ic/ledare/spec/runner.py), imports this module and nothing of how reports
are read (ic/ledare/spec/reading.py), so that a change to how the spec test
or a table describes a report changes no input of the planning actions.
"""

from __future__ import annotations

import math
from collections.abc import Iterable, Sequence

from ic.ledare.spec import measurement_pb2, spec_report_pb2

# The errors that a check records of itself, by the test that they name,
# rather than of one of the spec's methods: that the generator isn't
# deterministic, and that a gradient can't place the extracted netlist's
# fingers. The spec test judges them whichever methods it selects.
CHECKS = ("determinism", "places")


def relative_margin(measurement: measurement_pb2.Measurement) -> float | None:
    """`measurement`'s relative margin, or None where it records none, as
    it says (`no_relative_margin`): a quantity's whose limit's unit has no
    true zero, a level's or degC's (decisions/specs.md, "A margin is the
    signed distance from the value to the bound that applies, ..."). One
    unset is 0, as proto3 writes none of 0."""
    if measurement.no_relative_margin:
        return None
    return measurement.relative_margin


def _rank(figure: float, passed: bool) -> tuple[bool, bool, float]:
    """A measurement's place in the order that picks the worst, by its
    margin or relative margin, `figure`, and whether it passed: one that
    isn't a number before any, an infinite one too, as `spec.every` orders
    them; then one that failed before any that passed, though their
    figures tie, as a failing -0 and a passing +0 do; then the least."""
    return (False, False, 0.0) if math.isnan(figure) else (True, passed, figure)


def _by_margin(measurements: Iterable[measurement_pb2.Measurement]) -> bool:
    """Whether measurements of one label are ranked by margin: where any of
    them records no relative margin, as their margins are in the label's
    one unit."""
    return any(m.no_relative_margin for m in measurements)


def _key(
    measurement: measurement_pb2.Measurement, by_margin: bool
) -> tuple[bool, bool, float]:
    return _rank(
        measurement.margin if by_margin else measurement.relative_margin,
        measurement.passed,
    )


def worst(
    measurements: Sequence[measurement_pb2.Measurement],
) -> measurement_pb2.Measurement:
    """The worst of `measurements`, of one label: the one of least relative
    margin, or of least margin where any records no relative margin, one
    that isn't a number before any, and the first of those that tie."""
    by_margin = _by_margin(measurements)
    return min(measurements, key=lambda m: _key(m, by_margin))


def combined(
    test: str,
    label: str,
    shards: Sequence[
        tuple[
            spec_report_pb2.ExpectationSummary | None,
            Sequence[measurement_pb2.Measurement],
        ]
    ],
) -> spec_report_pb2.ExpectationSummary:
    """The summary of `test`'s `label` over `shards`, each its summary, if
    any, and its measurements of the label, as a merge of a check's shards
    makes it. Where every shard holds its measurements, it is theirs, as
    `summarize` makes it. Else each shard's counts are combined, of its
    measurements where it holds them, else of its summary, and the worst is
    the least of their worsts where they are ranked alike, by relative
    margin or by margin, which gives what the measurements would, as a
    label's measurements are all marked or none (`unit_problems`). Where
    some are ranked by relative margin and others by margin, the
    summaries can't give the worst of all the measurements, and it raises
    ValueError. Every report that a check writes holds its measurements;
    summaries alone are tables' fixtures'."""

    def whole(
        given: spec_report_pb2.ExpectationSummary | None,
        measurements: Sequence[measurement_pb2.Measurement],
    ) -> bool:
        # A shard's measurements are all of its label's, unless they are
        # fewer than its summary counts, as of a report merged from one
        # without them.
        return bool(measurements) and (
            given is None or len(measurements) >= given.evaluations
        )

    if all(whole(given, measurements) for given, measurements in shards):
        return summary(test, label, [m for _, found in shards for m in found])
    parts = []
    for given, measurements in shards:
        if whole(given, measurements):
            parts.append((summary(test, label, measurements), _by_margin(measurements)))
        elif given is not None:
            parts.append((given, given.worst.no_relative_margin))
    modes = {by_margin for _, by_margin in parts}
    if len(modes) > 1:
        raise ValueError(
            f"{test}/{label}: its shards' summaries can't be merged without their "
            "measurements, as some rank them by relative margin and some by "
            "margin, whose worst of all only the measurements give"
        )
    by_margin = modes.pop()
    failures = sum(part.failures for part, _ in parts)
    return spec_report_pb2.ExpectationSummary(
        test=test,
        label=label,
        passed=all(part.passed for part, _ in parts),
        evaluations=sum(part.evaluations for part, _ in parts),
        failures=failures,
        worst=min((part.worst for part, _ in parts), key=lambda m: _key(m, by_margin)),
    )


def summary(
    test: str, label: str, measurements: Sequence[measurement_pb2.Measurement]
) -> spec_report_pb2.ExpectationSummary:
    """The summary of `measurements`, all of `test`'s `label`."""
    failures = sum(1 for m in measurements if not m.passed)
    return spec_report_pb2.ExpectationSummary(
        test=test,
        label=label,
        passed=failures == 0,
        evaluations=len(measurements),
        failures=failures,
        worst=worst(measurements),
    )


def by_label(
    report: spec_report_pb2.SpecReport,
) -> dict[tuple[str, str], list[measurement_pb2.Measurement]]:
    """`report`'s measurements, by their tests and labels, in its order."""
    groups: dict[tuple[str, str], list[measurement_pb2.Measurement]] = {}
    for measurement in report.measurements:
        groups.setdefault((measurement.test, measurement.label), []).append(measurement)
    return groups


def summarize(report: spec_report_pb2.SpecReport) -> None:
    """Fills in `report.expectations` from its measurements, but of a
    label that they record in more than one unit, or as quantities and
    numbers, which it records as its test's error instead
    (`refuse_mixed_units`), so that no worst of them is read."""
    problems = refuse_mixed_units(report)
    groups = by_label(report)
    del report.expectations[:]
    for (test, label), measurements in sorted(groups.items()):
        if (test, label) not in problems:
            report.expectations.append(summary(test, label, measurements))


def unit_problems(report: spec_report_pb2.SpecReport) -> dict[tuple[str, str], str]:
    """Each expectation of `report` whose measurements are in more than one
    unit, or are quantities at some conditions and numbers at others, by
    its test and label, and why that fails it: a label's measurements are
    in one unit at every condition, the unit of the limit that the spec
    states, and all quantities or none, so that its worst and the tables
    compare them alike (decisions/specs.md, "A measurement's figures reach
    `expect` as quantities, ..."). Units are compared as recorded, "" and
    any other apart."""
    found = {}
    for (test, label), measurements in by_label(report).items():
        stated = list(dict.fromkeys(m.unit for m in measurements))
        if len(stated) > 1:
            named = [unit or "no unit" for unit in stated]
            found[(test, label)] = (
                f"{test}/{label} is recorded in {', '.join(named[:-1])} and in "
                f"{named[-1]}: a label's measurements are in one unit at every "
                "condition, its limit's"
            )
        elif len({m.quantity for m in measurements}) > 1:
            found[(test, label)] = (
                f"{test}/{label} is recorded as a quantity at some conditions and "
                "as a number at others: a label's measurements are all quantities "
                "or none"
            )
    return found


def refuse_mixed_units(report: spec_report_pb2.SpecReport) -> set[tuple[str, str]]:
    """Records, as an error of its test, each expectation of `report` whose
    measurements are in more than one unit, or are quantities and numbers
    (`unit_problems`), once, as a report merged from one that records it
    already has it; drops its summary, so that no worst of them is read,
    as a sweep's table, the datasheet or the spec test would; and returns
    them, by test and label. Every summary of a report, a run's, a shard's
    or a merge's, passes through it (`summarize`, `reading.merge`)."""
    problems = unit_problems(report)
    if not problems:
        return set()
    kept = [s for s in report.expectations if (s.test, s.label) not in problems]
    del report.expectations[:]
    report.expectations.extend(kept)
    recorded = {
        (e.test, e.message) for e in report.errors if not e.HasField("condition")
    }
    for (test, _), message in sorted(problems.items()):
        if (test, message) not in recorded:
            report.errors.add(test=test, message=message)
    return set(problems)
