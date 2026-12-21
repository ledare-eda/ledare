# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The width comparison can fail even when each individual size agrees."""

import unittest
from unittest.mock import patch

from framework_tests.private.reduction.replay import widths
from ledare.spec.measurement_pb2 import Measurement
from ledare.spec.spec_report_pb2 import SpecReport


def _report(i: int, layout: bool) -> SpecReport:
    result = SpecReport(block=f"case{i}")
    if layout:
        result.measurements.add(
            label="area", value=0.1, passed=True, relative_margin=0.9
        ).limit.at_most = 1
    for j in range(200):
        # The first nine sizes fail. The other readings have ample margin.
        value = (10.0 - i) / 20 if j == 0 else 0.0
        result.measurements.add(
            label=str(j),
            value=value,
            passed=value <= 0.05,
            relative_margin=(0.05 - value) / 0.05,
        ).limit.at_most = 0.05
    return result


class Widths(unittest.TestCase):
    def test_scale_and_duplicates(self) -> None:
        m = Measurement(value=2)
        m.limit.at_most = 1
        self.assertEqual(widths._fraction(m), -0.5)
        m.limit.at_least = 2
        m.passed = True
        self.assertEqual(widths._fraction(m), 0)
        m.value = 0
        m.limit.at_least = 0
        self.assertEqual(widths._fraction(m), 0)
        m.no_relative_margin = True
        with self.assertRaises(AssertionError):
            widths._reported(m)
        m.value = float("nan")
        with self.assertRaises(AssertionError):
            widths._fraction(m)
        with self.assertRaises(AssertionError):
            widths._readings(SpecReport(measurements=[m, m]))

    def test_ranking(self) -> None:
        cases = [("p", str(i), f"f{i}", f"r{i}", f"s{i}") for i in range(17)]
        reports = {
            key: _report(i, key[0] != "s")
            for i, case in enumerate(cases)
            for key in case[2:]
        }

        def read(name: str, pdk: str, extracted: bool) -> SpecReport:
            return reports[name]

        with patch.object(widths, "_read", read):
            widths._sweep("p", cases)
            # A change in the report's own score alone should also be caught.
            m = reports["r0"].measurements[1]
            old = m.relative_margin
            m.relative_margin = -1
            with self.assertRaisesRegex(AssertionError, "reported margin"):
                widths._sweep("p", cases)
            m.relative_margin = old
            # Reverse just the two worst scores. Both sizes still fail.
            reports["r0"].measurements[1].value = 0.44
            with self.assertRaisesRegex(AssertionError, r"\(0, 1\)"):
                widths._sweep("p", cases)
            reports["r0"].measurements[1].value = 0.45
            with self.assertRaisesRegex(AssertionError, r"\(0, 1\)"):
                widths._sweep("p", cases)


if __name__ == "__main__":
    unittest.main()
