# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Renders spec reports as a datasheet, combining any check shards.

    bazel run //ledare/spec:datasheet -- --sweep-variant wn1p2um_wp3p0um \\
        bazel-bin/scratch/sweeps/inverter/widths_all.txtpb

prints the datasheet of a sweep's variant from its SweepReports, one a
PDK: each a `ledare_sweep`'s record, `<name>_all.txtpb`, or an in-process
sweep's `report.txtpb` that an earlier revision saved. With --output it
writes it to a file, which --check with --output checks without writing.
Without --sweep-variant it prints the datasheet of SpecReports. Relative
paths are taken from the directory `bazel run` was started in.

It writes no file of SpecReports: a block's qualification table is rendered
from the reports that its spec checks' actions wrote, by its own binary,
which depends on them (`name_qualification_table` of `ledare_block`;
ledare/spec/qualification.py), never from files that an earlier build
left in `bazel-testlogs` or `bazel-bin` (decisions/specs.md, "A block's
qualification table is rendered from its reports, ...").
"""

from __future__ import annotations

import argparse
import os
import sys
from collections.abc import Collection, Iterable, Mapping, Sequence
from pathlib import Path

from google.protobuf import text_format

from ledare.spec import measurement_pb2, prefixes, spec_report_pb2
from ledare.spec.reading import (
    describe_chosen,
    describe_condition,
    describe_extractions,
    describe_left_to_layout,
    describe_postlayout_subsets,
    describe_supply_caps,
    describe_unsimulated,
    merge,
)
from ledare.sweep import sweep_pb2


def _describe_collection_reduction(
    reduction: measurement_pb2.CollectionReduction,
) -> str:
    """Words for a collection reduction's member record, matching words.rs."""
    kind = {
        measurement_pb2.GREATEST: "greatest",
        measurement_pb2.LEAST: "least",
        measurement_pb2.PEAK_TO_PEAK: "peak-to-peak",
        measurement_pb2.GREATEST_TO_LEAST_RATIO: "greatest-to-least ratio",
    }.get(reduction.kind, "reduction")
    count = reduction.count
    if reduction.HasField("nan"):
        return f"the {kind} of {count}, NaN at [{reduction.nan}]"
    has_least = reduction.HasField("least")
    has_greatest = reduction.HasField("greatest")
    if has_least and has_greatest:
        return f"the {kind} of {count}, [{reduction.least}] to [{reduction.greatest}]"
    if has_greatest:
        return f"the {kind} of {count}, at [{reduction.greatest}]"
    if has_least:
        return f"the {kind} of {count}, at [{reduction.least}]"
    return f"the {kind} of {count}"


def _quantity(value: float, unit: str, quantity: bool = False) -> str:
    """A value with its unit. Of a quantity (`Measurement.quantity`), the
    prefix that the library chooses (`prefixes.quantity_text`), as "44 ps"
    of 4.4e-11 s, "500 uV" of 0.5 mV and "0.5 dBm" of 0.5 dBm. A
    functional check's number, which has no unit, as recorded, "1"; every other figure that a report of this revision holds is a quantity. A number with a unit string, which only a report that an earlier revision saved holds, as the command line may read, prints as recorded too."""
    if quantity:
        return prefixes.quantity_text(value, unit, 4)
    return prefixes.joined(f"{value:.4g}", unit)


def _limit(limit: measurement_pb2.Limit, unit: str, quantity: bool = False) -> str:
    kind = limit.WhichOneof("kind")
    if kind == "at_least":
        return "≥ " + _quantity(limit.at_least, unit, quantity)
    if kind == "at_most":
        return "≤ " + _quantity(limit.at_most, unit, quantity)
    low = _quantity(limit.between.low, unit, quantity)
    return f"{low} to {_quantity(limit.between.high, unit, quantity)}"


def _verified(report: spec_report_pb2.SpecReport) -> bool:
    """Whether a post-layout report comes with a passing LVS report."""
    return report.lvs.netlists_match and report.lvs.properties_match


# What a column's heading calls each level of `pex` that reduces the wiring.
_REDUCTIONS = {
    spec_report_pb2.Pex.REDUCED: "reduced",
    spec_report_pb2.Pex.AGGRESSIVELY_REDUCED: "aggressively reduced",
    spec_report_pb2.Pex.CAPACITANCE_ONLY: "reduced to capacitance alone",
}


def _wiring(forms: Iterable[spec_report_pb2.ChildForm]) -> str:
    """What `forms` add to a column of a schematic: its blocks' extractions,
    and the coarsest level that any of them was reduced to."""
    pending = [form for form in forms if not form.unplaced]
    used = set()
    while pending:
        form = pending.pop()
        pending.extend(child for child in form.children if not child.unplaced)
        if form.form == spec_report_pb2.ChildForm.EXTRACTED:
            used.add(form.pex.used)
    reduction = _REDUCTIONS.get(max(used, default=spec_report_pb2.Pex.FULL))
    if reduction:
        return f", **wiring of blocks below it {reduction}**"
    return ", extracted wiring of blocks below it" if used else ""


def _column(report: spec_report_pb2.SpecReport) -> str:
    if report.netlist == spec_report_pb2.SpecReport.EXTRACTED:
        found = f"{report.pdk} post-layout"
        if not _verified(report):
            found += ", **UNVERIFIED**"
        reduction = _REDUCTIONS.get(report.pex.used)
        if reduction:
            found += (
                f", **wiring {reduction} from {report.pex.extracted_nodes} nodes "
                f"to {report.pex.simulated_nodes}**"
            )
        return found
    return report.pdk + _wiring(report.child_forms)


# The marks of a row's notes, in their order, each doubled after the last.
_MARKS = "†‡§¶"


def _mark(number: int) -> str:
    """The mark of note `number`, from 1: "†", then "‡", "§", "¶", "††"."""
    return _MARKS[(number - 1) % len(_MARKS)] * ((number - 1) // len(_MARKS) + 1)


def generated(rendered: str, by: str) -> str:
    """A generated file's text: a datasheet, `rendered`, after a comment that
    says what writes it, `by`."""
    return f"<!-- Generated by {by}; do not edit by hand. -->\n\n" + rendered


def _error_covers(error: spec_report_pb2.TestError, test: str, label: str) -> bool:
    """Whether `error` accounts for a missing summary of `(test, label)`."""
    if error.test != test:
        return False
    if not error.label or error.label == label:
        return True
    if "{}" in error.label:
        prefix, suffix = error.label.split("{}", 1)
        return (
            label.startswith(prefix)
            and label.endswith(suffix)
            and len(label) >= len(prefix) + len(suffix)
        )
    return False


def render(
    reports: Sequence[spec_report_pb2.SpecReport],
    unsimulated: Mapping[str, str] = {},
    reasons: Mapping[str, Mapping[str, str]] = {},
    swept: Mapping[str, Collection[str]] = {},
) -> str:
    """The Markdown datasheet of `reports`, which are of one block, whose
    spec checks leave out the tests of the kinds of `unsimulated`, with why,
    as `reading.unsimulated` gives them: they have no rows, which the
    datasheet says (decisions/specs.md, "A target may leave its spec's tests
    of Monte Carlo samples ..."). A test that a check before layout leaves
    out, as it needs the drawn layout (`SpecReport.left_to_layout`), has its
    rows, its cell in that check's column Unchecked, which a note says: left
    to the check after layout where `reports` hold one of its PDK, else
    unchecked, as no layout is drawn, of a sweep's variant without layout.
    The cap on each PDK's supplies is one note, of the tests and measurements
    that any of its reports caps (`reading.describe_supply_caps`). A row whose test rests on a mismatch of
    Ledare's choosing, an estimate of Ledare's or its reading of the PDK's
    documented matching, or would but for the block's decline or its own
    figure, is marked, the mark's sentence a note after the table
    (`reading.describe_chosen`), with why the block declines or overrides
    the estimate, by PDK, then the estimate's name (`reasons`), or, of a
    sweep's variant, whether its sweep's file does, by PDK (`swept`)."""
    reports = merge(reports)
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
    # Each test that a check before layout leaves to the check after layout,
    # Unchecked in its column: its rows, by the labels that the spec gives
    # them, where no other report has a row of the test (decisions/specs.md,
    # "A spec check before layout reads none of the block's layout, ...").
    left = {
        (_column(report), found.test): found
        for report in reports
        for found in report.left_to_layout
    }
    # The PDKs that have a check after layout, which judges what the check
    # before layout leaves out; on any other, nothing judges it.
    drawn = {
        report.pdk
        for report in reports
        if report.netlist == spec_report_pb2.SpecReport.EXTRACTED
    }
    for (_, test), found in left.items():
        if not any(row_test == test for row_test, _ in rows):
            for label in found.labels:
                rows.setdefault((test, label), {})
    # Each mismatch of Ledare's choosing that a test's results rest on, its
    # sentence a note, which marks each row of the test (decisions/specs.md,
    # "A spec check's report names the mismatches of Ledare's choosing
    # ..."): alike before layout and after it, a note once.
    notes: dict[str, int] = {}
    marks: dict[str, list[int]] = {}
    for report in reports:
        sentences = describe_chosen(
            report, reasons.get(report.pdk, {}), swept.get(report.pdk, ())
        )
        for chosen, sentence in zip(report.chosen, sentences):
            # One that nothing rests on, which the spec test refuses, marks
            # no row.
            if not chosen.tests:
                continue
            number = notes.setdefault(sentence, len(notes) + 1)
            for test in chosen.tests:
                if number not in marks.setdefault(test, []):
                    marks[test].append(number)
    subsets: dict[tuple[str, str], spec_report_pb2.PostlayoutSubset] = {
        (_column(report), subset.test): subset
        for report in reports
        for subset in report.postlayout_subsets
    }
    cell_marks: dict[tuple[str, str], list[int]] = {}
    for report in reports:
        column = _column(report)
        for subset, sentence in zip(
            report.postlayout_subsets, describe_postlayout_subsets(report)
        ):
            note = f"On {column}, {sentence.rstrip('.')}."
            number = notes.setdefault(note, len(notes) + 1)
            if number not in cell_marks.setdefault((column, subset.test), []):
                cell_marks[(column, subset.test)].append(number)
    # Whether a row is of an expectation held at groups of its test's
    # conditions, which the legend then says.
    grouped = False
    for (test, label), by_column in sorted(rows.items()):
        marked = "".join(_mark(number) for number in sorted(marks.get(test, [])))
        cells = [test.removeprefix("test_") + marked, label]
        for report in reports:
            column = _column(report)
            summary = by_column.get(column)
            if summary is None:
                if (column, test) in left:
                    cells.append(
                        "Unchecked: left to the check after layout"
                        if report.pdk in drawn
                        else "Unchecked: no layout is drawn"
                    )
                    continue
                cells.append(
                    "**ERROR**"
                    if any(_error_covers(e, test, label) for e in report.errors)
                    else ""
                )
                continue
            worst = summary.worst
            status = "pass" if summary.passed else "**FAIL**"
            subset = subsets.get((column, test))
            # Of an expectation that reads a reduction over conditions, its
            # evaluations are its groups of the test's conditions.
            if worst.HasField("group"):
                grouped = True
                counted = (
                    "1 group"
                    if summary.evaluations == 1
                    else f"{summary.evaluations} groups"
                )
            elif (
                subset is not None and subset.subset_conditions < subset.full_conditions
            ):
                counted = f"{summary.evaluations}/{subset.full_conditions} conditions"
            else:
                conditions = "condition" if summary.evaluations == 1 else "conditions"
                counted = f"{summary.evaluations} {conditions}"
            value = _quantity(worst.value, worst.unit, worst.quantity)
            if worst.HasField("sampled"):
                # A statistic of samples: its estimate, and the bound that
                # the limit is checked against.
                sampled = worst.sampled
                sample_count = str(sampled.samples)
                if subset is not None and subset.samples:
                    full_counts = {
                        s.full_samples
                        for s in subset.samples
                        if s.subset_samples == sampled.samples
                    }
                    if len(full_counts) == 1:
                        sample_count = f"{sampled.samples}/{next(iter(full_counts))}"
                value = (
                    f"{_quantity(sampled.estimate, worst.unit, worst.quantity)}, "
                    f"{sampled.confidence:.0%} bound {value} of "
                    f"{sample_count} samples"
                )
            if worst.HasField("every"):
                # Of several values, which one it is.
                value += f", the worst of {worst.every.count}, at [{worst.every.key}]"
            if worst.HasField("collection_reduction"):
                value += (
                    f", {_describe_collection_reduction(worst.collection_reduction)}"
                )
            cell_mark = "".join(
                _mark(number) for number in sorted(cell_marks.get((column, test), []))
            )
            cells.append(
                f"{value} ({_limit(worst.limit, worst.unit, worst.quantity)}; "
                f"{status}, {counted}){cell_mark}"
            )
        lines.append("| " + " | ".join(cells) + " |")
    lines.append("")
    lines.append(
        "Each value is the worst case over the test's conditions: the evaluation "
        "with the smallest margin to its limit. A statistic of Monte Carlo "
        "samples gives its estimate and its one-sided confidence bound, which "
        "the limit is checked against. Of several values, every one of which "
        "an expectation holds to its limit, it gives how many there are and the "
        "one nearest failing, by its key or position: the worst of 8, at [3]."
        + (
            " Of an expectation that reduces over its test's conditions, the "
            "worst of its groups: each of the conditions alike in the axes that "
            "it keeps."
            if grouped
            else ""
        )
    )
    for pdks, lead in (
        (
            drawn,
            "Unchecked before layout: the check before layout reads none of the "
            "block's layout, so it leaves the tests that need the drawn layout to "
            "the check after layout, which judges them: ",
        ),
        (
            {report.pdk for report in reports} - drawn,
            "Unchecked: the check before layout reads none of the block's layout, "
            "and no layout is drawn, so nothing judges the tests that need it: ",
        ),
    ):
        said = dict.fromkeys(
            f"on {report.pdk}, {sentence}"
            for report in reports
            if report.pdk in pdks
            for sentence in describe_left_to_layout(report)
        )
        if said:
            lines.append("")
            lines.append(lead + "; ".join(said) + ".")
    for report in reports:
        extractions = describe_extractions(report)
        if extractions:
            lines.append("")
            lines.append(f"On {report.pdk}: {extractions}.")
    if unsimulated:
        lines.append("")
        lines.append(
            "Unchecked: the block's spec checks leave out some of its tests, "
            "which have no rows. " + ". ".join(describe_unsimulated(unsimulated)) + "."
        )
    # The cap on the supplies of each PDK whose tests or measurements it
    # lowers, once, of those that it lowers before layout or after it: a test that the
    # check before layout leaves out is capped only after layout.
    for capped in describe_supply_caps(reports):
        lines.append("")
        lines.append(capped)
    for sentence, number in notes.items():
        lines.append("")
        lines.append(f"{_mark(number)} {sentence}")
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
        counted = "1 error" if len(errors) == 1 else f"{len(errors)} errors"
        lines.append("")
        lines.append(f"The spec's tests and checks record {counted}:")
        lines.append("")
        for column, error in errors:
            where = (
                f"{error.test}/{error.label}"
                if error.label and error.HasField("condition")
                else error.test
            )
            if error.HasField("condition"):
                where += f" [{describe_condition(error.condition)}]"
            detail = error.message.replace("|", "\\|").replace("\n", "<br>")
            lines.append(f"- {column}, {where}: {detail}")
    return "\n".join(lines) + "\n"


def _variant_block(
    report: sweep_pb2.SweepReport, variant: sweep_pb2.VariantReport
) -> str:
    """The block that the spec reports of `variant`, of the sweep's record
    `report`, must name: the variant's own target, which a `ledare_sweep`'s
    record names (`VariantReport.target`), or, of an in-process sweep's
    record, which names none, the sweep's block, as it checked its variants
    as the block."""
    return variant.target or report.block


def render_variant(reports: Sequence[sweep_pb2.SweepReport], name: str) -> str:
    """A sweep point's checks and electrical results, across its PDKs.

    Each spec report of the variant must name it on the record's PDK
    (`_variant_block`); a `ledare_sweep`'s, of the variant's own target,
    render under the swept block, as an in-process sweep's did, so that the
    columns of its PDKs, each of a sweep of its own, are one block's."""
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
        block = _variant_block(report, variant)
        for field in ("schematic", "extracted"):
            if variant.HasField(field):
                spec = spec_report_pb2.SpecReport()
                spec.CopyFrom(getattr(variant, field))
                if (spec.block, spec.pdk) != (block, report.pdk):
                    raise ValueError(
                        f"{report.pdk}/{name}: spec identity differs from sweep: "
                        f"its {field} report is of {spec.block} on "
                        f"{spec.pdk or 'no PDK'}, not {block} on {report.pdk}"
                        + (
                            ""
                            if variant.target
                            else " (a ledare_sweep's record names each variant's "
                            "target; build again one that names none)"
                        )
                    )
                if field == "extracted" and spec.lvs != variant.lvs:
                    raise ValueError(f"{report.pdk}/{name}: inconsistent LVS reports")
                spec.block = report.block
                specs.append(spec)
    lines.extend(
        [
            "",
            "Matching and parasitic checks count every reported shortfall, including known exceptions. Missing checks are marked —. These results describe this sweep point; adopting it still requires the block's tests.",
            "",
            render(
                specs,
                swept={
                    report.pdk: [
                        *report.declined_estimates,
                        *report.estimate_overrides,
                    ]
                    for report in reports
                },
            ),
        ]
    )
    return "\n".join(lines)


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("reports", nargs="+")
    parser.add_argument(
        "--output", help="write a sweep variant's datasheet to this file"
    )
    parser.add_argument(
        "--check", action="store_true", help="fail if --output is stale"
    )
    parser.add_argument("--sweep-variant", help="read this variant from SweepReports")
    args = parser.parse_args(argv)
    if args.check and not args.output:
        parser.error("--check requires --output")
    if args.output and not args.sweep_variant:
        parser.error(
            "--output writes a sweep's variant (--sweep-variant): a block's table "
            "of its spec reports is rendered by its `<name>_qualification_table` "
            "(ledare_block)"
        )
    base = Path(os.environ.get("BUILD_WORKING_DIRECTORY", "."))
    try:
        paths = [base / name for name in args.reports]
        if args.sweep_variant:
            sweeps = [
                text_format.Parse(path.read_text(), sweep_pb2.SweepReport())
                for path in paths
            ]
            rendered = render_variant(sweeps, args.sweep_variant)
        else:
            rendered = render(
                [
                    text_format.Parse(path.read_text(), spec_report_pb2.SpecReport())
                    for path in paths
                ]
            )
        if args.output:
            rendered = generated(rendered, "//ledare/spec:datasheet")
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
