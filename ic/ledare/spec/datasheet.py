"""Renders spec reports as a datasheet, combining any check shards.

    bazel run //ic/ledare/spec:datasheet -- \\
        bazel-testlogs/ic/blocks/inverter/inverter_sky130A/test.outputs/spec_report*.textproto \\
        bazel-testlogs/ic/blocks/inverter/inverter_gf180mcuD/test.outputs/spec_report*.textproto

Pass test.outputs directories to include shards recursively. --output writes a
generated qualification file; --check with --output checks it without writing.
--sweep-variant NAME reads that variant from SweepReports instead of SpecReports.
Relative paths are taken from the directory `bazel run` was started in.
"""

from __future__ import annotations

import argparse
import math
import os
import sys
from collections.abc import Sequence
from pathlib import Path

from google.protobuf import text_format

from ic.ledare.spec import prefixes, spec_report_pb2
from ic.ledare.sweep import sweep_pb2

_PREFIXES = (
    (1e-18, "a"),
    (1e-15, "f"),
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
    """A value with an SI prefix, e.g. 4.4e-11 s -> "44 ps". The prefix of a
    unit with a power is raised to it (`prefixes.power`), and the value
    keeps its digits before the point: 4.3e-10 m^2 -> "430 µm^2", 1.2345e-8
    m^2 -> "12345 µm^2"."""
    if not unit or value == 0:
        return f"{value:.4g} {unit}".strip()
    n = prefixes.power(unit)
    scale, prefix = _PREFIXES[0]
    for candidate, candidate_prefix in _PREFIXES:
        if abs(value) >= candidate**n:
            scale, prefix = candidate, candidate_prefix
    scaled = value / scale**n
    if abs(scaled) >= 1e4:
        return f"{scaled:.0f} {prefix}{unit}"
    return f"{scaled:.4g} {prefix}{unit}"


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


def _merge_shards(
    reports: Sequence[spec_report_pb2.SpecReport],
) -> list[spec_report_pb2.SpecReport]:
    """Combine partial summaries without losing any shard's worst case."""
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


def render(reports: Sequence[spec_report_pb2.SpecReport]) -> str:
    """The Markdown datasheet of `reports`, which are of one block."""
    reports = _merge_shards(reports)
    blocks = sorted({report.block for report in reports})
    if len(blocks) != 1:
        raise ValueError("a datasheet needs reports of exactly one block")
    reports.sort(key=lambda report: (report.pdk, report.netlist, report.module))
    columns = [(report.pdk, report.netlist) for report in reports]
    if len(set(columns)) != len(columns) or len({_column(r) for r in reports}) != len(
        reports
    ):
        raise ValueError(
            "different modules share a PDK/netlist column; render variants separately"
        )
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
                cells.append(
                    "**ERROR**" if any(e.test == test for e in report.errors) else ""
                )
                continue
            worst = summary.worst
            status = "pass" if summary.passed else "**FAIL**"
            conditions = "condition" if summary.evaluations == 1 else "conditions"
            value = _quantity(worst.value, worst.unit)
            if worst.HasField("sampled"):
                # A statistic of samples: its estimate, and the bound that
                # the limit is checked against.
                sampled = worst.sampled
                value = (
                    f"{_quantity(sampled.estimate, worst.unit)}, "
                    f"{sampled.confidence:.0%} bound {value} of "
                    f"{sampled.samples} samples"
                )
            cells.append(
                f"{value} ({_limit(worst.limit, worst.unit)}; "
                f"{status}, {summary.evaluations} {conditions})"
            )
        lines.append("| " + " | ".join(cells) + " |")
    lines.append("")
    lines.append(
        "Each value is the worst case over the test's conditions: the evaluation "
        "with the smallest margin to its limit. A statistic of Monte Carlo "
        "samples gives its estimate and its one-sided confidence bound, which "
        "the limit is checked against."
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
    errors = [(_column(report), error) for report in reports for error in report.errors]
    if errors:
        lines.append("")
        lines.append(
            f"{len(errors)} test evaluation(s) raised errors; see the test logs."
        )
        lines.append("")
        for column, error in errors:
            detail = error.message.replace("|", "\\|").replace("\n", "<br>")
            lines.append(f"- {column}, {error.test}: {detail}")
    return "\n".join(lines) + "\n"


def render_variant(reports: Sequence[sweep_pb2.SweepReport], name: str) -> str:
    """A sweep point's checks and electrical results, across its PDKs."""
    if len({report.pdk for report in reports}) != len(reports):
        raise ValueError("supply one SweepReport per PDK")
    specs: list[spec_report_pb2.SpecReport] = []
    lines = [
        f"# {name}",
        "",
        "| PDK | Size (µm) | DRC violations | LVS | Matching shortfalls | Parasitic checks |",
        "|---|---|---|---|---|---|",
    ]
    for report in sorted(reports, key=lambda r: r.pdk):
        found = [variant for variant in report.variants if variant.name == name]
        if len(found) != 1:
            raise ValueError(f"{report.pdk}: expected one variant named {name}")
        variant = found[0]
        layout = variant.HasField("drc")
        size = f"{variant.width_um:g} × {variant.height_um:g}" if layout else "—"
        drc = str(variant.drc.violations) if layout else "—"
        lvs = "—"
        if variant.HasField("lvs"):
            lvs = (
                "pass"
                if variant.lvs.netlists_match and variant.lvs.properties_match
                else "**FAIL**"
            )
        matching = "—"
        if variant.HasField("matching"):
            matching = (
                "**ERROR**"
                if variant.matching.error
                or variant.matching.unknown
                or variant.matching.untested
                else str(
                    sum(
                        not rule.passed
                        for group in variant.matching.groups
                        for rule in group.rules
                    )
                )
            )
            unchecked = sum(bool(group.unchecked) for group in variant.matching.groups)
            if unchecked:
                matching += f"; {unchecked} groups unchecked"
        symmetry = "—"
        if variant.HasField("symmetry"):
            rules = [rule for group in variant.symmetry.groups for rule in group.rules]
            short = sum(bool(rule.shortfalls) for rule in rules)
            unchecked = sum(bool(rule.not_checked) for rule in rules) + sum(
                bool(group.not_checked) for group in variant.symmetry.groups
            )
            symmetry = f"{len(variant.symmetry.mismatches)} mismatches of {variant.symmetry.compared} mirror comparisons; {short} shortfalls; {unchecked} unchecked"
        lines.append(
            f"| {report.pdk} | {size} | {drc} | {lvs} | {matching} | {symmetry} |"
        )
        if variant.error or variant.undeclared_error or variant.undeclared:
            raise ValueError(
                f"{report.pdk}/{name}: variant has errors or undeclared children; inspect its SweepReport"
            )
        for field in ("schematic", "extracted"):
            if variant.HasField(field):
                spec = spec_report_pb2.SpecReport()
                spec.CopyFrom(getattr(variant, field))
                if spec.block != report.block or spec.pdk != report.pdk:
                    raise ValueError(
                        f"{report.pdk}/{name}: spec identity differs from sweep"
                    )
                if field == "extracted" and spec.lvs != variant.lvs:
                    raise ValueError(f"{report.pdk}/{name}: inconsistent LVS reports")
                specs.append(spec)
    lines.extend(
        [
            "",
            "Matching and parasitic checks count every reported shortfall, including known exceptions. Missing checks are marked —. These results describe this sweep point; adopting it still requires the block's tests.",
            "",
            render(specs),
        ]
    )
    return "\n".join(lines)


def _sources(base: Path, names: Sequence[str]) -> list[Path]:
    """Expand output directories, deduplicating overlapping shard paths."""
    paths: set[Path] = set()
    for name in names:
        path = base / name
        found = (
            sorted(path.rglob("spec_report*.textproto")) if path.is_dir() else [path]
        )
        if not found:
            raise ValueError(f"{name}: no spec reports found")
        paths.update(p.resolve() for p in found)
    return sorted(paths)


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("reports", nargs="+")
    parser.add_argument(
        "--output", help="write a generated Markdown qualification file"
    )
    parser.add_argument(
        "--check", action="store_true", help="fail if --output is stale"
    )
    parser.add_argument("--sweep-variant", help="read this variant from SweepReports")
    args = parser.parse_args(argv)
    if args.check and not args.output:
        parser.error("--check requires --output")
    base = Path(os.environ.get("BUILD_WORKING_DIRECTORY", "."))
    try:
        paths = _sources(base, args.reports)
        if args.sweep_variant:
            sweeps = [
                text_format.Parse(path.read_text(), sweep_pb2.SweepReport())
                for path in paths
            ]
            rendered = render_variant(sweeps, args.sweep_variant)
        else:
            reports = [
                text_format.Parse(path.read_text(), spec_report_pb2.SpecReport())
                for path in paths
            ]
            rendered = render(reports)
        if args.output:
            rendered = (
                "<!-- Generated by //ic/ledare/spec:datasheet; do not edit by hand. -->\n\n"
                + rendered
            )
            output = base / args.output
            if args.check:
                if not output.exists() or output.read_text() != rendered:
                    print(
                        f"{args.output}: stale; rerun this command without --check",
                        file=sys.stderr,
                    )
                    return 1
            else:
                output.write_text(rendered)
        else:
            sys.stdout.write(rendered)
    except (OSError, ValueError, text_format.ParseError) as error:
        print(error, file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
