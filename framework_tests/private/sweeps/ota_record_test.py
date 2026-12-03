# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Sweeps of the OTA drawing no layout (`ledare_sweep`'s `layout = False`),
its operating point's test alone: of a variant whose layout can't be drawn,
whose spec check before layout measures it, as the test reads nothing of
the layout, and which has no check after layout; and of the OTA at its
parameters by its own spec and by a spec of another limit on its supply
current (`verification`), whose records differ in that limit alone, read
from the same simulations. The in-process sweep's cases,
blocks/ota/ota_sweep_data_test.py's, ported.

    ota_record_test --undrawable <rlocation>... --own <rlocation>...
        --other <rlocation>...
"""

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


def _record(paths: list[str]) -> sweep_pb2.SweepReport:
    files = runfiles.Create()
    (found,) = [
        files.Rlocation(path) if files is not None else None
        for path in paths
        if path.endswith(".txtpb")
    ]
    if found is None:
        raise FileNotFoundError(paths)
    return text_format.Parse(Path(found).read_text(), sweep_pb2.SweepReport())


def _limits(report: spec_report_pb2.SpecReport) -> set[str]:
    """The limits of the supply current's measurements, as text."""
    return {
        text_format.MessageToString(found.limit, as_one_line=True)
        for found in report.measurements
        if found.label == "supply_current"
    }


class OtaRecordTest(unittest.TestCase):
    def test_a_variant_whose_layout_cant_be_drawn_checks_its_operating_point(
        self,
    ) -> None:
        # M6 of one finger, which the schematic draws and the layout can't
        # split between its two rows' places: the operating point's tests,
        # which read nothing of the layout, recorded.
        (found,) = _record(_ARGS.undrawable).variants
        self.assertEqual((found.name, found.error), ("undrawable", ""))
        self.assertEqual(dict(found.check_errors), {})
        self.assertEqual(list(found.schematic.errors), [])
        self.assertTrue(found.schematic.measurements)
        self.assertEqual(
            {m.test for m in found.schematic.measurements}, {"test_operating_point"}
        )
        self.assertFalse(found.HasField("extracted"))

    def test_a_spec_of_another_limit_records_another_report(self) -> None:
        # The base OTA's supply current within 25 % of what its bias sets,
        # not 20 %: the same simulations, its own record of that limit.
        (own,) = _record(_ARGS.own).variants
        (other,) = _record(_ARGS.other).variants
        self.assertTrue(_limits(own.schematic))
        self.assertNotEqual(_limits(other.schematic), _limits(own.schematic))
        # The rest of its record is the same, its parameters' digest among
        # it, but the variant that its report and its record name, each
        # sweep's own.
        for report in (own, other):
            del report.schematic.measurements[:]
            del report.schematic.expectations[:]
            report.schematic.ClearField("block")
            report.ClearField("target")
        self.assertEqual(
            text_format.MessageToString(other), text_format.MessageToString(own)
        )


def main() -> None:
    parser = argparse.ArgumentParser()
    for flag in ("--undrawable", "--own", "--other"):
        parser.add_argument(flag, nargs="+", required=True)
    parser.parse_args(sys.argv[1:], namespace=_ARGS)
    unittest.main(argv=sys.argv[:1])


if __name__ == "__main__":
    main()
