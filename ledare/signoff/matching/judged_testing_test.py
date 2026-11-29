# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests of judged_testing.py, the matching test's verdict as matching's
tests read it: the problems held by comparing what the test printed with
the section that the expected problems make in its layout, a problem of
lines among them, which no reading of the words back could tell from two;
a status other than the caller's refused; and `counts` that fail refused,
so that a failed process is never read as a passing verdict."""

from __future__ import annotations

import unittest
from collections.abc import Sequence
from contextlib import AbstractContextManager
from pathlib import Path
from unittest import mock

from ledare.signoff.matching import judged_testing, matching_report_pb2
from ledare.signoff.reading_tests import processes

_REAL = processes.run
# A report that passes, of no group, and one that the check couldn't
# measure, which fails on its error.
_PASSING = matching_report_pb2.MatchingReport(cell="pair", pdk="gf180mcuD")
_FAILING = matching_report_pb2.MatchingReport(
    cell="pair", pdk="gf180mcuD", error="its fingers aren't the schematic's"
)


def _run(command: str, status: int, extra: str = "") -> AbstractContextManager[object]:
    """processes.run, but that `command`'s run exits with `status`, its
    output followed by `extra`."""

    def run(
        program: str, argv: Sequence[str], outputs: Path | str | None = None
    ) -> tuple[int, str]:
        code, printed = _REAL(program, argv, outputs)
        if argv[0] == command:
            return status, printed + extra
        return code, printed

    return mock.patch.object(processes, "run", run)


class SectionTest(unittest.TestCase):
    def test_a_section_is_the_tests_layout(self) -> None:
        self.assertEqual(judged_testing.section([]), "")
        self.assertEqual(
            judged_testing.section(["one", "two\n  more"]),
            "\nThe matching check fails:\n  one\n  two\n  more\n",
        )


class StatusTest(unittest.TestCase):
    def test_a_passing_and_a_failing_report(self) -> None:
        passed = judged_testing.judged(_PASSING, status=0)
        self.assertEqual(passed.printed_problems([]), [])
        self.assertEqual(
            passed.summary(),
            "pair has no geometric matching intents, so nothing to measure",
        )
        failed = judged_testing.judged(_FAILING, status=1)
        self.assertEqual(
            failed.printed_problems(["its fingers aren't the schematic's"]),
            ["its fingers aren't the schematic's"],
        )
        # Other problems, or none, are what it printed.
        self.assertEqual(failed.printed_problems(["other"]), [failed.printed])
        self.assertEqual(failed.printed_problems([]), [failed.printed])

    def test_a_problem_of_lines_is_held_whole(self) -> None:
        # The program prints its later line at column one, which no reading
        # of the words back takes for the problem's; and one that begins
        # with blanks, which a reading takes for a problem of its own.
        for error in ("first line\nsecond line", "first line\n  second line"):
            with self.subTest(error=error):
                report = matching_report_pb2.MatchingReport(
                    cell="pair", pdk="gf180mcuD", error=error
                )
                judged = judged_testing.judged(report, status=1)
                self.assertEqual(judged.printed_problems([error]), [error])
                lines = error.split("\n")
                self.assertEqual(judged.printed_problems(lines), [judged.printed])

    def test_a_summary_that_ends_as_a_section_does_is_told_apart(self) -> None:
        # What the test printed ends with the heading and an indented line,
        # whether as its summary's end or as a section of one problem: only
        # the expected problems and the status tell which.
        printed = "Report: r\nsummary\n\nThe matching check fails:\n  p\n"
        passed = judged_testing.Judged(_PASSING, 0, printed, [])
        self.assertEqual(passed.printed_problems([]), [])
        self.assertEqual(passed.printed_problems(["p"]), [printed])
        self.assertEqual(passed.summary(), "summary\n\nThe matching check fails:\n  p")
        failed = judged_testing.Judged(_FAILING, 1, printed, [])
        self.assertEqual(failed.printed_problems(["p"]), ["p"])
        self.assertEqual(failed.summary(["p"]), "summary")
        with self.assertRaises(AssertionError):
            failed.summary()

    def test_another_status_is_refused(self) -> None:
        with self.assertRaisesRegex(AssertionError, "exited with 0, not 1"):
            judged_testing.judged(_PASSING, status=1)
        # A pass that the program says fails, with no section printed.
        with (
            _run("matching", 1),
            self.assertRaisesRegex(AssertionError, "exited with 1, not 0"),
        ):
            judged_testing.judged(_PASSING, status=0)

    def test_counts_that_fail_are_refused(self) -> None:
        # Though it wrote its file.
        with (
            _run("counts", 1),
            self.assertRaisesRegex(AssertionError, "counts of the report exited"),
        ):
            judged_testing.judged(_PASSING, status=0)


if __name__ == "__main__":
    unittest.main()
