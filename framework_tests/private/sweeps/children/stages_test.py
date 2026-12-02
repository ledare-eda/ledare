# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A sweep of the buffer whose variant widens its second stage's NMOS, a
field of its child (`ledare_sweep`'s `children`): the sweep's variant of the
child has the width over inverter_x3's parameters, the buffer's variant has
the child variant's parameters in its field, and the record names the child
variant, which the table lists, of a variant whose every check built and
whose layout passes LVS."""

from __future__ import annotations

import unittest
from pathlib import Path

from google.protobuf import text_format

from blocks.buffer.buffer_pb2 import BufferParameters
from blocks.inverter.inverter_pb2 import InverterParameters
from ledare.sweep import sweep_pb2

_PACKAGE = Path("framework_tests/private/sweeps/children")
_CHILD = "@@//framework_tests/private/sweeps/children:stages_wide_second_child_second-"


class StagesTest(unittest.TestCase):
    def test_parameters(self) -> None:
        child = InverterParameters.FromString(
            (
                _PACKAGE / "stages_wide_second_child_second-_gf180mcuD_parameters.binpb"
            ).read_bytes()
        )
        # The width over inverter_x3's, which keeps its PMOS's 7.5 um.
        self.assertEqual(child.wn.um, 3.6)
        self.assertEqual(child.wp.um, 7.5)
        parent = BufferParameters.FromString(
            (_PACKAGE / "stages_wide_second_gf180mcuD_parameters.binpb").read_bytes()
        )
        self.assertEqual(parent.second, child)
        self.assertNotEqual(parent.first, child)

    def test_record(self) -> None:
        record = text_format.Parse(
            (_PACKAGE / "stages_all.txtpb").read_text(), sweep_pb2.SweepReport()
        )
        (variant,) = record.variants
        self.assertEqual(variant.name, "wide_second")
        self.assertEqual(dict(variant.children), {"second": _CHILD})
        self.assertEqual(variant.error, "")
        self.assertEqual(dict(variant.check_errors), {})
        self.assertEqual(list(variant.undeclared), [])
        self.assertTrue(variant.lvs.netlists_match)
        self.assertGreater(variant.width_um, 0)
        for report in (variant.schematic, variant.extracted):
            self.assertEqual(list(report.errors), [])
            self.assertTrue(report.expectations)
        table = (_PACKAGE / "stages_all.txt").read_text()
        self.assertIn(f"  wide_second: second: {_CHILD}\n", table)


if __name__ == "__main__":
    unittest.main()
