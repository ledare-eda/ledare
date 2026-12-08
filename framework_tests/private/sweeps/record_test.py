# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A sweep of the inverter at its own parameters (`ledare_sweep`): its
record's measurements, before and after layout, are the block's own
reports', as its variant is the block at its parameters; and its table's
row has every column, with no check that failed."""

from __future__ import annotations

import argparse
import sys
import unittest
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from ledare.spec import spec_report_pb2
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


def _report(paths: list[str]) -> spec_report_pb2.SpecReport:
    """A spec check's report, of its one shard."""
    (path,) = _of(paths, ".txtpb")
    return text_format.Parse(path.read_text(), spec_report_pb2.SpecReport())


def _measured(report: spec_report_pb2.SpecReport) -> spec_report_pb2.SpecReport:
    """`report` but the block that it names, the sweep's variant or the
    block."""
    found = spec_report_pb2.SpecReport()
    found.CopyFrom(report)
    found.ClearField("block")
    return found


class OwnRecordTest(unittest.TestCase):
    def setUp(self) -> None:
        (record_path,) = _of(_ARGS.sweep, ".txtpb")
        self.record = text_format.Parse(
            record_path.read_text(), sweep_pb2.SweepReport()
        )
        (table_path,) = _of(_ARGS.sweep, ".txt")
        self.table = table_path.read_text()

    def test_the_variant_is_the_block_at_its_parameters(self) -> None:
        self.assertEqual(self.record.block, "//blocks/inverter:inverter")
        self.assertEqual(self.record.pdk, "gf180mcuD")
        (variant,) = self.record.variants
        self.assertEqual(variant.name, "base")
        self.assertEqual(variant.error, "")
        self.assertEqual(dict(variant.check_errors), {})
        self.assertEqual(
            variant.schematic.block, "//framework_tests/private/sweeps:own_base"
        )

    def test_its_measurements_are_the_blocks(self) -> None:
        (variant,) = self.record.variants
        for field, paths in (
            ("schematic", _ARGS.schematic),
            ("extracted", _ARGS.extracted),
        ):
            with self.subTest(field):
                swept = getattr(variant, field)
                self.assertTrue(swept.expectations)
                self.assertEqual(
                    text_format.MessageToString(_measured(swept)),
                    text_format.MessageToString(_measured(_report(paths))),
                )

    def test_its_row(self) -> None:
        """Its row's checks' columns, as the block's own checks find them on
        gf180mcuD: a cell of 3.5 by 7.5 um, the box of the cells that its
        layout drew (the inverter's golden pins its drawing); DRC's 0 rule
        violations and LVS's match; the electromigration check's nothing
        over its limits; and the two items of `signoff` and of `volts` that
        the inverter's exceptions file lists there, the butted taps' MN and
        MP and the hot carrier check's MN and MP, as a sweep counts what a
        block lists."""
        header, row = self.table.splitlines()[:2]
        self.assertEqual(
            header.split()[:10],
            [
                "variant",
                "size",
                "µm",
                "DRC",
                "LVS",
                "sym",
                "match",
                "em",
                "signoff",
                "volts",
            ],
        )
        self.assertEqual(
            row.split()[:9], ["base", "3.5x7.4", "0", "ok", "-", "-", "ok", "2", "2"]
        )
        (variant,) = self.record.variants
        self.assertAlmostEqual(variant.width_um, 3.5, delta=0.05)
        self.assertAlmostEqual(variant.height_um, 7.44, delta=0.05)
        self.assertNotIn("error", row)
        self.assertNotIn("Check errors:", self.table)


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--sweep", nargs="+", required=True)
    parser.add_argument("--schematic", nargs="+", required=True)
    parser.add_argument("--extracted", nargs="+", required=True)
    parser.parse_args(sys.argv[1:], namespace=_ARGS)
    unittest.main(argv=sys.argv[:1])


if __name__ == "__main__":
    main()
