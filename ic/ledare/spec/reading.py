"""Reading a spec check's reports: the spec test, which judges a check by
them, and what describes and combines them for it and for the datasheet.

A check of a block against its spec, before layout or after it, is a build
action per shard (`<check>_report`; see ic/ledare/spec/runner.py), which
writes a SpecReport textproto whether or not the block meets its spec. The
check's test, `<block>_<pdk>` or `<block>_<pdk>_postlayout`, is this
module's main, which reads them: it prints the worst evaluation of each
expectation, then every failed measurement with its condition, value and
limit, and every error, and fails if there is any.

Usage (see ic/ledare/ledare.bzl):

    reading <report's rlocation> ... [--test=method ...]

A report is named by its path in the runfiles, or by a path. `--test`, which
can be repeated (`bazel test ... --test_arg=--test=test_offset`), judges only
those of the spec's methods, from reports that hold all of them, and the
check's own errors (`reports.CHECKS`) whichever it selects.

The runner doesn't import this module, so that a change to how a report is
read or printed reruns no planning action.
"""

from __future__ import annotations

import argparse
import math
import sys
from collections.abc import Sequence
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from ic.ledare.spec import spec_report_pb2
from ic.ledare.spec.reports import CHECKS, summarize


def describe_value(measurement: spec_report_pb2.Measurement) -> str:
    """A measurement's value with its unit, and of a statistic of samples,
    that it is a bound and what the estimate is: "0.0169 V (the 95 % bound
    of 50 samples' estimate 0.01407 V)"."""
    unit = f" {measurement.unit}" if measurement.unit else ""
    text = f"{measurement.value:.6g}{unit}"
    if not measurement.HasField("sampled"):
        return text
    sampled = measurement.sampled
    return (
        f"{text} (the {sampled.confidence:.0%} bound of {sampled.samples} samples' "
        f"estimate {sampled.estimate:.6g}{unit})"
    )


def describe_limit(limit: spec_report_pb2.Limit) -> str:
    kind = limit.WhichOneof("kind")
    if kind == "at_least":
        return f">= {limit.at_least:.6g}"
    if kind == "at_most":
        return f"<= {limit.at_most:.6g}"
    return f"in [{limit.between.low:.6g}, {limit.between.high:.6g}]"


def describe_condition(condition: spec_report_pb2.Condition) -> str:
    """A condition as a report records it: "ss, 125 °C, vdd 1.62 V, vcm=0.9",
    with its passive corner where it isn't the typical one ("ss, passives
    hl, ..."), and its Monte Carlo sample's number, if any."""
    parts = [condition.corner]
    if condition.passive_corner:
        parts.append(f"passives {condition.passive_corner}")
    parts += [f"{condition.temperature_c:g} °C", f"vdd {condition.supply:.4g} V"]
    parts += [f"{value.name}={value.value:g}" for value in condition.values]
    if condition.sample:
        parts.append(f"sample {condition.sample}")
    return ", ".join(parts)


def merge(
    reports: Sequence[spec_report_pb2.SpecReport],
) -> list[spec_report_pb2.SpecReport]:
    """The reports of each check, its shards' combined, without losing any
    shard's worst case: one report per block, PDK, module and netlist."""
    merged: dict[tuple[str, str, str, int], spec_report_pb2.SpecReport] = {}
    for report in reports:
        key = (report.block, report.pdk, report.module, report.netlist)
        if key not in merged:
            merged[key] = spec_report_pb2.SpecReport()
            merged[key].CopyFrom(report)
            continue
        target = merged[key]
        if target.lvs != report.lvs:
            raise ValueError("cannot combine shards with different LVS reports")
        target.measurements.extend(report.measurements)
        target.errors.extend(report.errors)
        summaries = {(s.test, s.label): s for s in target.expectations}
        for summary in report.expectations:
            previous = summaries.get((summary.test, summary.label))
            if previous is None:
                added = target.expectations.add()
                added.CopyFrom(summary)
                summaries[(summary.test, summary.label)] = added
                continue
            previous.evaluations += summary.evaluations
            previous.failures += summary.failures
            previous.passed = previous.passed and summary.passed
            margin = summary.worst.relative_margin
            if math.isnan(margin) or margin < previous.worst.relative_margin:
                previous.worst.CopyFrom(summary.worst)
    return list(merged.values())


