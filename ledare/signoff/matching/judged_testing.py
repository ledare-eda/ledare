# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The matching test's verdict of a report, as matching's tests read it:
the tests' program run as a process (signoff/reading_tests/processes.py),
its `matching` mode on the report and what the target lists, and its
`counts` mode, which says which rules fall short, so that the tests
import no judge of their own (proposals/done/layout_in_rust.md, step 16i-15f).
What the program raised, the tests meet raised, in its class and words."""

from __future__ import annotations

import tempfile
from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path

from google.protobuf import text_format

from ledare import exceptions_pb2
from ledare.signoff.matching import matching_report_pb2
from ledare.signoff.reading_tests import processes, shortfalls_pb2

# The heading of the problems that the test prints (reading_tests/files.rs's
# `print_problems`).
FAILS = "The matching check fails:"


def section(problems: Sequence[str]) -> str:
    """The section that the test prints of `problems` where it fails, in its
    layout (files.rs's `print_problems`): a blank line, the heading, and
    each problem after two blanks, its own lines as they are; nothing of
    none. A problem's lines after its first may begin with blanks too, so
    that the section can't be read back into its problems, only compared
    with the one that expected problems make."""
    if not problems:
        return ""
    return f"\n{FAILS}\n" + "".join(f"  {problem}\n" for problem in problems)


@dataclass(frozen=True)
class Judged:
    """A report as the matching test judged it: `report`, marked with what
    the target lists, as the test writes it to its outputs; its exit
    status; what it printed, the line that names its report's text, its
    summary, and, where it fails, its problems' section (`section`); and
    `keys`, each rule that a group falls short of, "<group>: <rule>", as its
    `counts` mode gives them; with its report's fields that the tests
    read."""

    report: matching_report_pb2.MatchingReport
    status: int
    printed: str
    keys: list[str]

    def _body(self) -> str:
        """What the test printed after the line that names its report."""
        return self.printed.partition("\n")[2]

    def printed_problems(self, expected: Sequence[str]) -> list[str]:
        """`expected`, where the test exited as they say, 1 of some and 0
        of none, and printed exactly their section after its summary; else
        what it printed, whole, so that a comparison with `expected` shows
        how it differs."""
        body, tail = self._body(), section(expected)
        exact = self.status == (1 if expected else 0) and (
            body.endswith("\n" + tail) if tail else body.endswith("\n")
        )
        return list(expected) if exact else [self.printed]

    def summary(self, expected: Sequence[str] = ()) -> str:
        """What the test printed after its report's line and before the
        section of the problems `expected`, without its last newline: an
        AssertionError where it didn't print exactly that section."""
        if self.printed_problems(expected) != list(expected):
            raise AssertionError(
                f"the test printed {self.printed!r}, not the problems {list(expected)!r}"
            )
        body = self._body()
        return body[: len(body) - len(section(expected))].removesuffix("\n")

    @property
    def cell(self) -> str:
        return self.report.cell

    @property
    def groups(self) -> Sequence[matching_report_pb2.MatchingGroup]:
        return self.report.groups

    @property
    def error(self) -> str:
        return self.report.error

    @property
    def untested(self) -> Sequence[str]:
        return self.report.untested

    @property
    def unknown(self) -> Sequence[str]:
        return self.report.unknown

    def shortfalls(self, group: matching_report_pb2.MatchingGroup) -> list[str]:
        """The rules that `group` falls short of, in the report's order: not
        a placed block's group's that are its cell's own (`inner`), which its
        block's own test reports."""
        return [
            key.rpartition(": ")[2]
            for key in self.keys
            if key.rpartition(": ")[0] == group.name
        ]


def judged(
    report: matching_report_pb2.MatchingReport,
    known: Mapping[str, Mapping[str, str]] | None = None,
    listed: Sequence[exceptions_pb2.CheckExceptions] = (),
    *,
    guideline_rules: Sequence[str] = (),
    status: int,
) -> Judged:
    """`report` as the matching test judges it, of what the target lists:
    `known`, the matching check's entries by group (its members in any
    order) and rule, each with its reason, `listed`, extracted exceptions as
    they are, of any check, and `guideline_rules`, the PDK's
    `PdkList.guideline_matching_rules` passed as `--guideline-rule`. Raises
    AssertionError where the test exits other than `status`, which every
    caller states, 0 where the case passes and 1 where it fails; and where
    `counts` fails."""
    with tempfile.TemporaryDirectory() as directory:
        root = Path(directory)
        path = root / "matching_report.binpb"
        path.write_bytes(report.SerializeToString())
        files = list(listed)
        if known:
            files.append(
                exceptions_pb2.CheckExceptions(
                    check="matching",
                    items=[
                        exceptions_pb2.ExtractedItem(name=f"{group}: {rule}", why=why)
                        for group, rules in known.items()
                        for rule, why in rules.items()
                    ],
                )
            )
        arguments = [f"--report={path}"]
        for k, message in enumerate(files):
            listing = root / f"listed{k}.binpb"
            listing.write_bytes(message.SerializeToString())
            arguments.append(f"--listed={message.check}|{listing}")
        for rule in guideline_rules:
            arguments.append(f"--guideline-rule={rule}")
        outputs = root / "outputs"
        outputs.mkdir()
        exited, printed = processes.run(
            processes.READING, ["matching", *arguments], outputs
        )
        marked = text_format.Parse(
            (outputs / "matching_report.txtpb").read_text(),
            matching_report_pb2.MatchingReport(),
        )
        out = root / "shortfalls.binpb"
        counted, said = processes.run(
            processes.READING,
            ["counts", "--check=matching", f"--report={path}", f"--out={out}"],
            outputs,
        )
        if counted != 0:
            raise AssertionError(f"counts of the report exited with {counted}:\n{said}")
        keys = list(shortfalls_pb2.Shortfalls.FromString(out.read_bytes()).keys)
    if exited != status:
        raise AssertionError(
            f"the matching test exited with {exited}, not {status}:\n{printed}"
        )
    return Judged(marked, exited, printed, keys)
