# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The report of the resistor that declines Ledare's estimate of its
mismatch (`resistor_declined` in BUILD.bazel), as its check's action wrote
it: its samples leave the resistor's units at their nominal values, so
that its statistic of resistors alone is refused again, as it was before
the estimate (decisions/specs.md, "A statistic of samples that don't
spread is refused"), and the report names the estimate as declined, with
the test that would rest on it but for the decline.

Usage: declined_report_test.py <report's rlocation> ..."""

from __future__ import annotations

import sys
import unittest

from ledare.spec import reading

REPORTS: list[str] = []


class DeclinedReportTest(unittest.TestCase):
    def setUp(self) -> None:
        (self.report,) = reading.merge(reading.read(REPORTS))

    def test_the_statistic_is_refused_again(self) -> None:
        (error,) = self.report.errors
        self.assertEqual(error.test, "test_spread")
        self.assertIn("its 64 samples don't spread", error.message)
        # The test fails on the refusal alone: something rests on the
        # declined estimate, so the decline isn't refused.
        (problem,) = reading.problems(self.report, {})
        self.assertIn("don't spread", problem)
        self.assertEqual(reading.estimate_problems(self.report), [])

    def test_the_report_names_the_decline(self) -> None:
        (chosen,) = self.report.chosen
        self.assertEqual(chosen.estimate, "estimated_resistor_mismatch")
        self.assertTrue(chosen.declined)
        self.assertEqual(chosen.own_percent_um, 0)
        self.assertEqual(list(chosen.tests), ["test_spread"])
        self.assertEqual(
            reading.resting(chosen),
            "without the PDK package's estimated resistor mismatch",
        )
        (sentence,) = reading.describe_chosen(
            self.report, {"estimated_resistor_mismatch": "why"}
        )
        self.assertEqual(
            sentence,
            "On gf180mcuD, the Monte Carlo tests' samples leave `poly_high` at "
            "nominal, declining the PDK package's estimated resistor mismatch, "
            "3.47 % µm (another PDK's figure: SKY130's res_high_po and "
            "res_xhigh_po): spread. Its exceptions file declines it: why.",
        )


if __name__ == "__main__":
    REPORTS[:] = sys.argv[1:]
    del sys.argv[1:]
    unittest.main()
