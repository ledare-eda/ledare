"""A block's spec of data held to its Python spec, check by check, through
its port (proposals/done/measurements.md, step 6; decisions/specs.md, "A port
holds each check of its spec of data to its Python spec's, ...").

`spec_comparison` (ledare/spec/comparison.bzl) runs the spec of data's
check beside each of the block's Python checks, of the same block, variant,
PDK and netlist, in as many shards, and this module's main is its test: it
reads both checks' reports and holds the spec of data's to the Python's,
each shard to the Python's of its number, and then their merged reports
(`reading.merge`), record by record:

- every measurement, by its test, its condition, its label and its key of
  several (`every`), and by its number among the measurements so named, as
  a report may hold several, each field the Python's, in the Python's order;
- every expectation's summary, by its test and its label, as its shard
  holds it, which a merge rebuilds of the measurements;
- every error, by its test and its condition and its number among those, in
  their order, but its words, which are each runner's own
  (decisions/specs.md, "The runner writes each shard's report of a spec
  check as runner.py writes it, ...");
- and everything else of each shard's report, its block, netlist, supply's
  cap, the estimates that it rests on and their records, the same, which a
  merge keeps of the first shard alone.

A figure that the port moves is listed, by its item as `known_violations`
names one, "<test>: <label>", with its tolerance and why: each of its
measurements' value, limit and estimate within that relative tolerance of
the Python's, and every other field the same, but its margins, which the
expectation core computes of the value and the limit alike for both. A
listed figure that moves nowhere in the check is refused, as an obsolete
exception is. What a comparison doesn't read, the checks' requests and
their solver actions, may differ.

Usage:

    comparison --check=<name> --python <report> ... --data <report> ...
        [--moved=<test>: <label> --tolerance=<fraction> --why=<why> ...]

A report is named by its path in the runfiles, or by a path; a check's
shards' reports, `<check>_report_<n>.txtpb`, are in their numbers' order.
"""

from __future__ import annotations

import argparse
import math
import sys
from collections import Counter
from collections.abc import Callable, Iterable, Iterator, Mapping, Sequence
from dataclasses import dataclass
from typing import TypeVar

from google.protobuf import message as message_lib

from ledare.spec import measurement_pb2, reading, spec_report_pb2

# A report's record: a measurement, a summary or an error.
_Record = TypeVar("_Record")

# The Python check's report and the spec of data's, as a failure names them.
PYTHON = "the Python spec's"
DATA = "the spec of data's"


@dataclass(frozen=True)
class Moved:
    """A figure that a port moves: the fraction of the Python's figures
    within which the spec of data's are, and why it moves."""

    tolerance: float
    why: str


def _condition(condition: measurement_pb2.Condition) -> bytes:
    return condition.SerializeToString(deterministic=True)


def _measurement_key(
    measurement: measurement_pb2.Measurement,
) -> tuple[str, bytes, str, str]:
    """What names a measurement's record: its test, its condition, its label
    and its key of several; a report may hold several so named, which their
    numbers tell apart (`Identity`)."""
    return (
        measurement.test,
        _condition(measurement.condition),
        measurement.label,
        measurement.every.key if measurement.HasField("every") else "",
    )


def named(measurement: measurement_pb2.Measurement) -> str:
    """A measurement as a failure names it: its test, its condition and its
    label, "test_ratio at tt, 27 °C, vdd 3.3 V: ratio"."""
    key = f"[{measurement.every.key}]" if measurement.HasField("every") else ""
    return (
        f"{measurement.test} at {reading.describe_condition(measurement.condition)}: "
        f"{measurement.label}{key}"
    )


def _fields(found: message_lib.Message) -> dict[str, object]:
    """`found`'s fields that it sets, by name, each a message's as its text."""
    return {
        field.name: (
            value.SerializeToString(deterministic=True)
            if isinstance(value, message_lib.Message)
            else value
        )
        for field, value in found.ListFields()
    }


