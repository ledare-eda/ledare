# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A sweep of the inverter through layout and post-layout simulation, its
spec's delay and area tests alone (`ledare_sweep`'s `tests`), of a variant
at a width that no target declares: the record holds its layout's checks,
the sign-off checks of its cell and circuit and those that read the
electromigration check's pool beside it, and its spec reports before and
after layout of the two tests alone, which measure the cell that its own
layout action drew, its delay's limit the inverter's requirement on
gf180mcuD, as a variant changes the parameters alone. The in-process
sweep's case, sweep_inverter_test.py's `test_sweep`, ported.

    widths_record_test --sweep <rlocation>... --parameters <rlocation>
        --block <rlocation of each shard of the inverter's own report>...
"""

from __future__ import annotations

import argparse
import hashlib
import sys
import unittest
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from blocks.inverter.inverter_pb2 import InverterParameters
from ledare.spec import datasheet, spec_report_pb2
from ledare.sweep import sweep_pb2

_ARGS = argparse.Namespace()


def _located(rlocation: str) -> Path:
    files = runfiles.Create()
    found = files.Rlocation(rlocation) if files is not None else None
    if found is None:
        raise FileNotFoundError(rlocation)
    return Path(found)


def _of(paths: list[str], suffix: str) -> list[Path]:
    return [_located(path) for path in paths if path.endswith(suffix)]


class WidthsRecordTest(unittest.TestCase):
    def setUp(self) -> None:
        (record_path,) = _of(_ARGS.sweep, ".txtpb")
        self.record = text_format.Parse(
            record_path.read_text(), sweep_pb2.SweepReport()
        )
        (self.wide,) = self.record.variants
        (table_path,) = _of(_ARGS.sweep, ".txt")
        self.table = table_path.read_text()

    def test_the_variant_is_at_its_width(self) -> None:
        self.assertEqual((self.wide.name, self.wide.error), ("wide", ""))
        self.assertEqual(dict(self.wide.check_errors), {})
        (path,) = _of(_ARGS.parameters, ".binpb")
        parameters = InverterParameters.FromString(path.read_bytes())
        self.assertEqual(parameters.wn.um, 2)
        # The record holds the file by its digest, which a tool given it
        # holds it to.
        self.assertEqual(
            self.wide.parameters_sha256, hashlib.sha256(path.read_bytes()).hexdigest()
        )

    def test_its_layouts_checks(self) -> None:
        wide = self.wide
        self.assertEqual(wide.drc.violations, 0)
        # The inverter's layout is measured for matching, but has no groups.
        self.assertEqual(
            (wide.matching.pdk, list(wide.matching.groups)), ("gf180mcuD", [])
        )
        self.assertTrue(wide.lvs.netlists_match and wide.lvs.properties_match)

    def test_its_signoff_checks(self) -> None:
        """The sign-off checks of its cell and circuit, and those that read
        the electromigration check's pool beside it, from the simulations
        that the variant's electromigration check's pool ran; the
        high-voltage wells, as GF180MCU marks them by their devices, and
        the current that a PDK prefers in a resistor, as it states none,
        which gf180mcuD lists as unimplemented: each its status, which its
        entry carries into its field, no report. The matched cuts are
        checked, though the inverter has no matched device."""
        wide = self.wide
        self.assertEqual(list(wide.signoff.errors), [])
        self.assertIn("tap_distance", wide.signoff.checked)
        self.assertIn("well_bias", wide.signoff.checked)
        self.assertIn("matched_cuts", wide.signoff.checked)
        self.assertEqual(wide.voltages.error, "")
        self.assertEqual(list(wide.voltages.activities), ["cycling"])
        self.assertEqual(wide.voltages.conditions, wide.electromigration.conditions)
        self.assertEqual(wide.resistor_currents.error, "")
        for status in (wide.high_voltage_wells, wide.preferred_resistor_currents):
            # The status alone: its process and why, no report's field.
            self.assertEqual(
                [field.name for field, _ in status.ListFields()], ["pdk", "unchecked"]
            )
            self.assertEqual(status.pdk, "gf180mcuD")
            self.assertTrue(
                status.unchecked.startswith("gf180mcuD lists it as unimplemented: ")
            )

    def test_its_spec_reports(self) -> None:
        wide = self.wide
        self.assertEqual(wide.extracted.netlist, spec_report_pb2.SpecReport.EXTRACTED)
        self.assertEqual(wide.extracted.lvs, wide.lvs)
        delay_limit = [
            e.worst.limit.at_most
            for path in _of(_ARGS.block, ".txtpb")
            for e in text_format.Parse(
                path.read_text(), spec_report_pb2.SpecReport()
            ).expectations
            if e.label == "delay"
        ]
        # Only the named tests ran, before and after layout; before it, the
        # area's test was left to the check after layout.
        expected = [
            ("test_area", "area"),
            ("test_delay", "delay"),
            ("test_delay", "energy"),
            ("test_delay", "energy_budget"),
        ]
        for spec_report, tests in (
            (wide.schematic, expected[1:]),
            (wide.extracted, expected),
        ):
            self.assertEqual(
                [(e.test, e.label) for e in spec_report.expectations], tests
            )
            # The area's limit is the inverter's, the wide inverter is
            # faster than the delay's limit asks, and every inverter takes
            # at least its load's C V^2, the energy's floor. The energy's
            # budget is the inverter's own: whether the variant meets it is
            # the inverter's matter, not the sweep's, so the test checks
            # only how wiring changes it.
            for summary in spec_report.expectations[: len(tests) - 1]:
                self.assertTrue(summary.passed, summary.label)
            # The variant changes the parameters only: its delay's limit is
            # the inverter's requirement on gf180mcuD, as the inverter's own
            # check holds its delay to.
            (delay,) = [e for e in spec_report.expectations if e.label == "delay"]
            self.assertEqual([delay.worst.limit.at_most], delay_limit)
        self.assertEqual(
            [(left.test, list(left.labels)) for left in wide.schematic.left_to_layout],
            [("test_area", ["area"])],
        )
        (schematic_delay, _, schematic_energy) = wide.schematic.expectations
        (extracted_area, extracted_delay, _, extracted_energy) = (
            wide.extracted.expectations
        )
        # Wiring makes the extracted inverter slower, and adds capacitance
        # that the supply charges every cycle.
        self.assertGreater(extracted_delay.worst.value, schematic_delay.worst.value)
        self.assertGreater(extracted_energy.worst.value, schematic_energy.worst.value)
        # The check after layout measured the cell that its layout action
        # drew.
        self.assertAlmostEqual(
            extracted_area.worst.value / (wide.width_um * wide.height_um * 1e-12), 1
        )

    def test_its_datasheet(self) -> None:
        """The datasheet of the variant, of the record as the sweep wrote
        it, whose spec reports name the variant's own target and the record
        the inverter (docs/sweeps.md, "Results")."""
        self.assertEqual(self.record.block, "//blocks/inverter:inverter")
        self.assertEqual(
            {self.wide.target, self.wide.schematic.block, self.wide.extracted.block},
            {"//framework_tests/private/sweeps:widths_wide"},
        )
        rendered = datasheet.render_variant([self.record], "wide")
        self.assertIn(
            "| gf180mcuD | %g × %g | 0 | pass | 0 |"
            % (self.wide.width_um, self.wide.height_um),
            rendered,
        )
        self.assertIn(
            "| Test | Expectation | gf180mcuD | gf180mcuD post-layout |", rendered
        )
        # Its spec reports of an unrelated target of the variant's name.
        unrelated = sweep_pb2.SweepReport()
        unrelated.CopyFrom(self.record)
        for report in (
            unrelated.variants[0].schematic,
            unrelated.variants[0].extracted,
        ):
            report.block = "//unrelated:unrelated_wide"
        with self.assertRaisesRegex(ValueError, "spec identity differs from sweep"):
            datasheet.render_variant([unrelated], "wide")

    def test_its_row(self) -> None:
        header, row = self.table.splitlines()[:2]
        self.assertEqual(header.split()[:3], ["variant", "size", "µm"])
        self.assertEqual(row.split()[0], "wide")
        self.assertNotIn("error", row)


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--sweep", nargs="+", required=True)
    parser.add_argument("--parameters", nargs="+", required=True)
    parser.add_argument("--block", nargs="+", required=True)
    parser.parse_args(sys.argv[1:], namespace=_ARGS)
    unittest.main(argv=sys.argv[:1])


if __name__ == "__main__":
    main()
