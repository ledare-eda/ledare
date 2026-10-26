"""Tests for rendering spec reports as datasheets."""

from __future__ import annotations

import unittest

from google.protobuf import text_format

from ic.ledare.spec import datasheet, spec_report_pb2

_REPORT = """
block: "//ic/blocks/inverter:inverter"
pdk: "sky130A"
expectations {
  test: "test_delay"
  label: "delay"
  passed: true
  evaluations: 5
  worst { value: 4.4e-11 unit: "s" limit { at_most: 1e-10 } }
}
expectations {
  test: "test_static_levels"
  label: "switching_threshold"
  passed: false
  evaluations: 20
  failures: 1
  worst { value: 1.1 unit: "V" limit { between { low: 0.567 high: 1.053 } } }
}
"""


class DatasheetTest(unittest.TestCase):
    def test_combines_condition_shards_and_keeps_the_worst(self) -> None:
        first = text_format.Parse(_REPORT, spec_report_pb2.SpecReport())
        second = spec_report_pb2.SpecReport()
        second.CopyFrom(first)
        first.expectations[0].worst.relative_margin = 0.5
        second.expectations[0].worst.relative_margin = -0.2
        second.expectations[0].worst.value = 1.2e-10
        second.expectations[0].passed = False
        second.expectations[0].failures = 2
        text = datasheet.render([first, second])
        self.assertIn("| Test | Expectation | sky130A |", text)
        self.assertNotIn("sky130A | sky130A", text)
        self.assertIn("120 ps (≤ 100 ps; **FAIL**, 10 conditions)", text)
        combined = datasheet._merge_shards([second, first])[0]
        self.assertEqual(combined.expectations[0].failures, 2)
        self.assertEqual(combined.expectations[0].worst.value, 1.2e-10)
        self.assertEqual(first.expectations[0].evaluations, 5)

    def test_a_nan_margin_remains_the_worst_across_shards(self) -> None:
        first = text_format.Parse(_REPORT, spec_report_pb2.SpecReport())
        second = spec_report_pb2.SpecReport()
        second.CopyFrom(first)
        second.expectations[0].worst.relative_margin = float("nan")
        second.expectations[0].worst.value = float("nan")
        for reports in ([first, second], [second, first]):
            self.assertIn("nan", datasheet.render(reports))

    def test_render(self) -> None:
        report = text_format.Parse(_REPORT, spec_report_pb2.SpecReport())
        text = datasheet.render([report])
        self.assertIn("| Test | Expectation | sky130A |", text)
        self.assertIn("| delay | delay | 44 ps (≤ 100 ps; pass, 5 conditions) |", text)
        self.assertIn("1.1 V (567 mV to 1.053 V; **FAIL**, 20 conditions)", text)

    def test_a_statistic_of_samples_shows_its_estimate_and_bound(self) -> None:
        report = text_format.Parse(_REPORT, spec_report_pb2.SpecReport())
        worst = report.expectations[0].worst
        worst.value = 1.3e-10
        worst.sampled.estimate = 1.08e-10
        worst.sampled.samples = 50
        worst.sampled.confidence = 0.95
        text = datasheet.render([report])
        self.assertIn(
            "| delay | delay | 108 ps, 95% bound 130 ps of 50 samples (≤ 100 ps; ",
            text,
        )

    def test_post_layout_column(self) -> None:
        schematic = text_format.Parse(_REPORT, spec_report_pb2.SpecReport())
        extracted = spec_report_pb2.SpecReport()
        extracted.CopyFrom(schematic)
        extracted.netlist = spec_report_pb2.SpecReport.EXTRACTED
        extracted.lvs.netlists_match = extracted.lvs.properties_match = True
        extracted.expectations[0].worst.value = 5.8e-11
        text = datasheet.render([schematic, extracted])
        self.assertIn("| Test | Expectation | sky130A | sky130A post-layout |", text)
        self.assertIn(
            "| delay | delay | 44 ps (≤ 100 ps; pass, 5 conditions) | 58 ps", text
        )
        self.assertNotIn("UNVERIFIED", text)

    def test_post_layout_without_lvs_is_unverified(self) -> None:
        extracted = text_format.Parse(_REPORT, spec_report_pb2.SpecReport())
        extracted.netlist = spec_report_pb2.SpecReport.EXTRACTED
        for lvs in (None, "netlists_match: false properties_match: true"):
            if lvs is not None:
                text_format.Parse(lvs, extracted.lvs)
            text = datasheet.render([extracted])
            self.assertIn("| sky130A post-layout, **UNVERIFIED** |", text)
            self.assertIn("without a passing LVS report", text)

    def test_quantities(self) -> None:
        self.assertEqual(datasheet._quantity(8.6e6, "Hz"), "8.6 MHz")
        self.assertEqual(datasheet._quantity(0.0278, "V"), "27.8 mV")
        self.assertEqual(datasheet._quantity(2.04, ""), "2.04")
        # A prefix of a unit with a power is raised to it, and the value
        # keeps its digits before the point.
        self.assertEqual(datasheet._quantity(4.302e-10, "m^2"), "430.2 µm^2")
        self.assertEqual(datasheet._quantity(3.5362e-9, "m^2"), "3536 µm^2")
        self.assertEqual(datasheet._quantity(1.2345e-8, "m^2"), "12345 µm^2")
        self.assertEqual(datasheet._quantity(2.5e-7, "m^2"), "250000 µm^2")
        self.assertEqual(datasheet._quantity(1.2e-6, "m^2"), "1.2 mm^2")
        # The power is the first symbol's, which the prefix belongs to.
        self.assertEqual(datasheet._quantity(1e-4, "A/V^2"), "100 µA/V^2")
        self.assertEqual(datasheet._quantity(1e-16, "V^2/Hz"), "100 nV^2/Hz")


if __name__ == "__main__":
    unittest.main()
