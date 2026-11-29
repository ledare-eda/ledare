# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""That each report of a spec check is what Python's protobuf writes of
it: the program of each check's `<check>_report_text_test`
(ledare/ledare.bzl, `_spec_check`), which holds the expectation core's
text format (ledare/spec/text_format.rs), in which the runner writes
reports, to Python's `text_format.MessageToString`, with which it wrote
them before, on every report that a build writes.

For each report it reads it with Python's protobuf, and fails where the
report's text isn't Python's text of what it holds, or the expectation
core's text of it isn't, naming the report and the first line that
differs.

Usage (see ledare/ledare.bzl):

    report_text <report's rlocation> ...
"""

from __future__ import annotations

import sys
from collections.abc import Sequence
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from ledare.spec import reports, spec_report_pb2


def _first_difference(found: str, expected: str) -> str:
    """Where `found` first differs from `expected`, by its line: "line 6:
    '  value: 1e-5\\n' where Python writes '  value: 1e-05\\n'"."""
    found_lines = found.splitlines(keepends=True)
    expected_lines = expected.splitlines(keepends=True)
    for number, (a, b) in enumerate(zip(found_lines, expected_lines), start=1):
        if a != b:
            return f"line {number}: {a!r} where Python writes {b!r}"
    shorter = min(len(found_lines), len(expected_lines))
    if len(found_lines) > shorter:
        return (
            f"line {shorter + 1}: {found_lines[shorter]!r}, which Python doesn't write"
        )
    return f"line {shorter + 1}: none where Python writes {expected_lines[shorter]!r}"


def problems(name: str, written: str) -> list[str]:
    """What fails the report `name`, whose text is `written`: that it isn't
    Python's text of what it holds, or the expectation core's isn't."""
    report = text_format.Parse(written, spec_report_pb2.SpecReport())
    expected = text_format.MessageToString(report)
    found = []
    if written != expected:
        found.append(
            f"{name} isn't Python's text of what it holds, at "
            f"{_first_difference(written, expected)}"
        )
    again = reports.text(report)
    if again != expected:
        found.append(
            f"the expectation core writes {name} otherwise than Python, at "
            f"{_first_difference(again, expected)}"
        )
    return found


def main(argv: Sequence[str]) -> int:
    files = runfiles.Create()
    found = []
    for path in argv:
        located = files.Rlocation(path) if files is not None else None
        found += problems(path, Path(located or path).read_text())
    if not argv:
        found.append("no report to check")
    for problem in found:
        print(problem)
    return 1 if found else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
