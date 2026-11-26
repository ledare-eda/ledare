"""The golden test of a check's fixtures' sign-off reports (report_golden.proto):
the part of each report that the sign-off program wrote of a fixture, a
build's output (fixture_files.py), that the package's checks write,
held to the package's golden file, `testdata/<check>_reports_golden.txtpb`,
message by message, so that a change of what the program writes of the
check fails the test with the two files' differences; run with `--update`
through `bazel run`, it writes the golden file into the source tree, which
the MR then shows as a diff (proposals/layout_in_rust.md, step 15j).

A report's part (`part`) is read by the report's own structure: its cell
and PDK; of each list whose messages name a hazard (the findings, the
unchecked hazards, the errors, the estimates) and of the hazards that ran
(`checked`), those of the package's hazards, `--hazard`, each one of the
catalogue's; and the records that the package's checks write, each a field
of the report named by `--record`, one of `RECORDS`, whole. A field of the
report that is none of these is refused (`classified`), so that what a
check's new field holds is never left out unseen. Nothing of another check
is kept, so that a change of another check's output leaves the golden file
as it is; the program's test holds the whole reports of the conformance
fixtures (signoff/program/program_test.py). The file and the reports are
compared as protobuf's text format writes them (`same`), as the file holds
them, so that a report that `--update` wrote passes on the same input.

It judges the program's output against what the package expects, so it is
tagged `judges` and listed in //ledare:judges: no action's program may
contain it (decisions/verification.md, "No action's program contains a
test's judging code").

It takes the layout goldens' flags (`golden.parser()`), so that
`bazel run //ledare/layout:golden_update` updates it with them, and each
report by `--report=<name>=<rlocation>`.
"""

from __future__ import annotations

import argparse
import difflib
import os
import sys
from collections.abc import Collection, Sequence
from pathlib import Path

from google.protobuf import text_format
from google.protobuf.descriptor import Descriptor, FieldDescriptor
from python.runfiles import runfiles

from ledare.layout import golden
from ledare.pdk import signoff_pb2
from ledare.signoff import hazards as hazards_lib
from ledare.signoff import report_golden_pb2, report_pb2

HEADER = """\
# proto-file: ledare/signoff/report_golden.proto
# proto-message: ledare.ReportGoldens
#
# The part of the sign-off reports of the fixtures of
#   {target}
# that its checks write, as the sign-off program wrote them. After a change
# that is meant to change them, update this file with
#   bazel run {target} -- --update
"""