def _figures(measurement: measurement_pb2.Measurement) -> dict[str, float]:
    """A measurement's figures that a moved figure's tolerance holds: its
    value, its limit's bounds and a statistic's estimate."""
    figures = {"value": measurement.value}
    limit = measurement.limit
    kind = limit.WhichOneof("kind")
    if kind == "between":
        figures["limit.low"] = limit.between.low
        figures["limit.high"] = limit.between.high
    elif kind is not None:
        figures["limit." + kind] = getattr(limit, kind)
    if measurement.HasField("sampled"):
        figures["sampled.estimate"] = measurement.sampled.estimate
    return figures


def _within(python: float, data: float, tolerance: float) -> bool:
    """Whether `data` is `python`'s figure within `tolerance`, relative to
    the larger: the same figure, or two finite figures that close. An
    infinite or a NaN figure that moved is never within a tolerance, where
    the relative test would be `inf <= inf`, true for any tolerance."""
    if python == data:
        return True
    if not (math.isfinite(python) and math.isfinite(data)):
        return False
    return abs(data - python) <= tolerance * max(abs(python), abs(data))


def _rest(measurement: measurement_pb2.Measurement) -> measurement_pb2.Measurement:
    """`measurement` without its figures and its margins, which a moved
    figure's tolerance holds, and the expectation core computes of them."""
    rest = measurement_pb2.Measurement()
    rest.CopyFrom(measurement)
    for field in ("value", "margin", "relative_margin"):
        rest.ClearField(field)
    limit = rest.limit.WhichOneof("kind")
    if limit is not None:
        rest.limit.ClearField(limit)
        rest.limit.SetInParent()
    if rest.HasField("sampled"):
        rest.sampled.ClearField("estimate")
    return rest


def _measurement(
    python: measurement_pb2.Measurement,
    data: measurement_pb2.Measurement,
    moved: Moved | None,
    called: str,
) -> tuple[list[str], bool]:
    """What differs of `data` from `python`, two records of one measurement,
    which a failure names `called`, each a failure's words, and whether it
    moved: where its figure is listed, `moved`, within its tolerance."""
    if python == data:
        return [], False
    if moved is not None:
        differs = [
            f"{field} is {_figures(data)[field]!r} in {DATA} report, "
            f"{value!r} in {PYTHON}, beyond its tolerance, {moved.tolerance!r}"
            for field, value in _figures(python).items()
            if field in _figures(data)
            and not _within(value, _figures(data)[field], moved.tolerance)
        ]
        if set(_figures(python)) != set(_figures(data)):
            differs.append(
                f"its limit is {reading.describe_limit(data.limit)} in {DATA} "
                f"report, {reading.describe_limit(python.limit)} in {PYTHON}"
            )
        differs.extend(_differing(_rest(python), _rest(data)))
        return [f"{called}: {why}" for why in differs], True
    return [
        f"{called}: {why}; list it as moved, with its tolerance and why, or keep it"
        for why in _differing(python, data)
    ], False


def _differing(python: message_lib.Message, data: message_lib.Message) -> Iterator[str]:
    """Each field of which `data` differs from `python`, in words."""
    found, given = _fields(python), _fields(data)
    for field in sorted(set(found) | set(given)):
        if found.get(field) != given.get(field):
            yield (
                f"{field} is {_shown(data, field)} in {DATA} report, "
                f"{_shown(python, field)} in {PYTHON}"
            )


def _shown(found: message_lib.Message, field: str) -> str:
    """A field of `found` as a failure shows it: a float as Python writes it,
    a message as its text, an unset one as unset."""
    if field not in _fields(found):
        return "unset"
    value = getattr(found, field)
    if isinstance(value, message_lib.Message):
        return "{" + str(value).strip().replace("\n", " ") + "}"
    return repr(value)


# A record's identity in a report: what names it, and which of the records
# so named it is, the first 0, in the report's order. A report may hold
# several of one name, as of two supplies that its cap makes one condition
# (ledare/spec/runner/report_tests.rs), so a record is compared with the one
# of its name and number in the other report, never by its name alone.
Identity = tuple[tuple[object, ...], int]


