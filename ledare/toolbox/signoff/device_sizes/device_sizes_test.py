# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests what the device sizes' fixtures change by hand
(device_sizes_fixtures.py): the sizes that each PDK's classes' constructors
refuse, a gf180mcuD resistor a grid step shorter than its generator's least
length and a diode of each class a grid step narrower than its least, so
that the check's tests, which hold the circuits so changed to the PDK's
answer, test what the schematic API can't build. The check's own tests are
Rust's, on the fixtures (device_sizes_fixtures_test.rs), and the program's
reports of them are the golden test's."""

from __future__ import annotations

import unittest

from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing


class ConstructorTest(unittest.TestCase):
    def test_a_gf180mcud_resistor_below_its_generators_least_length(self) -> None:
        pdk = pdk_testing.load("gf180mcuD")
        for name in ("poly_p", "poly_high"):
            with self.subTest(device_class=name):
                resistors = pdk.resistor_class(name)
                resistors.resistor(l=1_000)
                with self.assertRaises(pdk_lib.PdkError):
                    resistors.resistor(l=995)

    def test_each_pdks_diode_below_its_least_width(self) -> None:
        for name in ("gf180mcuD", "sky130A"):
            pdk = pdk_testing.load(name)
            for c in pdk.descriptor.diode_classes:
                with self.subTest(pdk=name, device_class=c.name):
                    diodes = pdk.diode_class(c.name)
                    diodes.diode(w=c.min_width_nm, l=c.min_length_nm)
                    with self.assertRaises(pdk_lib.PdkError):
                        diodes.diode(w=c.min_width_nm - 5, l=c.min_length_nm)


if __name__ == "__main__":
    unittest.main()
