# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The golden test of a check's fixtures' reports (report_golden.proto): of
the sign-off reports, the part of each report that the sign-off program
wrote of a fixture, a build's output (fixture_files.py), that the
package's checks write; of a report of another type, as a check that reads
the electromigration check's pool writes with a program of its own, each
report whole; held to the package's golden file,
`testdata/<check>_reports_golden.txtpb`, or of a pool check's programs'
reports `testdata/<check>_pool_reports_golden.txtpb`
(check_fixtures.bzl), message by message, so that a
change of what the program writes of the check fails the test with the two
files' differences; run with `--update` through `bazel run`, it writes the
golden file into the source tree, which the MR then shows as a diff
(proposals/done/layout_in_rust.md, steps 15j and 16j).

The reports are sign-off reports unless a type is given for their hazards:
a pool check's report is named `<fixture>:<hazard>`, as check_fixtures.bzl
names it, and is of the type that `--message=<hazard>=<type>` gives its
hazard, its full name, so that one golden file holds the reports of the
programs of several checks, each of its own type. A sign-off report's part
(`part`) is read by the report's own structure: its cell and PDK; of each
list whose messages name a hazard (the findings, the unchecked hazards, the
errors, the estimates) and of the hazards that ran (`checked`), those of
the package's hazards, `--hazard`, each one that the sign-off program
checks, a hazard of its tool's configuration (`SignoffToolConfig`); and the
records that the package's checks write, each a field of the report named
by `--record`, one of `RECORDS`, whole. A field of the report that is none
of these is refused (`classified`), so that what a check's new field holds
is never left out unseen. Nothing of another check is kept, so that a
change of another check's output leaves the golden file as it is; the
program's test holds the whole reports of the conformance fixtures
(signoff/program/program_test.py). A pool check's report is one check's
alone, and is held whole (`whole`): every field of it, and none that its
schema doesn't name, which the text would leave out, so that nothing of it
is left out unseen; it takes no `--hazard` or `--record`. Its type is one
that a field of `ReportGolden` holds (`field_of`), each in a field of its
own. The file and the reports are compared as protobuf's text format writes
them (`same`), as the file holds them, so that a report that `--update`
wrote passes on the same input.

