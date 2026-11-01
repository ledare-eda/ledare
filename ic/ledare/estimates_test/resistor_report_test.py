"""The report of a statistic of resistors alone on gf180mcuD, as its check's
action wrote it: its samples spread by Ledare's estimate of the resistor's
mismatch, which the PDK's models don't draw, so that the statistic is
measured, within the interval of its samples of what the estimate's
coefficient gives, and the report names the estimate, how firm it is and
what it rests on, with the test that rests on it."""

from __future__ import annotations

import math
import sys
import unittest

from ic.ledare import units
from ic.ledare.estimates_test import resistor
from ic.ledare.pdk import mismatch_estimates
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.spec import reading
from ic.ledare.spec.sampling_error import assert_sigma
from ic.ledare.spec.spec import Estimate

REPORTS: list[str] = []


class ResistorReportTest(unittest.TestCase):
    def setUp(self) -> None:
        (self.report,) = reading.merge(reading.read(REPORTS))
        self.pdk = pdk_lib.load("gf180mcuD")
        (self.estimate,) = mismatch_estimates.load(self.pdk)

    def test_the_estimate_spreads_the_statistic(self) -> None:
        """By its coefficient over the square root of the resistor's drawn
        area, its body's share of the resistance alone, as the heads don't
        vary (ic/ledare/pdk/conformance_test.py)."""
        self.assertEqual(list(self.report.errors), [])
        (measured,) = self.report.measurements
        self.assertTrue(measured.passed)
        sampled = measured.sampled
        self.assertEqual(sampled.samples, resistor.SAMPLES)
        descriptor = self.pdk.resistor_class("poly_high").descriptor
        width_um = descriptor.min_width_nm / 1000
        length_um = units.length_nm(resistor.LENGTH) / 1000
        body = descriptor.sheet_resistance.ohms * length_um / width_um
        share = body / (body + descriptor.end_resistance.ohms)
        coefficient = self.estimate.mismatch.coefficient_percent_um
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
            chosen.coefficient_percent_um, self.estimate.mismatch.coefficient_percent_um
        )
        self.assertEqual(list(chosen.tests), ["test_spread"])
        (sentence,) = reading.describe_chosen(self.report)
        self.assertTrue(
            sentence.startswith(
                "On gf180mcuD, the Monte Carlo tests' samples vary `poly_high` by "
                "Ledare's estimated resistor mismatch, 3.47 % µm (another PDK's "
                "figure: SKY130's res_high_po and res_xhigh_po), as "
            ),
            sentence,
        )
        self.assertTrue(sentence.endswith(": spread."), sentence)


if __name__ == "__main__":
    REPORTS[:] = sys.argv[1:]
    del sys.argv[1:]
    unittest.main()
