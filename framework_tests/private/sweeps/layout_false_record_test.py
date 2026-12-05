# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A sweep of the inverter at its own parameters that draws no layout
(`ledare_sweep`'s `layout = False`; proposals/done/bazel_sweeps.md, step 1): its
spec check before layout, which reads none of the layout, as every block's,
measures each test as the block's own check before layout does, and leaves
out `test_area`, which reads `layout().area`, with no error: the table names
it below it, unchecked, as the sweep draws no layout and so has no check
after layout to judge it; its circuit-only sign-off is the
circuit's sign-off and the checks beside the electromigration check's pool
that read no cells; and its table has their columns, `signoff` and `volts`,
and none of a layout's checks nor of the area.

With `--selected`, of the sweep that runs a verification of its own, a spec
of the inverter's tests that read no cells, all but `test_area`
(`ledare_sweep`'s `verification`), or that names those tests alone
(`ledare_sweep`'s `tests`, the runner's `--test`): its report has no error at
all and leaves no test out, and the table names none."""

from __future__ import annotations

import argparse
import sys
import unittest
from pathlib import Path

from google.protobuf import text_format
from google.protobuf.message import Message
from python.runfiles import runfiles

from ledare.spec import spec_report_pb2
from ledare.sweep import sweep_pb2

_ARGS = argparse.Namespace()

# The test that reads the layout.
_AREA = "test_area"

# The checks that read the electromigration check's pool beside it and no
# drawn cells, which the variant runs, and those that read the cells, which
# it doesn't, with the electromigration check's own and the layout's.
_RUN = (
    "diode_bias",
    "hot_carriers",
    "preferred_resistor_currents",
    "resistor_currents",
    "voltages",
)
_NOT_RUN = (
    "electromigration",
    "high_voltage_wells",
    "narrow_poly",
    "poly_currents",
    "drc",
    "lvs",
    "extracted",
    "symmetry",
    "matching",
)


def _located(rlocation: str) -> Path:
    files = runfiles.Create()
    found = files.Rlocation(rlocation) if files is not None else None
    if found is None:
        raise FileNotFoundError(rlocation)
    return Path(found)


def _of(paths: list[str], suffix: str) -> list[Path]:
    return [_located(path) for path in paths if path.endswith(suffix)]


def _texts(messages: list[Message]) -> list[str]:
    return [text_format.MessageToString(message) for message in messages]


class LayoutFalseRecordTest(unittest.TestCase):
    def setUp(self) -> None:
        (record_path,) = _of(_ARGS.sweep, ".txtpb")
        self.record = text_format.Parse(
            record_path.read_text(), sweep_pb2.SweepReport()
        )
        (self.variant,) = self.record.variants
        (table_path,) = _of(_ARGS.sweep, ".txt")
        self.table = table_path.read_text()
        (block_path,) = _of(_ARGS.schematic, ".txtpb")
        self.block = text_format.Parse(
            block_path.read_text(), spec_report_pb2.SpecReport()
        )

    def test_the_variant_is_checked(self) -> None:
        self.assertEqual(self.record.block, "//blocks/inverter:inverter")
        self.assertEqual(self.variant.name, "base")
        self.assertEqual(self.variant.error, "")
        self.assertEqual(dict(self.variant.check_errors), {})

    def test_the_tests_that_read_no_cells_measure_as_the_blocks(self) -> None:
        """Each test but `test_area` measured, its expectations and its
        measurements the block's own check's before layout, whose layout's
        cells they don't read."""
        swept = self.variant.schematic
        self.assertEqual(swept.netlist, spec_report_pb2.SpecReport.SCHEMATIC)
        tests = {summary.test for summary in swept.expectations}
        self.assertEqual(tests, {"test_static_levels", "test_delay"})
        for field in ("expectations", "measurements"):
            with self.subTest(field):
                self.assertTrue(getattr(swept, field))
                self.assertEqual(
                    _texts(list(getattr(swept, field))),
                    _texts(
                        [
                            found
                            for found in getattr(self.block, field)
                            if found.test != _AREA
                        ]
                    ),
                )
        self.assertEqual(
            [error.test for error in self.block.errors if error.test != _AREA], []
        )

    def test_the_area_is_left_out_and_unchecked(self) -> None:
        """`test_area` reads `layout().area`, which the check before layout
        reads none of: it leaves the test out, with no error and no
        measurement of it, as the block's own check before layout does, and
        the table names it below it, among no spec errors, as unchecked,
        promising no check after layout, which the sweep doesn't have; the
        selected spec has no `test_area`, and leaves nothing."""
        swept = self.variant.schematic
        self.assertEqual(list(swept.errors), [])
        self.assertNotIn(_AREA, [found.test for found in swept.measurements])
        self.assertNotIn("Spec errors:", self.table)
        if _ARGS.selected:
            self.assertEqual(list(swept.left_to_layout), [])
            self.assertNotIn("Unchecked", self.table)
            return
        self.assertEqual(
            [(left.test, list(left.labels)) for left in swept.left_to_layout],
            [(_AREA, ["area"])],
        )
        self.assertEqual(
            _texts(list(swept.left_to_layout)), _texts(list(self.block.left_to_layout))
        )
        self.assertIn(
            "\nUnchecked: the checks before layout read none of the layout, and "
            "the sweep draws none, so nothing judges the tests that need the drawn "
            "layout:\n  test_area needs the drawn layout, which a check before "
            "layout doesn't read: it reads the drawn cell's size, layout().area or "
            "layout().width",
            self.table,
        )
        self.assertNotIn("check after layout", self.table)
        self.assertNotIn("checks after layout", self.table)

    def test_the_circuit_only_signoff(self) -> None:
        """The circuit's sign-off: the checks that read the circuit alone,
        with no error, every other hazard unchecked; and the checks beside
        the pool that read no cells, each with no error, and none that read
        them or a layout."""
        signoff = self.variant.signoff
        self.assertEqual(signoff.pdk, "gf180mcuD")
        self.assertEqual(list(signoff.errors), [])
        self.assertIn("well_bias", signoff.checked)
        self.assertIn("device_sizes", signoff.checked)
        for check in _RUN:
            with self.subTest(check):
                self.assertTrue(self.variant.HasField(check))
                self.assertEqual(getattr(self.variant, check).error, "")
                self.assertEqual(getattr(self.variant, check).pdk, "gf180mcuD")
        # gf180mcuD lists the preferred resistor currents as unimplemented:
        # the field holds the status alone, its process and why.
        status = self.variant.preferred_resistor_currents
        self.assertEqual(
            [field.name for field, _ in status.ListFields()], ["pdk", "unchecked"]
        )
        self.assertTrue(
            status.unchecked.startswith("gf180mcuD lists it as unimplemented: ")
        )
        for check in _NOT_RUN:
            with self.subTest(check):
                self.assertFalse(self.variant.HasField(check))
        self.assertEqual((self.variant.width_um, self.variant.height_um), (0, 0))

    def test_its_table(self) -> None:
        """Its columns: `signoff` and `volts`, then each measured
        expectation's, none of a layout's checks and no `area`; its row, the
        circuit's sign-off finding nothing short and `volts` the hot carrier
        check's MN and MP, which the variant doesn't list, as a sweep counts
        what a block lists too."""
        header, row = self.table.splitlines()[:2]
        self.assertEqual(
            header.split(),
            [
                "variant",
                "signoff",
                "volts",
                "delay",
                "energy",
                "energy_budget",
                "output_high",
                "output_low",
                "peak_gain",
                "switching_threshold",
            ],
        )
        self.assertEqual(row.split()[:3], ["base", "ok", "2"])
        self.assertNotIn("error", row)
        self.assertNotIn(" / ", row)
        self.assertNotIn("Check errors:", self.table)
        self.assertIn("schematic, as no layout is drawn", self.table)


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--sweep", nargs="+", required=True)
    parser.add_argument("--schematic", nargs="+", required=True)
    parser.add_argument(
        "--selected",
        action="store_true",
        help="the sweep runs a spec of the inverter's tests that read no cells",
    )
    parser.parse_args(sys.argv[1:], namespace=_ARGS)
    unittest.main(argv=sys.argv[:1])


if __name__ == "__main__":
    main()
