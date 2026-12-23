# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The power switch at `pex = "reduced"` reads as it does on its full extraction."""

import pathlib
import sys
import unittest

from google.protobuf import text_format
from python.runfiles import runfiles

from ledare.spec import spec_report_pb2
from ledare.spec.dut import dut_pb2

# The switch's drop is through the wires that a reduction changes. Both
# reductions were measured within 0.05 % on every figure.
_TOLERANCE = 0.002


def _file(path: str) -> pathlib.Path:
    found = runfiles.Create()
    assert found is not None
    location = found.Rlocation(path)
    assert location is not None
    return pathlib.Path(location)


def _report(path: str) -> spec_report_pb2.SpecReport:
    return text_format.Parse(
        _file(path).read_text(encoding="utf-8"), spec_report_pb2.SpecReport()
    )


class PexTest(unittest.TestCase):
    full: spec_report_pb2.SpecReport
    reduced: spec_report_pb2.SpecReport
    given: dut_pb2.BlockUnderTest

    def test_a_parent_takes_the_full_extraction(self) -> None:
        self.assertFalse(self.given.report.HasField("pex"))
        (extracted,) = self.given.dut.testbench.modules
        self.assertEqual(len(extracted.cards.cards), self.reduced.pex.extracted_cards)

    def test_the_report_records_how_much_smaller_the_netlist_was(self) -> None:
        self.assertFalse(self.full.HasField("pex"))
        pex = self.reduced.pex
        self.assertEqual(pex.stated, spec_report_pb2.Pex.REDUCED)
        self.assertEqual(pex.used, spec_report_pb2.Pex.REDUCED)
        self.assertLess(pex.simulated_nodes, pex.extracted_nodes / 2)
        self.assertLess(pex.simulated_cards, pex.extracted_cards / 2)
        self.assertEqual(
            list(self.reduced.resting),
            [
                *self.full.resting,
                f"with its extracted wiring reduced, from {pex.extracted_nodes} "
                f"nodes to {pex.simulated_nodes}",
            ],
        )

    def test_the_figures_stay_near_the_full_extractions(self) -> None:
        self.assertEqual(self.reduced.netlist, spec_report_pb2.SpecReport.EXTRACTED)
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
        # The simulations did have another netlist.
        self.assertTrue(changed)


if __name__ == "__main__":
    PexTest.full, PexTest.reduced = map(_report, sys.argv[1:3])
    PexTest.given = dut_pb2.BlockUnderTest.FromString(_file(sys.argv[3]).read_bytes())
    unittest.main(argv=sys.argv[:1])
