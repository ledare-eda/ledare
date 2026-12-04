# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The report of a statistic of resistors alone on gf180mcuD, as its check's
action wrote it: its samples spread by Ledare's estimate of the resistor's
mismatch, which the PDK's models don't draw, or by the block's own figure
in its place where it gives one, so that the statistic is measured, within
the interval of its samples of what that figure gives, and the report
names the estimate, how firm it is and what it rests on, with the test that
rests on it, and the block's own figure.

Usage: resistor_report_test.py [--own=<% um>] <report's rlocation> ...

`--own` is the block's own figure in place of the estimate's, which its
samples deal; without it, they deal Ledare's. The parent's report, whose
child gives its own, is read without it, as the parent's samples follow
the parent's (proposals/done/estimates.md, decision 6); its spread can't tell
the two figures apart over 64 samples, so the analysis tests that its
actions get none of the child's hold that (BUILD.bazel)."""

from __future__ import annotations

import math
import sys
import unittest

from ledare.pdk import mismatch_estimates
from ledare.pdk import testing as pdk_testing
from ledare.quantity.quantity import value_in
from ledare.spec import reading
from ledare.spec.sampling_error import assert_sigma
from ledare.spec.spec import Estimate

# The resistor's drawn length (resistor.schi.star) and its spec's Monte Carlo
# sample count (resistor.spec).
_LENGTH_UM = 10
_SAMPLES = 64

REPORTS: list[str] = []
# The block's own figure in place of the estimate's, in % um; 0 for none.
OWN: list[float] = [0.0]


class ResistorReportTest(unittest.TestCase):
    def setUp(self) -> None:
        (self.report,) = reading.merge(reading.read(REPORTS))
        self.pdk = pdk_testing.load("gf180mcuD")
        (self.estimate,) = mismatch_estimates.load(self.pdk)
        self.own = OWN[0]

    def test_the_figure_spreads_the_statistic(self) -> None:
        """By the figure that the samples deal, the estimate's or the
        block's own, over the square root of the resistor's drawn area, its
        body's share of the resistance alone, as the heads don't vary
        (ledare/pdk/conformance_test.py)."""
        self.assertEqual(list(self.report.errors), [])
        (measured,) = self.report.measurements
        self.assertTrue(measured.passed)
        sampled = measured.sampled
        self.assertEqual(sampled.samples, _SAMPLES)
        descriptor = self.pdk.resistor_class("poly_high").descriptor
        width_um = descriptor.min_width_nm / 1000
        length_um = _LENGTH_UM
        body = value_in(descriptor.sheet_resistance, "ohm/sq") * length_um / width_um
        share = body / (body + value_in(descriptor.end_resistance, "ohm"))
        coefficient = self.own or value_in(self.estimate.mismatch.coefficient, "%*um")
        expected = coefficient / 100 / math.sqrt(width_um * length_um) * share
        # The relative spread's estimate, which is all that the interval of
        # its samples reads.
        relative = sampled.estimate / 3
        assert_sigma(Estimate(relative, relative, relative, sampled.samples), expected)

    def test_the_report_names_the_estimate(self) -> None:
        (chosen,) = self.report.chosen
        self.assertEqual(chosen.estimate, self.estimate.name)
        self.assertEqual(chosen.phrase, "resistor mismatch")
        self.assertEqual(chosen.firmness, "Ledare's estimate")
        self.assertEqual(chosen.estimated, "Ledare's estimated")
        self.assertEqual(chosen.basis, "another PDK's figure")
        self.assertEqual(chosen.source, self.estimate.source)
        self.assertEqual(chosen.device_class, "poly_high")
        self.assertEqual(chosen.cell, "ppolyf_u_1k")
        self.assertEqual(
            chosen.coefficient_percent_um,
            value_in(self.estimate.mismatch.coefficient, "%*um"),
        )
        self.assertEqual(list(chosen.tests), ["test_spread"])
        self.assertFalse(chosen.declined)
        self.assertEqual(chosen.own_percent_um, self.own)
        self.assertEqual(reading.problems(self.report, {}), [])
        (sentence,) = reading.describe_chosen(self.report, {self.estimate.name: "why"})
        if self.own:
            self.assertEqual(
                sentence,
                "On gf180mcuD, the Monte Carlo tests' samples vary `poly_high` by "
                f"the block's own resistor mismatch, {self.own:g} % µm, in place of "
                "the PDK package's estimate, 3.47 % µm (another PDK's figure: "
                "SKY130's res_high_po and res_xhigh_po): spread. Its exceptions file "
                "gives that figure: why.",
            )
            return
        self.assertTrue(
            sentence.startswith(
                "On gf180mcuD, the Monte Carlo tests' samples vary `poly_high` by "
                "the PDK package's estimated resistor mismatch, 3.47 % µm (another "
                "PDK's figure: SKY130's res_high_po and res_xhigh_po), as "
            ),
            sentence,
        )
        self.assertTrue(sentence.endswith(": spread."), sentence)


if __name__ == "__main__":
    arguments = sys.argv[1:]
    for argument in list(arguments):
        if argument.startswith("--own="):
            OWN[0] = float(argument.removeprefix("--own="))
            arguments.remove(argument)
    REPORTS[:] = arguments
    del sys.argv[1:]
    unittest.main()
