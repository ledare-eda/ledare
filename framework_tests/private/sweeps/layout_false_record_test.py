# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A sweep of the inverter at its own parameters that draws no layout
(`ledare_sweep`'s `layout = False`; proposals/done/bazel_sweeps.md, step 1): its
spec check before layout, planned without the layout's cells, measures each
test that reads no cells as the block's own check before layout does, and
`test_area`, which reads `layout().area`, is the runner's error, which the
table lists among the spec errors; its circuit-only sign-off is the
circuit's sign-off and the checks beside the electromigration check's pool
that read no cells; and its table has their columns, `signoff` and `volts`,
and none of a layout's checks nor of the area.

With `--selected`, of the sweep that runs a verification of its own, a spec
of the inverter's tests that read no cells, all but `test_area`
(`ledare_sweep`'s `verification`), or that names those tests alone
(`ledare_sweep`'s `tests`, the runner's `--test`): its report has no error at
all, and the table lists none."""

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

    def test_the_area_is_the_runners_error(self) -> None:
        """`test_area` reads `layout().area`, which the block under test has
        none of where the check reads no cells: the runner's error, its only
        error, and no measurement of it; of the selected spec, which has no
        `test_area`, no error."""
        swept = self.variant.schematic
        if _ARGS.selected:
            self.assertEqual(list(swept.errors), [])
            self.assertNotIn(_AREA, [found.test for found in swept.measurements])
            self.assertNotIn("Spec errors:", self.table)
            return
        self.assertEqual([error.test for error in swept.errors], [_AREA])
        self.assertIn(
            "has no layout cells, so its spec can't measure its layout",
            swept.errors[0].message,
        )
        self.assertNotIn(_AREA, [found.test for found in swept.measurements])
        self.assertIn(
            "\nSpec errors:\n  base, schematic: test_area: "
            "blocks/inverter/inverter.spec:74:31: ",
            self.table,
        )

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
