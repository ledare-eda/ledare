# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A sweep of //ledare/tests/layout_size_test:measured, whose spec measures
nothing but its layout's size: the sweep runs the spec's tests in its
process as its checks run them, planning no simulation, before layout and
after it, and each report holds the area of the variant's cell.

Usage: measured_sweep_test.py <the rlocation of measured_sweep_arguments>
"""

from __future__ import annotations

import sys
import tempfile
import unittest
from pathlib import Path

from google.protobuf import text_format

from ledare.sweep import sweep, sweep_pb2

ARGUMENTS = ""


class MeasuredSweepTest(unittest.TestCase):
    def test_sweep(self) -> None:
        directory = Path(tempfile.mkdtemp())
        plan = directory / "as_is.txtpb"
        plan.write_text('pdk: "gf180mcuD"\nvariants { name: "as_is" }\n')
        output = directory / "out"
        status = sweep.main(
            [f"@{ARGUMENTS}", str(plan), f"--out={output}", "--jobs=1", "--workers=1"]
        )
        report = text_format.Parse(
            (output / "report.txtpb").read_text(), sweep_pb2.SweepReport()
        )
        self.assertEqual(status, 0, report)
        (variant,) = report.variants
        self.assertEqual(variant.error, "")
        # The spec measured the variant's cell, before layout and after,
        # and nothing else.
        for spec_report in (variant.schematic, variant.extracted):
            self.assertEqual(list(spec_report.errors), [])
            ((area,),) = [[e for e in spec_report.expectations if e.label == "area"]]
            self.assertTrue(area.passed)
            self.assertAlmostEqual(
                area.worst.value / (variant.width_um * variant.height_um * 1e-12), 1
            )
            self.assertEqual({m.test for m in spec_report.measurements}, {"test_area"})


if __name__ == "__main__":
    ARGUMENTS = sys.argv.pop(1)
    unittest.main()
