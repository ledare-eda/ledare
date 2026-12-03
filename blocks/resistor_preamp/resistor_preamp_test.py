# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""The replica's scaling and its connections in the schematic; the layout's
tests are in resistor_preamp_layout_test.py."""

from __future__ import annotations

import unittest

from blocks.resistor_preamp.resistor_preamp_pb2 import ResistorPreampParameters
from ledare import block as block_lib
from ledare import units
from ledare.pdk import testing as pdk_testing

RESISTOR_PREAMP = block_lib.load("//blocks/resistor_preamp:resistor_preamp")
resistor_preamp = RESISTOR_PREAMP.generator


def _params() -> ResistorPreampParameters:
    # The resistor-load preamplifier's parameters on sky130A.
    return RESISTOR_PREAMP.parameters("sky130A", ResistorPreampParameters)


class ResistorPreampTest(unittest.TestCase):
    def test_replica_preserves_unit_geometry_and_mirror_ratio(self) -> None:
        pdk = pdk_testing.load("sky130A")
        for ratio, fingers in ((2, 8), (3, 12), (4, 8)):
            with self.subTest(ratio=ratio):
                p = _params()
                p.tail_ratio = ratio
                p.input.fingers = fingers
                p.input.w.CopyFrom(units.um(8 * fingers))
                block = resistor_preamp(p, pdk)
                devices = {
                    d.name: d.mosfet
                    for d in block.module.netlist.devices
                    if d.HasField("mosfet")
                }
                for main, replica in (("M1", "M6"), ("M2", "M7"), ("M0", "M5")):
                    a, b = devices[main], devices[replica]
                    self.assertEqual(
                        (a.finger_width_nm, a.length_nm),
                        (b.finger_width_nm, b.length_nm),
                    )
                    self.assertEqual(
                        a.fingers * a.multiplier, ratio * b.fingers * b.multiplier
                    )
                self.assertEqual((devices["M5"].d, devices["M5"].g), ("ref", "ibias"))
                for name, gate in (("M6", "inp"), ("M7", "inn")):
                    m = devices[name]
                    self.assertEqual(
                        (m.d, m.g, m.s, m.b), ("ibias", gate, "ref", "vss")
                    )

    def test_fractional_replica_fingers_are_rejected(self) -> None:
        p = _params()
        p.tail_ratio = 3
        p.input.fingers = 8
        with self.assertRaisesRegex(ValueError, "fingers divisible"):
            resistor_preamp(p, pdk_testing.load("sky130A"))

    def test_a_zero_ratio_is_refused_by_its_require_alone(self) -> None:
        # The `require` guards the replica's `//` and the tail's `copies`, so
        # neither fails beside it.
        p = _params()
        p.tail_ratio = 0
        with self.assertRaises(ValueError) as refused:
            resistor_preamp(p, pdk_testing.load("sky130A"))
        error = str(refused.exception)
        self.assertEqual(error.count("resistor_preamp.schi:"), 1, error)
        self.assertIn("this `require` fails, where p().tail_ratio = 0", error)
        self.assertIn("divisible by positive tail_ratio", error)


if __name__ == "__main__":
    unittest.main()
