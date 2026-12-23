# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A parent's schematic with its switch's extraction in it, whole and reduced."""

import pathlib
import sys
import unittest

from google.protobuf import text_format
from python.runfiles import runfiles

from ledare.spec import spec_report_pb2

_FORM = spec_report_pb2.ChildForm

# As the switch's own (pex_test.py).
_TOLERANCE = 0.002


def _report(path: str) -> spec_report_pb2.SpecReport:
    found = runfiles.Create()
    assert found is not None
    location = found.Rlocation(path)
    assert location is not None
    return text_format.Parse(
        pathlib.Path(location).read_text(encoding="utf-8"),
        spec_report_pb2.SpecReport(),
    )


class PexOverridesTest(unittest.TestCase):
    full: spec_report_pb2.SpecReport
    reduced: spec_report_pb2.SpecReport

    def test_the_report_names_each_extraction_and_its_level(self) -> None:
        for report in (self.full, self.reduced):
            self.assertEqual(report.netlist, spec_report_pb2.SpecReport.SCHEMATIC)
            self.assertFalse(report.HasField("pex"))
            controller, header = report.child_forms
            self.assertEqual(controller.target, "//blocks/inverter:inverter")
            self.assertEqual(header.target, "//blocks/power_switch:power_switch")
            for form in (controller, header):
                self.assertEqual(form.form, _FORM.EXTRACTED)
                self.assertTrue(form.lvs_gds_sha256)
            self.assertFalse(controller.HasField("pex"))
        self.assertFalse(self.full.child_forms[1].HasField("pex"))
        pex = self.reduced.child_forms[1].pex
        self.assertEqual(pex.stated, spec_report_pb2.Pex.REDUCED)
        self.assertEqual(pex.used, spec_report_pb2.Pex.REDUCED)
        self.assertLess(pex.simulated_nodes, pex.extracted_nodes / 2)
        self.assertIn(
            f"header: with its extracted wiring reduced, from {pex.extracted_nodes} "
            f"nodes to {pex.simulated_nodes}",
            self.reduced.resting,
        )

    def test_the_figures_stay_near_the_full_extractions(self) -> None:
        self.assertTrue(self.full.measurements)
        self.assertEqual(len(self.reduced.measurements), len(self.full.measurements))
        changed = False
        for full, reduced in zip(self.full.measurements, self.reduced.measurements):
            self.assertEqual(
                (reduced.test, reduced.label, reduced.condition),
                (full.test, full.label, full.condition),
            )
            self.assertEqual(reduced.passed, full.passed)
            self.assertAlmostEqual(
                reduced.value, full.value, delta=_TOLERANCE * abs(full.value)
            )
            changed |= reduced.value != full.value
        self.assertTrue(changed)


if __name__ == "__main__":
    PexOverridesTest.full, PexOverridesTest.reduced = map(_report, sys.argv[1:])
    unittest.main(argv=sys.argv[:1])
