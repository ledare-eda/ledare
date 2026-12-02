# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The report of a variant of the resistor that runs a verification of its
own (`verification`), and of a sweep's variant that runs it so: its test,
`nominal`, alone, met, and none of the resistor's own spec's, `spread`, nor
any mismatch that a Monte Carlo test rests on.

Usage: respecified_report_test.py <report's rlocation> ..."""

from __future__ import annotations

import sys
import unittest

from ledare.spec import reading

REPORTS: list[str] = []


class RespecifiedReportTest(unittest.TestCase):
    def test_its_own_tests_alone(self) -> None:
        for path in REPORTS:
            with self.subTest(path):
                (report,) = reading.merge(reading.read([path]))
                self.assertEqual(list(report.errors), [])
                self.assertEqual(
                    [
                        (found.test, found.label, found.passed)
                        for found in report.expectations
                    ],
                    [("test_nominal", "current", True)],
                )
                self.assertEqual(list(report.chosen), [])


if __name__ == "__main__":
    REPORTS[:] = sys.argv[1:]
    del sys.argv[1:]
    unittest.main()