def _identified(
    items: Iterable[_Record], name: Callable[[_Record], tuple[object, ...]]
) -> dict[Identity, _Record]:
    """`items`, each by its name and its number among the items so named, in
    their order."""
    seen: Counter[tuple[object, ...]] = Counter()
    found: dict[Identity, _Record] = {}
    for item in items:
        key = name(item)
        found[(key, seen[key])] = item
        seen[key] += 1
    return found


def _repeated(*reports: Mapping[Identity, object]) -> set[tuple[object, ...]]:
    """The names that a record of one of `reports` shares with another of
    its report."""
    return {key for report in reports for key, number in report if number > 0}


def _numbered(identity: Identity, repeated: set[tuple[object, ...]], of: str) -> str:
    """Which of the records of its name a record is, where a report holds
    several of it."""
    key, number = identity
    return f" (record {number + 1} of its {of})" if key in repeated else ""


def _order(
    found: Mapping[Identity, object],
    given: Mapping[Identity, object],
    what: str,
    called: Callable[[Identity], str],
) -> Iterator[str]:
    """Where the records of `what` that both reports hold stand in another
    order in `given` than in `found`: the first that does."""
    common = [identity for identity in found if identity in given]
    other = [identity for identity in given if identity in found]
    for index, (a, b) in enumerate(zip(common, other, strict=True)):
        if a != b:
            yield (
                f"the {what} are in another order: of those that both reports "
                f"hold, number {index + 1} is {called(a)} in {PYTHON} report, "
                f"{called(b)} in {DATA}"
            )
            return


def _compare(
    python: spec_report_pb2.SpecReport,
    data: spec_report_pb2.SpecReport,
    moved: Mapping[str, Moved],
) -> tuple[list[str], set[str]]:
    """What of `data` differs from `python`, as `compare` says, and the
    items of `moved` that moved."""
    failures: list[str] = []
    found = _identified(python.measurements, _measurement_key)
    given = _identified(data.measurements, _measurement_key)
    repeated = _repeated(found, given)

    def called(identity: Identity, measurement: measurement_pb2.Measurement) -> str:
        return named(measurement) + _numbered(
            identity, repeated, "test, condition and label"
        )

    moving: set[str] = set()
    for identity, measurement in found.items():
        if identity not in given:
            failures.append(
                f"{called(identity, measurement)}: {DATA} report records none"
            )
            continue
        item = reading.item(measurement.test, measurement.label)
        differs, moves = _measurement(
            measurement,
            given[identity],
            moved.get(item),
            called(identity, measurement),
        )
        failures.extend(differs)
        if moves:
            moving.add(item)
    for identity, measurement in given.items():
        if identity not in found:
            failures.append(
                f"{called(identity, measurement)}: {PYTHON} report records none"
            )
    failures.extend(
        _order(
            found,
            given,
            "measurements",
            lambda identity: called(identity, found[identity]),
        )
    )
    failures.extend(_summaries(python, data, moved, moving))
    failures.extend(_errors(python, data))
    failures.extend(_others(python, data))
    return failures, moving


def _obsolete(moved: Mapping[str, Moved], moving: set[str]) -> list[str]:
    """Each item of `moved` that moves nowhere, of `moving`."""
    return [
        f"{item} is listed as moved, and moves nowhere in this check: "
        "remove it from moved"
        for item in sorted(set(moved) - moving)
    ]


def compare(
    python: spec_report_pb2.SpecReport,
    data: spec_report_pb2.SpecReport,
    moved: Mapping[str, Moved],
) -> list[str]:
    """What of `data`, a report of a check of its spec of data, a shard's or
    merged, differs from `python`, the Python spec's report of the same
    check: each failure's words, naming its record by its test, its
    condition and its label, and where a report holds several of those, by
    its number among them; none where they agree, but in the figures that
    `moved` lists by their items ("<test>: <label>", as `reading.item` names
    one), each within its tolerance. A listed figure that moves nowhere is a
    failure too."""
    failures, moving = _compare(python, data, moved)
    return failures + _obsolete(moved, moving)