def _located(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def parser() -> argparse.ArgumentParser:
    """golden.py's flags, and the reports by name."""
    p = golden.parser()
    p.add_argument(
        "--report",
        action="append",
        default=[],
        help="a fixture's report, <name>=<rlocation of its binpb>",
    )
    p.add_argument(
        "--hazard",
        action="append",
        default=[],
        help="a hazard of the package's checks, by its field of `Signoff`",
    )
    p.add_argument(
        "--record",
        action="append",
        default=[],
        help="a field of the report that the package's checks write, kept whole",
    )
    return p


# The report's records: each a list of messages that names no hazard, which
# a check writes, classified here, so that a field that the report gains is
# placed before a golden test reads a report (`classified`), and a package's
# golden test keeps a record only by its name, `--record`.
RECORDS = frozenset(
    {
        "stated",
        "matched_cut_guidelines",
        "g13_lines",
        "end_pads",
        "stated_least_widths",
        "stated_no_end_pads",
        "stated_matched_cuts",
        "stated_least_rows",
        "stated_gaps_alike",
        "unstated_least_widths",
        "end_pad_landings",
    }
)


def _hazarded(field: FieldDescriptor) -> bool:
    """Whether `field`'s messages name the hazard that they are of."""
    return (
        field.message_type is not None and "hazard" in field.message_type.fields_by_name
    )


def classified(descriptor: Descriptor) -> dict[str, str]:
    """Each field of `descriptor`, a report's, by how a part reads it: the
    cell and the PDK, "kept"; `checked`, the hazards that ran; a list whose
    messages name a hazard, "hazarded"; and a record of `RECORDS`.
    Raises ValueError for any other field, a list of strings or messages
    that names no hazard and isn't a record of `RECORDS`, or a field that
    isn't a list, so that what a check's new field holds is never dropped
    from a part unseen."""
    found: dict[str, str] = {}
    for field in descriptor.fields:
        if field.name in ("cell", "pdk") and not field.is_repeated:
            found[field.name] = "kept"
        elif field.name == "checked" and field.is_repeated:
            found[field.name] = "checked"
        elif field.is_repeated and _hazarded(field):
            found[field.name] = "hazarded"
        elif field.is_repeated and field.name in RECORDS:
            found[field.name] = "record"
        else:
            raise ValueError(
                f"the report's {field.name} is neither a hazard's list nor a record "
                "that report_goldens.py's RECORDS names: classify it there"
            )
    return found


def part(
    report: report_pb2.SignoffReport,
    hazards: Collection[str],
    records: Collection[str],
) -> report_pb2.SignoffReport:
    """The part of `report` that the checks of `hazards` write: its cell
    and PDK; of each list whose messages name a hazard, and of `checked`,
    those of `hazards`, in their order; and each record of `records`,
    whole. Raises ValueError for a hazard that isn't one of the catalogue's
    (`hazards.hazards`), a record that isn't one of `RECORDS`, and a field
    of the report that `classified` doesn't place."""
    report_descriptor = report_pb2.SignoffReport.DESCRIPTOR
    assert report_descriptor is not None
    kinds = classified(report_descriptor)
    catalogue = {name for name, _ in hazards_lib.hazards(signoff_pb2.Signoff())}
    for hazard in hazards:
        if hazard not in catalogue:
            raise ValueError(f"{hazard} is no hazard of the catalogue")
    for record in records:
        if record not in RECORDS:
            raise ValueError(f"{record} is no record of the report")
    kept = report_pb2.SignoffReport(cell=report.cell, pdk=report.pdk)
    for name, kind in kinds.items():
        if kind == "kept":
            continue
        given, into = getattr(report, name), getattr(kept, name)
        if kind == "checked":
            into.extend(h for h in given if h in hazards)
        elif kind == "hazarded":
            into.extend(m for m in given if m.hazard in hazards)
        elif name in records:
            into.extend(given)
    return kept


def made(
    reports: Sequence[str], hazards: Collection[str], records: Collection[str]
) -> report_golden_pb2.ReportGoldens:
    """The part of each of the reports given as `<name>=<rlocation>` that
    the checks of `hazards` write, with `records`, in their order."""
    if not hazards:
        raise ValueError("a golden test needs its package's hazards, --hazard")
    found = report_golden_pb2.ReportGoldens()
    names: set[str] = set()
    for given in reports:
        name, _, rlocation = given.partition("=")
        if not name or not rlocation or name in names:
            raise ValueError(
                f"a report must be given once, as <name>=<rlocation>: {given}"
            )
        names.add(name)
        whole = report_pb2.SignoffReport.FromString(_located(rlocation).read_bytes())
        found.reports.add(name=name, report=part(whole, hazards, records))
    return found


def text(goldens: report_golden_pb2.ReportGoldens, target: str) -> str:
    """The golden file of `goldens`, of the test `target`."""
    return HEADER.format(target=target) + text_format.MessageToString(goldens)


def same(golden_text: str, new: report_golden_pb2.ReportGoldens) -> bool:
    """Whether the golden file `golden_text` holds the reports `new`: their
    texts the same, each parsed and written in protobuf's text format, as
    the file holds them, so that what the text can't tell apart, a NaN's
    sign and payload, no report keeps apart either. Raises ParseError where
    the file can't be parsed."""
    old = text_format.Parse(golden_text, report_golden_pb2.ReportGoldens())
    return text_format.MessageToString(old) == text_format.MessageToString(new)


def run(args: argparse.Namespace) -> int:
    """Compares the reports with the golden file, or writes it with
    `--update`; returns the exit status (`check`)."""
    new = made(args.report, args.hazard, args.record)
    golden_text = _located(args.golden).read_text() if args.golden else None
    return check(args, new, golden_text)


def check(
    args: argparse.Namespace,
    new: report_golden_pb2.ReportGoldens,
    golden_text: str | None,
) -> int:
    """Compares the reports `new` with the golden file's text, None where
    it doesn't exist yet, or writes the file with `--update`; returns the
    exit status. Where they differ, the golden file that `--update` would
    write goes into the test's outputs."""
    content = text(new, args.target)
    old: report_golden_pb2.ReportGoldens | None = None
    unreadable = ""
    matches = False
    if golden_text is not None:
        try:
            matches = same(golden_text, new)
            old = text_format.Parse(golden_text, report_golden_pb2.ReportGoldens())
        except text_format.ParseError as error:
            # A golden file that can't be parsed, such as one with the
            # conflict markers that a merge leaves, fails the test, and
            # --update writes it anew.
            unreadable = f"{args.source} can't be parsed: {error}"
    if args.update:
        workspace = os.environ.get("BUILD_WORKSPACE_DIRECTORY")
        if not workspace:
            print("--update writes into the source tree: run it with bazel run")
            return 2
        destination = Path(workspace, args.source)
        destination.parent.mkdir(parents=True, exist_ok=True)
        destination.write_text(content)
        if args.written:
            with Path(args.written).open("a") as listed:
                listed.write(f"{args.source}\n")
        print(f"Wrote {args.source}: {len(new.reports)} reports")
        return 0
    if matches:
        print(f"{len(new.reports)} reports, as in {args.source}")
        return 0
    outputs = os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR")
    if outputs:
        Path(outputs, Path(args.source).name).write_text(content)
    if unreadable:
        print(unreadable)
        print("If a merge left conflicts in it, write it anew with")
    elif old is None:
        print(f"{args.source} doesn't exist yet: create it with")
    else:
        before = text(old, args.target).splitlines(keepends=True)
        after = content.splitlines(keepends=True)
        print(f"{args.source} differs from the reports that the program wrote:")
        sys.stdout.writelines(
            difflib.unified_diff(before, after, args.source, "the reports written")
        )
        print("If the change is intended, update every golden file with")
        print(f"  {golden.UPDATE_ALL}")
        print("or this one with")
    print(f"  bazel run {args.target} -- --update")
    return 1


def main() -> None:
    sys.exit(run(parser().parse_args(sys.argv[1:])))


if __name__ == "__main__":
    main()