It judges the programs' output against what the package expects, so it is
tagged `judges` and listed in //ledare:judges: no action's program may
contain it (decisions/signoff.md, "No action's program contains a
test's judging code").

It takes the golden updater's flags (`--golden`, `--source`, `--target`,
`--update`, `--written`), so that `bazel run //ledare/layout:golden_update`
updates it with them, and each report by `--report=<name>=<rlocation>`.
"""

from __future__ import annotations

import argparse
import difflib
import os
import sys
from collections.abc import Collection, Sequence
from pathlib import Path

from google.protobuf import message_factory, text_format
from google.protobuf.descriptor import Descriptor, FieldDescriptor
from google.protobuf.message import Message
from python.runfiles import runfiles

from ledare.pdk import signoff_tool_pb2
from ledare.signoff import report_golden_pb2, report_pb2

# Updates every golden file at once: a copy of
# ledare/layout/golden/golden.rs's `UPDATE_ALL`, the command's owner.
UPDATE_ALL = "bazel run //ledare/layout:golden_update"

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

# The golden file of reports of another type, which it holds whole.
WHOLE_HEADER = """\
# proto-file: ledare/signoff/report_golden.proto
# proto-message: ledare.ReportGoldens
#
# The reports of the fixtures of
#   {target}
# whole, as their checks' programs wrote them. After a change that is meant
# to change them, update this file with
#   bazel run {target} -- --update
"""

# The sign-off report's type, whose reports a golden test holds the part
# of that its package's checks write, the reports' type where --message
# gives none.
SIGNOFF_REPORT = "ledare.SignoffReport"


def _located(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def parser() -> argparse.ArgumentParser:
    """The golden updater's flags and the reports by name: the golden tests'
    flags (block_golden.py's `parser`), without `--dump` (for Drawings),
    which nothing passes here."""
    p = argparse.ArgumentParser()
    p.add_argument("--golden", default="", help="the golden file's rlocation")
    p.add_argument("--source", required=True, help="its path in the workspace")
    p.add_argument("--target", required=True, help="the test's label")
    p.add_argument("--spdx-header", default="", help="the SPDX notice's rlocation")
    p.add_argument(
        "--update",
        action="store_true",
        help="write the golden file into the source tree (with bazel run)",
    )
    p.add_argument(
        "--written",
        default="",
        help="a file to append the path of the golden file --update wrote to",
    )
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
        help="a hazard of the package's checks, by its field of `HazardAnswers`",
    )
    p.add_argument(
        "--record",
        action="append",
        default=[],
        help="a field of the report that the package's checks write, kept whole",
    )
    p.add_argument(
        "--message",
        action="append",
        default=[],
        help="the type of a hazard's reports, <hazard>=<its full name>, of "
        "reports named <fixture>:<hazard>, each held whole; without any, the "
        "reports are sign-off reports",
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
        "removed_fill",
        "mirrored_fill",
        "tested_children",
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
    whole. Raises ValueError for a hazard that the sign-off program doesn't
    check, a field of its tool's configuration whose message has an
    `answer`, a record that isn't one of `RECORDS`, and a field of the
    report that `classified` doesn't place."""
    report_descriptor = report_pb2.SignoffReport.DESCRIPTOR
    assert report_descriptor is not None
    kinds = classified(report_descriptor)
    tool = signoff_tool_pb2.SignoffToolConfig.DESCRIPTOR
    assert tool is not None
    checked = {
        field.name
        for field in tool.fields
        if field.message_type is not None
        and "answer" in field.message_type.oneofs_by_name
    }
    for hazard in hazards:
        if hazard not in checked:
            raise ValueError(f"{hazard} is no hazard that the sign-off program checks")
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


def field_of(message: str) -> FieldDescriptor:
    """The field of `ReportGolden` that holds a report of the type
    `message`, its full name. Raises ValueError where no field holds one,
    or several do."""
    descriptor = report_golden_pb2.ReportGolden.DESCRIPTOR
    assert descriptor is not None
    found = [
        field
        for field in descriptor.fields
        if field.message_type is not None and field.message_type.full_name == message
    ]
    if len(found) != 1:
        raise ValueError(
            f"report_golden.proto's ReportGolden holds {len(found)} fields of "
            f"{message}: a golden test's reports are of a type that one field "
            "holds; add one for a check's new report"
        )
    return found[0]


def whole(report: Message) -> Message:
    """`report`, held whole. Raises ValueError where it holds a field that
    its schema doesn't name, which protobuf's text format, as the golden
    file holds it, would leave out: the size of what the text gives again
    isn't the report's, which every field that it names keeps, a NaN's
    sign and payload among them."""
    again = text_format.Parse(text_format.MessageToString(report), type(report)())
    if again.ByteSize() != report.ByteSize():
        descriptor = report.DESCRIPTOR
        assert descriptor is not None
        raise ValueError(
            f"the {descriptor.full_name} holds fields that its schema "
            "doesn't name, which the golden file would leave out: is the "
            "program's report of another schema?"
        )
    return report


def typed(messages: Sequence[str]) -> dict[str, FieldDescriptor]:
    """The field of `ReportGolden` of each hazard's reports, of `messages`,
    each `<hazard>=<type>` (`field_of`). Raises ValueError for one that
    isn't, or a hazard given twice."""
    found: dict[str, FieldDescriptor] = {}
    for given in messages:
        hazard, _, message = given.partition("=")
        if not hazard or not message or hazard in found:
            raise ValueError(
                f"a hazard's reports' type must be given once, as "
                f"<hazard>=<type>: {given}"
            )
        found[hazard] = field_of(message)
    return found


def made(
    reports: Sequence[str],
    hazards: Collection[str],
    records: Collection[str],
    messages: Sequence[str] = (),
) -> report_golden_pb2.ReportGoldens:
    """Of the reports given as `<name>=<rlocation>`, in their order: without
    `messages`, sign-off reports, the part of each that the checks of
    `hazards` write, with `records`, of which a package of no hazard's
    checks keeps the records alone; with them, each named
    `<fixture>:<hazard>`, of the type that `messages` gives its hazard
    (`typed`), whole, of no hazards or records."""
    fields = typed(messages)
    if not fields and not hazards and not records:
        raise ValueError(
            "a golden test needs its package's hazards, --hazard, or its records, "
            "--record"
        )
    if fields and (hazards or records):
        raise ValueError(
            "a pool check's report is held whole, of no --hazard or --record: "
            "those select a sign-off report's part"
        )
    found = report_golden_pb2.ReportGoldens()
    names: set[str] = set()
    for given in reports:
        name, _, rlocation = given.partition("=")
        if not name or not rlocation or name in names:
            raise ValueError(
                f"a report must be given once, as <name>=<rlocation>: {given}"
            )
        names.add(name)
        data = _located(rlocation).read_bytes()
        if not fields:
            report = report_pb2.SignoffReport.FromString(data)
            found.reports.add(name=name, report=part(report, hazards, records))
            continue
        hazard = name.rpartition(":")[2]
        if hazard not in fields:
            raise ValueError(
                f"{name}, a report of {hazard}, is of no type that --message "
                f"gives: it gives {', '.join(sorted(fields))}'s"
            )
        field = fields[hazard]
        read = message_factory.GetMessageClass(field.message_type).FromString(data)
        into = getattr(found.reports.add(name=name), field.name)
        into.SetInParent()
        into.MergeFrom(whole(read))
    return found


def text(
    goldens: report_golden_pb2.ReportGoldens,
    target: str,
    held_whole: bool = False,
) -> str:
    """The golden file of `goldens`, of the test `target`, of the part of
    sign-off reports, or of reports `held_whole`."""
    header = WHOLE_HEADER if held_whole else HEADER
    return header.format(target=target) + text_format.MessageToString(goldens)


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
    new = made(args.report, args.hazard, args.record, args.message)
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
    header = (
        _located(args.spdx_header).read_text(encoding="utf-8")
        if args.spdx_header
        else ""
    )
    content = header + text(new, args.target, bool(args.message))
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
        before = (header + text(old, args.target, bool(args.message))).splitlines(
            keepends=True
        )
        after = content.splitlines(keepends=True)
        print(f"{args.source} differs from the reports that the program wrote:")
        sys.stdout.writelines(
            difflib.unified_diff(before, after, args.source, "the reports written")
        )
        print("If the change is intended, update every golden file with")
        print(f"  {UPDATE_ALL}")
        print("or this one with")
    print(f"  bazel run {args.target} -- --update")
    return 1


def main() -> None:
    sys.exit(run(parser().parse_args(sys.argv[1:])))


if __name__ == "__main__":
    main()