def _condition(
    result: spec_report_pb2.Measurement | spec_report_pb2.TestError,
) -> spec_report_pb2.Condition | None:
    """The condition of a measurement or an error, or None for an error of
    no condition's, such as the generator's not being deterministic."""
    return result.condition if result.HasField("condition") else None


def _where(test: str, condition: spec_report_pb2.Condition | None) -> str:
    return f"{test} [{describe_condition(condition)}]" if condition else test


def failures(report: spec_report_pb2.SpecReport) -> list[str]:
    """What fails in `report`: each failed measurement, with its condition,
    value and limit, then each error, with its message."""
    found = [
        f"{_where(m.test, _condition(m))} {m.label} = {describe_value(m)}, "
        f"limit {describe_limit(m.limit)}"
        for m in report.measurements
        if not m.passed
    ]
    found += [f"{_where(e.test, _condition(e))}: {e.message}" for e in report.errors]
    return found


def print_summary(report: spec_report_pb2.SpecReport) -> None:
    when = (
        "after layout"
        if report.netlist == spec_report_pb2.SpecReport.EXTRACTED
        else "before layout"
    )
    print(f"Spec report for {report.block} on {report.pdk} ({report.module}), {when}:")
    for summary in report.expectations:
        worst = summary.worst
        status = "PASS" if summary.passed else "FAIL"
        print(
            f"  {status} {summary.test}/{summary.label}: worst "
            f"{describe_value(worst)} ({describe_limit(worst.limit)}, "
            f"margin {worst.relative_margin:+.1%}) over {summary.evaluations} "
            f"conditions"
        )
    for error in report.errors:
        lines = error.message.splitlines() or [""]
        print(f"  ERROR {error.test}: {lines[-1]}")


def read(paths: Sequence[str]) -> list[spec_report_pb2.SpecReport]:
    """The reports at `paths`, each its path in the runfiles or a path."""
    files = runfiles.Create()
    reports = []
    for path in paths:
        located = files.Rlocation(path) if files is not None else None
        reports.append(
            text_format.Parse(
                Path(located or path).read_text(), spec_report_pb2.SpecReport()
            )
        )
    return reports


def select(
    report: spec_report_pb2.SpecReport, tests: Sequence[str]
) -> spec_report_pb2.SpecReport:
    """`report` with only the results of `tests`, and the check's own
    errors (`reports.CHECKS`), which are of no method."""
    chosen = spec_report_pb2.SpecReport()
    chosen.CopyFrom(report)
    del chosen.measurements[:]
    del chosen.errors[:]
    chosen.measurements.extend(m for m in report.measurements if m.test in tests)
    chosen.errors.extend(
        e for e in report.errors if e.test in tests or e.test in CHECKS
    )
    return chosen


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("reports", nargs="+")
    parser.add_argument("--test", action="append", default=[])
    args = parser.parse_args(argv)
    checks = merge(read(args.reports))
    if len(checks) != 1:
        print(
            "the reports are of more than one check: "
            + "; ".join(f"{r.block} on {r.pdk}, {r.module}" for r in checks),
            file=sys.stderr,
        )
        return 1
    (report,) = checks
    if args.test:
        known = {m.test for m in report.measurements} | {
            e.test for e in report.errors if e.test not in CHECKS
        }
        unknown = sorted(set(args.test) - known)
        if unknown:
            print(
                f"the reports have no test {', '.join(unknown)}; they have "
                f"{', '.join(sorted(known))}",
                file=sys.stderr,
            )
            return 1
        report = select(report, args.test)
    # Its shards' summaries, in order.
    summarize(report)
    print_summary(report)
    found = failures(report)
    if not report.measurements and not report.errors:
        found.append("the reports record no evaluation")
    if found:
        print(f"\n{len(found)} failure(s):")
        for failure in found:
            print(failure)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
