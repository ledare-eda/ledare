"""Tests for rendering spec reports as datasheets."""

from __future__ import annotations

import contextlib
import io
import os
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from google.protobuf import text_format

from ic.ledare.spec import datasheet, spec_report_pb2
from ic.ledare.sweep import sweep_pb2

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

    def test_refuses_different_blocks_or_variants_in_one_column(self) -> None:
        first = text_format.Parse(_REPORT, spec_report_pb2.SpecReport())
        second = spec_report_pb2.SpecReport()
        second.CopyFrom(first)
        second.block = "//another:block"
        with self.assertRaisesRegex(ValueError, "one block"):
            datasheet.render([first, second])
        second.block = first.block
        second.module = "another_variant"
        with self.assertRaisesRegex(ValueError, "different modules"):
            datasheet.render([first, second])

    def test_input_order_does_not_change_the_document(self) -> None:
        first = text_format.Parse(_REPORT, spec_report_pb2.SpecReport())
        second = spec_report_pb2.SpecReport()
        second.CopyFrom(first)
        second.pdk = "gf180mcuD"
        self.assertEqual(
            datasheet.render([first, second]), datasheet.render([second, first])
        )

    def test_failed_evaluations_remain_visible(self) -> None:
        first = text_format.Parse(_REPORT, spec_report_pb2.SpecReport())
        second = spec_report_pb2.SpecReport(block=first.block, pdk="gf180mcuD")
        second.errors.add(test="test_delay", message="could not measure delay")
        rendered = datasheet.render([first, second])
        self.assertIn("**ERROR**", rendered)
        self.assertIn("gf180mcuD, test_delay: could not measure delay", rendered)

    def test_writes_and_checks_a_file_from_sharded_output_directories(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            outputs = root / "test.outputs"
            shard = outputs / "shard_0_of_2"
            shard.mkdir(parents=True)
            source = shard / "spec_report.textproto"
            source.write_text(_REPORT)
            output = root / "qualification.md"
            args = ["test.outputs", str(source), "--output", "qualification.md"]
            with mock.patch.dict(os.environ, {"BUILD_WORKING_DIRECTORY": directory}):
                self.assertEqual(datasheet.main(args), 0)
                generated = output.read_text()
                self.assertIn("Generated by", generated)
                self.assertIn(
                    "5 conditions", generated
                )  # Overlapping paths count once.
                self.assertNotIn("10 conditions", generated)
                self.assertEqual(datasheet.main([*args, "--check"]), 0)
                source.write_text(_REPORT.replace("4.4e-11", "5.5e-11"))
                with contextlib.redirect_stderr(io.StringIO()):
                    self.assertEqual(datasheet.main([*args, "--check"]), 1)
                self.assertEqual(output.read_text(), generated)
                self.assertEqual(datasheet.main(args), 0)
                self.assertIn("55 ps", output.read_text())

    def test_empty_input_directory_does_not_erase_a_qualification(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            output = root / "qualification.md"
            output.write_text("Keep this.")
            with contextlib.redirect_stderr(io.StringIO()):
                self.assertEqual(
                    datasheet.main([directory, "--output", str(output)]), 1
                )
            self.assertEqual(output.read_text(), "Keep this.")

    def test_sweep_variant_keeps_failures_and_lvs_verification(self) -> None:
        sweep = sweep_pb2.SweepReport(
            block="//ic/blocks/inverter:inverter", pdk="sky130A"
        )
        variant = sweep.variants.add(name="base", width_um=2, height_um=3)
        variant.drc.violations = 1
        variant.lvs.netlists_match = True  # Properties fail.
        variant.extracted.CopyFrom(
            text_format.Parse(_REPORT, spec_report_pb2.SpecReport())
        )
        variant.extracted.netlist = spec_report_pb2.SpecReport.EXTRACTED
        variant.extracted.lvs.CopyFrom(variant.lvs)
        rendered = datasheet.render_variant([sweep], "base")
        self.assertIn("| sky130A | 2 × 3 | 1 | **FAIL** |", rendered)
        self.assertIn("UNVERIFIED", rendered)
        self.assertIn("**FAIL**, 20 conditions", rendered)
        variant.extracted.lvs.properties_match = True
        with self.assertRaisesRegex(ValueError, "inconsistent LVS"):
            datasheet.render_variant([sweep], "base")
        variant.extracted.lvs.CopyFrom(variant.lvs)
        with self.assertRaisesRegex(ValueError, "one SweepReport per PDK"):
            datasheet.render_variant([sweep, sweep], "base")
        variant.error = "extraction failed"
        with self.assertRaisesRegex(ValueError, "variant has errors"):
            datasheet.render_variant([sweep], "base")
        with self.assertRaisesRegex(ValueError, "expected one variant"):
            datasheet.render_variant([sweep], "missing")

    def test_quantities(self) -> None:
        self.assertEqual(datasheet._quantity(27e-18, "F"), "27 aF")
        self.assertEqual(datasheet._quantity(42.2e-15, "J"), "42.2 fJ")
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
