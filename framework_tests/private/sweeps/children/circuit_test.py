# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A sweep of the buffer on sky130A drawing no layout (`ledare_sweep`'s
`layout = False`, `:circuit`), its static levels' test alone: a variant
that widens the second stage past `inverter_x3`, whose child variant the
sweep makes and the variant places, so that no cell is undeclared, and the
buffer at its own parameters. Each runs, of the sign-off checks, those that
need no layout: the well bias, which sky130A answers unchecked, so that it
is checked against Ledare's estimate of it, the device sizes, the MOS
capacitors' gate area and the speed-critical fanout, against Ledare's
estimates too; and of the checks that read the electromigration check's
pool, simulated from the circuit, the voltages and the resistor currents,
but not the high-voltage wells, which read the drawn marker. The in-process
sweep's case, framework_tests/private/sweep_buffer_test.py's, ported."""

from __future__ import annotations

import unittest
from pathlib import Path

from google.protobuf import text_format

from ledare.sweep import sweep_pb2

_PACKAGE = Path("framework_tests/private/sweeps/children")
_CHILD = "@@//framework_tests/private/sweeps/children:circuit_second_wide_child_second-"


class CircuitTest(unittest.TestCase):
    def test_record(self) -> None:
        record = text_format.Parse(
            (_PACKAGE / "circuit_all.txtpb").read_text(), sweep_pb2.SweepReport()
        )
        base, wide = record.variants
        self.assertEqual((base.name, wide.name), ("base", "second_wide"))
        # The child variant that the wider stage places; none at the
        # buffer's own parameters.
        self.assertEqual(dict(wide.children), {"second": _CHILD})
        self.assertEqual(dict(base.children), {})
        for variant in (base, wide):
            self.assertEqual(variant.error, "")
            self.assertEqual(dict(variant.check_errors), {})
            self.assertEqual(list(variant.undeclared), [])
            self.assertEqual(variant.undeclared_error, "")
            # Its spec's test of the static levels before layout, and no
            # check of a layout's.
            self.assertEqual(list(variant.schematic.errors), [])
            self.assertEqual(
                {e.test for e in variant.schematic.expectations},
                {"test_static_levels"},
            )
            self.assertFalse(variant.HasField("extracted"))
            self.assertFalse(variant.HasField("drc"))
            # The checks that read the pool and need no layout, from the
            # pool simulated for them; not the high-voltage wells, which
            # read the drawn marker; the well bias, which sky130A answers
            # unchecked, against Ledare's estimate of it; the device sizes,
            # which read the circuit too; and the MOS capacitors' gate area
            # and the speed-critical fanout, against Ledare's estimates too.
            self.assertEqual(variant.voltages.error, "")
            self.assertEqual(list(variant.voltages.activities), ["cycling"])
            self.assertEqual(variant.resistor_currents.error, "")
            self.assertFalse(variant.HasField("high_voltage_wells"))
            self.assertEqual(
                list(variant.signoff.checked),
                [
                    "well_bias",
                    "device_sizes",
                    "mos_capacitor_area",
                    "speed_critical_fanout",
                ],
            )
            self.assertEqual(
                [e.estimate for e in variant.signoff.estimated],
                [
                    "estimated_well_bias",
                    "estimated_mos_capacitor_area",
                    "estimated_speed_critical_fanout",
                ],
            )
        table = (_PACKAGE / "circuit_all.txt").read_text()
        header = table.splitlines()[0].split()
        self.assertEqual(header[1:3], ["signoff", "volts"])
        self.assertIn(f"  second_wide: second: {_CHILD}\n", table)


if __name__ == "__main__":
    unittest.main()
