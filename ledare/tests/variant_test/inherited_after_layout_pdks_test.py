# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A single-PDK variant inheriting a two-PDK spec with `after_layout(pdks = [...])`."""

from __future__ import annotations

import argparse
import unittest
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from ledare.spec import spec_report_pb2

_REPORT_RLOCATION: str = ""


class InheritedAfterLayoutPdksTest(unittest.TestCase):
    def test_excluded_pdk_variant_plans_and_runs_full_grid(self) -> None:
        rf = runfiles.Create()
        assert rf is not None
        path = rf.Rlocation(_REPORT_RLOCATION)
        assert path is not None
        report = spec_report_pb2.SpecReport()
        text_format.Parse(Path(path).read_text(encoding="utf-8"), report)
        self.assertEqual(report.pdk, "gf180mcuD")
        self.assertEqual(list(report.errors), [])
        self.assertEqual(list(report.postlayout_subsets), [])
        self.assertEqual(len(report.expectations), 1)
        self.assertEqual(report.expectations[0].test, "test_gate_coupling")
        self.assertEqual(report.expectations[0].evaluations, 2)
        self.assertTrue(report.expectations[0].passed)


def main() -> None:
    global _REPORT_RLOCATION
    parser = argparse.ArgumentParser()
    parser.add_argument("--report", required=True)
    args, remaining = parser.parse_known_args()
    _REPORT_RLOCATION = args.report
    unittest.main(argv=[__file__, *remaining])


if __name__ == "__main__":
    main()
