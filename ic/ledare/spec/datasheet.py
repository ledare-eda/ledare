"""Renders spec reports as a Markdown datasheet, one column per report.

    bazel run //ic/ledare/spec:datasheet -- \\
        bazel-testlogs/ic/blocks/inverter/inverter_sky130A/test.outputs/spec_report.textproto \\
        bazel-testlogs/ic/blocks/inverter/inverter_gf180mcuD/test.outputs/spec_report.textproto

Relative paths are taken from the directory `bazel run` was started in.
"""

from __future__ import annotations

import os
import sys
from collections.abc import Sequence
from pathlib import Path

from google.protobuf import text_format

from ic.ledare.spec import spec_report_pb2

_PREFIXES = (
    (1e-12, "p"),
    (1e-9, "n"),
    (1e-6, "µ"),
    (1e-3, "m"),
    (1.0, ""),
    (1e3, "k"),
    (1e6, "M"),
    (1e9, "G"),
)


def _quantity(value: float, unit: str) -> str:
    """A value with an SI prefix, e.g. 4.4e-11 s -> "44 ps"."""
    if not unit or value == 0:
        return f"{value:.4g} {unit}".strip()
    scale, prefix = _PREFIXES[0]
    for candidate, candidate_prefix in _PREFIXES:
        if abs(value) >= candidate:
            scale, prefix = candidate, candidate_prefix
    return f"{value / scale:.4g} {prefix}{unit}"


def _limit(limit: spec_report_pb2.Limit, unit: str) -> str:
    kind = limit.WhichOneof("kind")
    if kind == "at_least":
        return "≥ " + _quantity(limit.at_least, unit)
    if kind == "at_most":
        return "≤ " + _quantity(limit.at_most, unit)
    return (
        f"{_quantity(limit.between.low, unit)} to {_quantity(limit.between.high, unit)}"
    )


def _verified(report: spec_report_pb2.SpecReport) -> bool:
    """Whether a post-layout report comes with a passing LVS report."""
    return report.lvs.netlists_match and report.lvs.properties_match


def _column(report: spec_report_pb2.SpecReport) -> str:
    if report.netlist == spec_report_pb2.SpecReport.EXTRACTED:
        if not _verified(report):
            return f"{report.pdk} post-layout, **UNVERIFIED**"
        return f"{report.pdk} post-layout"
    return report.pdk


def render(reports: Sequence[spec_report_pb2.SpecReport]) -> str:
    """The Markdown datasheet of `reports`, which are of one block."""
    blocks = sorted({report.block for report in reports})
    lines = [f"# {', '.join(blocks)}", ""]
    header = ["Test", "Expectation"]
    for report in reports:
        header.append(_column(report))
    lines.append("| " + " | ".join(header) + " |")
    lines.append("|" + "---|" * len(header))
    rows: dict[tuple[str, str], dict[str, spec_report_pb2.ExpectationSummary]] = {}
    for report in reports:
        for summary in report.expectations:
            rows.setdefault((summary.test, summary.label), {})[_column(report)] = (
                summary
            )
    for (test, label), by_column in sorted(rows.items()):
        cells = [test.removeprefix("test_"), label]
        for report in reports:
            summary = by_column.get(_column(report))
            if summary is None:
                cells.append("")
                continue
            worst = summary.worst
            status = "pass" if summary.passed else "**FAIL**"
            conditions = "condition" if summary.evaluations == 1 else "conditions"
            cells.append(
                f"{_quantity(worst.value, worst.unit)} ({_limit(worst.limit, worst.unit)}; "
                f"{status}, {summary.evaluations} {conditions})"
            )
        lines.append("| " + " | ".join(cells) + " |")
    lines.append("")
    lines.append(
        "Each value is the worst case over the test's conditions: the evaluation "
        "with the smallest margin to its limit."
    )
    if any(
        report.netlist == spec_report_pb2.SpecReport.EXTRACTED and not _verified(report)
        for report in reports
    ):
        lines.append("")
        lines.append(
            "UNVERIFIED post-layout results come without a passing LVS report, "
            "so they may not describe the block."
        )
    errors = [error for report in reports for error in report.errors]
    if errors:
        lines.append("")
        lines.append(
            f"{len(errors)} test evaluation(s) raised errors; see the test logs."
        )
    return "\n".join(lines) + "\n"


def main(argv: Sequence[str]) -> int:
    if not argv:
        print(__doc__, file=sys.stderr)
        return 2
    base = Path(os.environ.get("BUILD_WORKING_DIRECTORY", "."))
    reports = [
        text_format.Parse((base / path).read_text(), spec_report_pb2.SpecReport())
        for path in argv
    ]
    sys.stdout.write(render(reports))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
