# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The expectation core's part of what a spec check's report holds beside
its measurements, in Rust, ledare.spec._reports (reports_extension.rs),
imported as reports.py imports it: reports cross as `ledare.SpecReport`'s
bytes both ways, every field and every signed zero kept, and a label's
problem as its test, its label and why; its errors are ValueErrors; and it
is a library of its own, apart from spec.py's extension, which the checks
carries, and from reading.py's, which the runner doesn't. reports_rust_test
tests what the crate computes, and reports_test the Python
API over it."""

import math
import sys
import unittest

from ledare.spec import _reports, measurement_pb2, spec_report_pb2


def _measured(label: str, unit: str, relative: float) -> measurement_pb2.Measurement:
    return measurement_pb2.Measurement(
        test="t", label=label, unit=unit, relative_margin=relative, passed=relative > 0
    )


def _report(*measurements: measurement_pb2.Measurement) -> spec_report_pb2.SpecReport:
    report = spec_report_pb2.SpecReport(block="b", pdk="p", module="m")
    report.measurements.extend(measurements)
    return report


class ReportsExtensionTest(unittest.TestCase):
    def test_the_module_is_the_extension(self) -> None:
        self.assertTrue(_reports.__file__.endswith("ledare/spec/_reports.so"))

    def test_it_is_apart_from_the_other_extensions(self) -> None:
        self.assertNotIn("ledare.spec._expectations", sys.modules)
        self.assertNotIn("ledare.spec._reading", sys.modules)
        self.assertNotIn("ledare.layout._core", sys.modules)
        self.assertNotIn("ledare.quantity._quantity", sys.modules)

    def test_a_summarized_report_crosses_as_its_bytes(self) -> None:
        report = _report(
            _measured("y", "V", 0.5),
            _measured("x", "V", 0.25),
            _measured("x", "V", -0.0),
        )
        report.lvs.cell = "c"
        report.supply_cap.SetInParent()
        report.resting.append("rests")
        summarized = spec_report_pb2.SpecReport.FromString(
            _reports.summarize(report.SerializeToString())
        )
        self.assertEqual([s.label for s in summarized.expectations], ["x", "y"])
        # The failing -0 is the worst, its sign kept.
        worst = summarized.expectations[0].worst
        self.assertEqual(math.copysign(1.0, worst.relative_margin), -1.0)
        # Every other field as it was, a message set empty too.
        del summarized.expectations[:]
        self.assertEqual(summarized, report)
        self.assertTrue(summarized.HasField("supply_cap"))
        # The worst of an empty measurement is set, as Python's message sets
        # it.
        empty = _report(measurement_pb2.Measurement())
        summarized = spec_report_pb2.SpecReport.FromString(
            _reports.summarize(empty.SerializeToString())
        )
        self.assertTrue(summarized.expectations[0].HasField("worst"))

    def test_a_labels_units_are_its_problem(self) -> None:
        mixed = _report(_measured("x", "V", 1.0), _measured("x", "mV", 1.0))
        self.assertEqual(
            _reports.unit_problems(mixed.SerializeToString()),
            [
                (
                    "t",
                    "x",
                    "t/x is recorded in V and in mV: a label's measurements are in "
                    "one unit at every condition, its limit's",
                )
            ],
        )

    def test_its_errors_are_value_errors(self) -> None:
        with self.assertRaisesRegex(ValueError, "^a report doesn't decode"):
            _reports.summarize(b"\xff")
        with self.assertRaisesRegex(ValueError, "^a report doesn't decode"):
            _reports.unit_problems(b"\xff")


if __name__ == "__main__":
    unittest.main()