def compare_check(
    python: Sequence[spec_report_pb2.SpecReport],
    data: Sequence[spec_report_pb2.SpecReport],
    moved: Mapping[str, Moved],
) -> list[str]:
    """What of `data`, the shards' reports of a check of its spec of data,
    in their order, differs from `python`, the Python spec's shards' of the
    same check: as many shards, as the runner deals a check's cases among
    them as runner.py does (decisions/specs.md, "The runner writes each
    shard's report of a spec check as runner.py writes it, ..."); each shard
    held to the Python's of its number, whole, its summaries and the rest of
    its report too, which a merge would rebuild of the shards' measurements
    or keep of the first shard alone (`reading.merge`); and, where every
    shard is the Python's, the merged reports, as `compare` says. A listed
    figure that moves in no shard is a failure too."""
    if len(python) != len(data):
        return [
            f"{PYTHON} check writes {len(python)} shards and {DATA} "
            f"{len(data)}: the check of data deals its cases among as many "
            "shards as the Python check, as runner.py deals them, only so is "
            "each shard the Python's, and their merged measurements in one order"
        ]
    failures: list[str] = []
    moving: set[str] = set()
    for index, (found, given) in enumerate(zip(python, data, strict=True)):
        differs, moves = _compare(found, given, moved)
        prefix = f"shard {index + 1} of {len(python)}: " if len(python) > 1 else ""
        failures.extend(prefix + differ for differ in differs)
        moving |= moves
    if not failures and len(python) > 1:
        differs, moves = _compare(_merged(python), _merged(data), moved)
        failures.extend("the merged shards: " + differ for differ in differs)
        moving |= moves
    return failures + _obsolete(moved, moving)


def _summaries(
    python: spec_report_pb2.SpecReport,
    data: spec_report_pb2.SpecReport,
    moved: Mapping[str, Moved],
    moving: set[str],
) -> Iterator[str]:
    """What differs of `data`'s expectations' summaries from `python`'s, by
    their tests and labels and their numbers among those, in the Python's
    order: each its counts and verdict the same, and its worst measurement
    compared as a measurement is."""

    def name(summary: spec_report_pb2.ExpectationSummary) -> tuple[object, ...]:
        return (summary.test, summary.label)

    found = _identified(python.expectations, name)
    given = _identified(data.expectations, name)
    repeated = _repeated(found, given)

    def called(identity: Identity) -> str:
        summary = found[identity] if identity in found else given[identity]
        return reading.item(summary.test, summary.label) + _numbered(
            identity, repeated, "test and label"
        )

    for identity, python_summary in found.items():
        if identity not in given:
            yield f"{called(identity)}: {DATA} report summarizes no such expectation"
            continue
        data_summary = given[identity]
        rest = [
            spec_report_pb2.ExpectationSummary(),
            spec_report_pb2.ExpectationSummary(),
        ]
        for copy, summary in zip(rest, (python_summary, data_summary), strict=True):
            copy.CopyFrom(summary)
            copy.ClearField("worst")
        for why in _differing(rest[0], rest[1]):
            yield f"{called(identity)}'s summary: {why}"
        item = reading.item(python_summary.test, python_summary.label)
        differs, moves = _measurement(
            python_summary.worst,
            data_summary.worst,
            moved.get(item),
            f"{called(identity)}'s summary's worst, {named(python_summary.worst)}",
        )
        if moves:
            moving.add(item)
        yield from differs
    for identity in given:
        if identity not in found:
            yield f"{called(identity)}: {PYTHON} report summarizes no such expectation"
    yield from _order(found, given, "summaries", called)


