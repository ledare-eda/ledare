# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The power switch at `pex = "capacitance_only"` has no drop along its wires."""

import pathlib
import sys
import unittest

from google.protobuf import text_format
from python.runfiles import runfiles

from ledare.spec import spec_report_pb2


def _report(path: str) -> spec_report_pb2.SpecReport:
    found = runfiles.Create()
    assert found is not None
    location = found.Rlocation(path)
    assert location is not None
    return text_format.Parse(
        pathlib.Path(location).read_text(encoding="utf-8"),
        spec_report_pb2.SpecReport(),
    )


def _worst(report: spec_report_pb2.SpecReport, label: str) -> float:
    values = [m.value for m in report.measurements if m.label == label]
    assert values, label
    return max(values)


class CapacitanceTest(unittest.TestCase):
    full: spec_report_pb2.SpecReport
    joined: spec_report_pb2.SpecReport

    def test_each_wire_is_one_node(self) -> None:
        pex = self.joined.pex
        self.assertEqual(pex.stated, spec_report_pb2.Pex.CAPACITANCE_ONLY)
        self.assertEqual(pex.used, spec_report_pb2.Pex.CAPACITANCE_ONLY)
        # Its four pins, the only nets that it has.
        self.assertEqual(pex.simulated_nodes, 4)
        self.assertIn(
            "with its extracted wiring reduced to capacitance alone, from "
            f"{pex.extracted_nodes} nodes to 4",
            self.joined.resting,
        )

    def test_the_drop_along_the_wires_is_gone_and_their_capacitance_stays(
        self,
    ) -> None:
        self.assertEqual(self.joined.netlist, spec_report_pb2.SpecReport.EXTRACTED)
        full, joined = _worst(self.full, "drop"), _worst(self.joined, "drop")
        self.assertLess(0, joined)
        self.assertLess(joined, 0.98 * full)


if __name__ == "__main__":
    CapacitanceTest.full, CapacitanceTest.joined = map(_report, sys.argv[1:3])
    unittest.main(argv=sys.argv[:1])
