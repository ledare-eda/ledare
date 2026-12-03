# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Focused extracted-coupling regression for the SKY130 comparator: the
spec of data's coupling test, as the block's spec check after layout
measures it on the block extracted from the layout that the build drew
(`:double_tail_sky130A_postlayout_report`), each shard's report read.

    double_tail_coupling_test <rlocation of each shard's report>...
"""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from ledare.spec import spec_report_pb2

# The reports' shards, by their paths in the runfiles.
_REPORTS: list[str] = []


def _reports() -> list[spec_report_pb2.SpecReport]:
    files = runfiles.Create()
    found = []
    for rlocation in _REPORTS:
        located = files.Rlocation(rlocation) if files is not None else None
        if located is None:
            raise FileNotFoundError(f"{rlocation} is not in the runfiles")
        if located.endswith(".txtpb"):
            found.append(
                text_format.Parse(
                    Path(located).read_text(), spec_report_pb2.SpecReport()
                )
            )
    return found


class CouplingTest(unittest.TestCase):
    def test_sky130_extracted_input_coupling(self) -> None:
        reports = _reports()
        self.assertTrue(reports)
        for report in reports:
            self.assertEqual(report.netlist, spec_report_pb2.SpecReport.EXTRACTED)
        errors = [e for r in reports for e in r.errors if e.test == "test_coupling"]
        self.assertFalse(errors, errors)
        measurements = [
            m for r in reports for m in r.measurements if m.test == "test_coupling"
        ]
        self.assertEqual(
            {m.label for m in measurements}, {"inp_coupling", "inn_coupling"}
        )
        for measurement in measurements:
            with self.subTest(net=measurement.label):
                self.assertGreater(measurement.value, 0)
                self.assertTrue(measurement.passed, measurement)


if __name__ == "__main__":
    _REPORTS = sys.argv[1:]
    del sys.argv[1:]
    unittest.main()
