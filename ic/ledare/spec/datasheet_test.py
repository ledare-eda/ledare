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
  label: "delay_10ff"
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
    def test_render(self) -> None:
        report = text_format.Parse(_REPORT, spec_report_pb2.SpecReport())
        text = datasheet.render([report])
        self.assertIn("| Test | Expectation | sky130A |", text)
        self.assertIn(
            "| delay | delay_10ff | 44 ps (≤ 100 ps; pass, 5 conditions) |", text
        )
        self.assertIn("1.1 V (567 mV to 1.053 V; **FAIL**, 20 conditions)", text)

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
            "| delay | delay_10ff | 44 ps (≤ 100 ps; pass, 5 conditions) | 58 ps", text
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


if __name__ == "__main__":
    unittest.main()
