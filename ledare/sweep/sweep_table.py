# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The table of a sweep of Bazel targets (`ledare_sweep`): a SweepReport
assembled of its variants' reports, rendered by the sweep's own `table`
(ledare/sweep/sweep.py), with the same columns, legends and lists as a sweep
in process writes.

Two programs run it. `<name>_all`'s action gives it each entry's report
(`--report`), where every report built. The reader, `<name>_table`, reads a
build's event file (`--events`) by the sweep's manifest (`--manifest`), the
reports that built and each failure, as ledare/sweep/events.py attributes
them: a report's failure is its own check's, in its column, as its record's
field for it holds it, the variant's other columns standing; the failure of
one of a variant's own targets is the variant's error, once.

    bazel build --keep_going --build_event_json_file=/tmp/widths.json \\
      //scratch/sweeps/inverter:widths
    bazel run //scratch/sweeps/inverter:widths_table -- --events=/tmp/widths.json
"""

from __future__ import annotations

import argparse
import os
import sys
from collections.abc import Mapping, Sequence
from pathlib import Path

from google.protobuf import text_format
from google.protobuf.descriptor import FieldDescriptor
from google.protobuf.message import Message
from python.runfiles import runfiles

from ledare import arguments, exceptions_pb2
from ledare.layout import cell as cell_lib
from ledare.layout import cell_pb2
from ledare.signoff.reading_tests.arguments import TransientFigure
from ledare.spec import reading, spec_report_pb2
from ledare.sweep import events, sweep, sweep_pb2

# The checks whose reports are spec reports, text, a shard a file.
_SPEC_CHECKS = ("schematic", "extracted")

# The sweep's own entry, of no variant's, of its estimates: its extraction's
# files of what its exceptions file declines and overrides, which its record
# names (`ledare_sweep`'s `exceptions`).
_ESTIMATES = ("", "estimates")


def _located(path: str) -> Path:
    """A file that an argument names: an absolute path, as given, or one in
    the runfiles, by its path there."""
    if os.path.isabs(path):
        return Path(path)
    files = runfiles.Create()
    found = files.Rlocation(path) if files is not None else None
    if found is None or not Path(found).exists():
        raise FileNotFoundError(f"{path} is not in the runfiles")
    return Path(found)


def _user_path(path: str) -> Path:
    """`path` relative to where `bazel run` was invoked, or to the working
    directory of an action."""
    return Path(os.environ.get("BUILD_WORKING_DIRECTORY", "."), path)


def figures_of(path: Path | None) -> dict[str, TransientFigure]:
    """The block's own figures for its devices' transients on the sweep's
    process, by device class, from its extraction's file of them
    (`TransientFigures`), by which `volts` counts the voltages as its voltage
    test holds them; none without a file."""
    if path is None:
        return {}
    found = exceptions_pb2.TransientFigures.FromString(path.read_bytes())
    return {
        figure.device_class: TransientFigure(figure.peak, figure.duty, figure.why)
        for figure in found.figures
    }


def _holder(message: Message) -> str | None:
    """The field of a check's report that holds why the check couldn't
    measure: its `error`; an LVS report's `result`; its repeated `errors`,
    a spec report's test errors or the sign-off report's reasons; or None,
    as DRC's and symmetry's have none."""
    assert message.DESCRIPTOR is not None
    fields = message.DESCRIPTOR.fields_by_name
    if "error" in fields and fields["error"].type == FieldDescriptor.TYPE_STRING:
        return "error"
    if "result" in fields:
        return "result"
    if "errors" in fields and fields["errors"].message_type is not None:
        return "errors"
    return None


def record_failure(
    variant: sweep_pb2.VariantReport, check: str, words: str, pdk: str
) -> None:
    """A check of `variant` whose report failed to build, `words` why, as its
    record holds a check that couldn't measure, so that its column says so
    and the variant's other columns stand: in its report's field for it
    (`_holder`), with its process, an LVS report's `result` making its
    column `FAIL`; for a report without such a field, DRC's and symmetry's,
    and for the layout, in the record's `check_errors`, which the table
    shows as "error" in the column and lists (sweep.py's `table`), leaving
    the report unset."""
    message: Message | None = None if check == "layout" else getattr(variant, check)
    holder = None if message is None else _holder(message)
    if message is None or holder is None:
        variant.check_errors[check] = words
        return
    assert message.DESCRIPTOR is not None
    if "pdk" in message.DESCRIPTOR.fields_by_name:
        setattr(message, "pdk", pdk)
    if holder != "errors":
        setattr(message, holder, words)
        return
    element = getattr(message, "errors").add()
    named = element.DESCRIPTOR.fields_by_name
    if "test" in named:
        # No test's: every cell of the report is the error, and the spec
        # errors under the table list it (`sweep.UNBUILT`).
        element.test = sweep.UNBUILT
    for which in ("message", "reason"):
        if which in named:
            setattr(element, which, words)
            break


def _spec_report(paths: Sequence[Path]) -> spec_report_pb2.SpecReport:
    """A spec check's report of its shards' files, merged as a check's
    readers merge them (`reading.merge`)."""
    shards = [
        text_format.Parse(path.read_text(), spec_report_pb2.SpecReport())
        for path in sorted(paths)
    ]
    if len(shards) == 1:
        return shards[0]
    merged = reading.merge(shards)
    if len(merged) != 1:
        raise ValueError(f"{len(paths)} shards of one check gave {len(merged)} reports")
    return merged[0]


def assemble(
    block: str,
    pdk: str,
    variants: Sequence[str],
    reports: Sequence[tuple[str, str, Path]],
    failures: Mapping[tuple[str, str], str],
    errors: Mapping[str, str],
    children: Sequence[tuple[str, str, str]] = (),
    estimates: Sequence[exceptions_pb2.TakenEstimates] = (),
) -> sweep_pb2.SweepReport:
    """The record of a sweep: each of `variants`, in their order, of its
    reports' files, each (variant, check, path); each failure of a report,
    by variant and check, as `record_failure` records it; each variant's
    own error; each variant's child variants, each (variant, field, label);
    and what the sweep's own file declines and overrides of Ledare's
    estimates, of its extraction's files of each kind, which the legend
    says are the sweep's. A variant's size is its layout's cells' box, as a
    sweep in process measures its drawn cell's."""
    report = sweep_pb2.SweepReport(block=block, pdk=pdk)
    for taken in estimates:
        report.declined_estimates.extend(taken.declined)
        for found in taken.overridden:
            report.estimate_overrides[found.estimate] = found.value
    by_name: dict[str, sweep_pb2.VariantReport] = {}

    def of(name: str) -> sweep_pb2.VariantReport:
        if name not in by_name:
            by_name[name] = report.variants.add(name=name)
        return by_name[name]

    for name in variants:
        of(name)
    grouped: dict[tuple[str, str], list[Path]] = {}
    for variant, check, path in reports:
        grouped.setdefault((variant, check), []).append(path)
    for (name, check), paths in grouped.items():
        variant = of(name)
        if check in _SPEC_CHECKS:
            getattr(variant, check).CopyFrom(_spec_report(paths))
        elif check == "layout":
            (path,) = paths
            library = cell_pb2.Library.FromString(path.read_bytes())
            box = cell_lib.from_library(library).bbox
            variant.width_um, variant.height_um = box.width / 1000, box.height / 1000
        else:
            (path,) = paths
            getattr(variant, check).MergeFromString(path.read_bytes())
    for (name, check), words in sorted(failures.items()):
        record_failure(of(name), check, words, pdk)
    for name, words in sorted(errors.items()):
        of(name).error = words
    for name, field, label in children:
        of(name).children[field] = label
    return report


def estimates_lines(report: sweep_pb2.SweepReport) -> list[str]:
    """The lines under the table that say that the sweep's own estimates
    failed to build, so that the legend can't say which of what its variants
    take of Ledare's estimates are the sweep's, or none."""
    if not report.estimates_error:
        return []
    return [
        "",
        "Estimates: the sweep's own declines and overrides of Ledare's estimates "
        "failed to build, so the legend can't say which are the sweep's:",
        "  " + (report.estimates_error.splitlines() or [""])[-1],
    ]


def child_lines(report: sweep_pb2.SweepReport) -> list[str]:
    """The lines under the table that name each variant's child variants,
    the variants of the block's children that the sweep made, which each
    variant places in place of the block's child, a line each, or none."""
    found = [
        f"  {variant.name}: {field}: {label}"
        for variant in report.variants
        for field, label in sorted(variant.children.items())
    ]
    if not found:
        return []
    return [
        "",
        "Child variants: the variants of the block's children that the sweep made, "
        "which each variant places in place of the block's child:",
        *found,
    ]


def parser() -> argparse.ArgumentParser:
    """The table program's command line: what the sweep's rules give it of
    its block (`_sweep_table_arguments` in ledare/ledare.bzl), and its reports
    or an event file."""
    parser = argparse.ArgumentParser(
        description="Writes the table of a sweep of Bazel targets (ledare_sweep).",
    )
    parser.add_argument("--block", required=True, help="the swept block's label")
    parser.add_argument("--pdk", required=True)
    parser.add_argument(
        "--pool-check",
        action="append",
        default=[],
        dest="pool_checks",
        help="check|program module|[cells], each check that `volts` counts",
    )
    parser.add_argument(
        "--no-layout",
        action="store_false",
        dest="layout",
        help="the sweep draws no layout (layout = False): no column of a "
        "layout's checks",
    )
    parser.add_argument(
        "--transient-figures",
        help="the block's figures for its devices' transients on the PDK, by "
        "its path in the runfiles",
    )
    parser.add_argument(
        "--transient-figures-file",
        help="the same, by its path, of the table's action",
    )
    parser.add_argument(
        "--variant",
        action="append",
        default=[],
        dest="variants",
        help="the sweep's variants, in its order, of the table's action",
    )
    parser.add_argument(
        "--report",
        action="append",
        default=[],
        dest="reports",
        help="variant|check|path, each file of each report, of the table's action",
    )
    parser.add_argument(
        "--events",
        help="a build's event file (--build_event_json_file), which the "
        "reader reads by the manifest",
    )
    parser.add_argument(
        "--manifest",
        help="the sweep's manifest, `<name>_manifest.txtpb`, by its path in "
        "the runfiles, or absolute",
    )
    parser.add_argument(
        "--child",
        action="append",
        default=[],
        dest="children",
        help="variant|field|label, each variant's child variant",
    )
    parser.add_argument(
        "--sweep-estimates-file",
        action="append",
        default=[],
        help="what the sweep's own file declines and overrides of Ledare's "
        "estimates of a kind, a TakenEstimates, by its path, of the table's "
        "action; the reader reads them by the build's events",
    )
    parser.add_argument("--table", help="where to write the table")
    parser.add_argument("--record", help="where to write the record, a SweepReport")
    return parser


def main(argv: Sequence[str]) -> int:
    args = arguments.parse(parser(), argv)
    figures_path = (
        Path(args.transient_figures_file)
        if args.transient_figures_file
        else _located(args.transient_figures)
        if args.transient_figures
        else None
    )
    pool_checks = [sweep.PoolCheck.parse(found) for found in args.pool_checks]
    reports = []
    for found in args.reports:
        variant, check, path = found.split("|", 2)
        reports.append((variant, check, Path(path)))
    variants = list(args.variants)
    failures: dict[tuple[str, str], str] = {}
    errors: dict[str, str] = {}
    estimate_paths = [Path(found) for found in args.sweep_estimates_file]
    estimates_error = ""
    if args.events:
        if not args.manifest:
            raise SystemExit("--events needs the sweep's --manifest")
        manifest = events.manifest_of(_located(args.manifest))
        read = events.read(_user_path(args.events), manifest)
        # The sweep's own estimates, where they built, and why not, apart
        # from the variants' reports, so that every other check renders.
        reports += [found for found in read.reports if found[:2] != _ESTIMATES]
        estimate_paths += [
            found[2] for found in read.reports if found[:2] == _ESTIMATES
        ]
        failures, errors = dict(read.failures), read.errors
        estimates_error = failures.pop(_ESTIMATES, "")
        variants += [name for name in manifest.variants if name not in variants]
    children: list[tuple[str, str, str]] = []
    for found in args.children:
        variant, field, label = found.split("|", 2)
        children.append((variant, field, label))
    estimates = [
        exceptions_pb2.TakenEstimates.FromString(path.read_bytes())
        for path in estimate_paths
    ]
    record = assemble(
        args.block,
        args.pdk,
        variants,
        reports,
        failures,
        errors,
        children,
        estimates,
    )
    record.estimates_error = estimates_error
    text = "\n".join(
        [
            sweep.table(record, pool_checks, figures_of(figures_path), args.layout),
            *child_lines(record),
            *estimates_lines(record),
        ]
    )
    if args.table:
        _user_path(args.table).write_text(text + "\n")
    if args.record:
        _user_path(args.record).write_text(text_format.MessageToString(record))
    if args.events:
        print(text)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