def _errors(
    python: spec_report_pb2.SpecReport, data: spec_report_pb2.SpecReport
) -> Iterator[str]:
    """Where `data` records an error that `python` doesn't, or the reverse,
    by their tests and conditions and their numbers among those, so that a
    report's count of them at a test and condition counts, and where those
    that both record stand in another order; their words are each runner's
    own."""

    def name(error: spec_report_pb2.TestError) -> tuple[object, ...]:
        return (error.test, _condition(error.condition))

    found = _identified(python.errors, name)
    given = _identified(data.errors, name)
    repeated = _repeated(found, given)

    def called(identity: Identity) -> str:
        error = found[identity] if identity in found else given[identity]
        # The Determinism and Places cases' errors have no condition.
        where = (
            f" at {reading.describe_condition(error.condition)}"
            if error.HasField("condition")
            else ""
        )
        return f"{error.test}{where}" + _numbered(
            identity, repeated, "test and condition"
        )

    def last(error: spec_report_pb2.TestError) -> str:
        return error.message.splitlines()[-1] if error.message else ""

    for identity, error in found.items():
        if identity not in given:
            yield (
                f"{called(identity)}: {PYTHON} report records an error, which "
                f"{DATA} doesn't: {last(error)}"
            )
    for identity, error in given.items():
        if identity not in found:
            yield (
                f"{called(identity)}: {DATA} report records an error, which "
                f"{PYTHON} doesn't: {last(error)}"
            )
    yield from _order(found, given, "errors", called)


def _others(
    python: spec_report_pb2.SpecReport, data: spec_report_pb2.SpecReport
) -> Iterator[str]:
    """What differs of the rest of the reports: their block, PDK, module
    and netlist, the LVS that the extraction rests on, the supply's cap,
    the estimates chosen and the stress, and what they rest on."""
    rest = [spec_report_pb2.SpecReport(), spec_report_pb2.SpecReport()]
    for copy, report in zip(rest, (python, data), strict=True):
        copy.CopyFrom(report)
        for field in ("measurements", "expectations", "errors"):
            copy.ClearField(field)
    for why in _differing(rest[0], rest[1]):
        yield f"the report: {why}"


def _merged(
    shards: Sequence[spec_report_pb2.SpecReport],
) -> spec_report_pb2.SpecReport:
    """The report of one check whose shards' reports are `shards`, merged."""
    reports = reading.merge(shards)
    if len(reports) != 1:
        raise ValueError(f"the reports are of {len(reports)} checks, not one")
    return reports[0]


def merged(paths: Sequence[str]) -> spec_report_pb2.SpecReport:
    """The report of one check whose shards' reports are at `paths`, merged."""
    return _merged(reading.read(paths))


def _shard(path: str) -> tuple[int, str]:
    """A shard's report's number, `<check>_report_<n>.txtpb`, by which a
    check's shards are in their order."""
    number = path.rsplit("/", 1)[-1].removesuffix(".txtpb").rsplit("_", 1)[-1]
    return (int(number) if number.isdigit() else -1, path)


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--check", required=True)
    parser.add_argument("--python", nargs="+", action="extend", required=True)
    parser.add_argument("--data", nargs="+", action="extend", required=True)
    parser.add_argument("--moved", action="append", default=[])
    parser.add_argument("--tolerance", action="append", type=float, default=[])
    parser.add_argument("--why", action="append", default=[])
    args = parser.parse_args(argv)
    if not len(args.moved) == len(args.tolerance) == len(args.why):
        parser.error("each --moved has its --tolerance and its --why")
    moved = {
        item: Moved(tolerance, why)
        for item, tolerance, why in zip(
            args.moved, args.tolerance, args.why, strict=True
        )
    }
    python_shards = reading.read(sorted(args.python, key=_shard))
    data_shards = reading.read(sorted(args.data, key=_shard))
    failures = compare_check(python_shards, data_shards, moved)
    python, data = _merged(python_shards), _merged(data_shards)
    print(
        f"{args.check}: {len(python.measurements)} measurements of "
        f"{len(python.expectations)} expectations in {PYTHON} report, of "
        f"{len(python_shards)} shards, {len(data.measurements)} in {DATA}, of "
        f"{len(data_shards)}"
    )
    for item, found in sorted(moved.items()):
        print(f"moved, within {found.tolerance!r}: {item}: {found.why}")
    if failures:
        print(f"{len(failures)} differences:")
        for failure in failures:
            print("  " + failure)
        return 1
    but = ", but for the figures that it lists as moved" if moved else ""
    print(f"{DATA} report is {PYTHON}{but}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
