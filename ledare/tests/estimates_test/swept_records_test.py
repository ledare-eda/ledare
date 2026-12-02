# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The records and tables of the sweeps of BUILD.bazel (`ledare_sweep`), and
what their variants take of Ledare's estimates.

`resistor_declining` declines, in its own exceptions file, the estimate that
its block, resistor_overridden, gives its own figure for: its variant's
files of what it takes decline it, the reason naming the sweep, in place of
the block's override, and its record says that the decline is the sweep's.
`parent_swept`'s variant changes its child's fields, so the sweep made a
variant of the child, which the variant places: its record and its table
name it."""

from __future__ import annotations

import unittest
from pathlib import Path

from google.protobuf import text_format

from ledare import exceptions_pb2
from ledare.sweep import sweep_pb2

_PACKAGE = Path("ledare/tests/estimates_test")
_LABEL = "@@//ledare/tests/estimates_test"


def _record(name: str) -> sweep_pb2.SweepReport:
    return text_format.Parse(
        (_PACKAGE / f"{name}_all.txtpb").read_text(), sweep_pb2.SweepReport()
    )


class SweptRecordsTest(unittest.TestCase):
    def test_the_sweeps_decline(self) -> None:
        estimates = _PACKAGE / "resistor_declining_estimates" / "gf180mcuD"
        taken = exceptions_pb2.TakenEstimates.FromString(
            (estimates / "mismatch_estimates.binpb").read_bytes()
        )
        self.assertEqual(list(taken.declined), ["estimated_resistor_mismatch"])
        self.assertEqual(list(taken.overridden), [])
        reasons = exceptions_pb2.EstimateReasons.FromString(
            (estimates / "estimates_spec.binpb").read_bytes()
        )
        self.assertEqual(
            [(found.estimate, found.why) for found in reasons.declined],
            [
                (
                    "estimated_resistor_mismatch",
                    f"the sweep {_LABEL}:resistor_declining: a test of a sweep's "
                    "decline over its block's override",
                )
            ],
        )
        self.assertEqual(list(reasons.overridden), [])
        record = _record("resistor_declining")
        self.assertEqual(
            list(record.declined_estimates), ["estimated_resistor_mismatch"]
        )
        self.assertEqual(dict(record.estimate_overrides), {})
        (variant,) = record.variants
        (chosen,) = variant.schematic.chosen
        self.assertTrue(chosen.declined)

    def test_the_child_variant(self) -> None:
        record = _record("parent_swept")
        (variant,) = record.variants
        self.assertEqual(variant.name, "own")
        self.assertEqual(
            dict(variant.children),
            {"resistor": f"{_LABEL}:parent_swept_own_child_resistor-"},
        )
        table = (_PACKAGE / "parent_swept_all.txt").read_text()
        self.assertIn(
            "Child variants: the variants of the block's children that the sweep "
            "made, which each variant places in place of the block's child:\n"
            f"  own: resistor: {_LABEL}:parent_swept_own_child_resistor-\n",
            table,
        )


if __name__ == "__main__":
    unittest.main()
