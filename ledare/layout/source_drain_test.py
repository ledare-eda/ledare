# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Checks that the source and drain geometry in the PDKs' descriptors, which
netlists give MOSFETs, is what Ledare's rows draw (`SourceDrain` in
pdk.proto). check_test checks it against Magic's extraction too."""

from __future__ import annotations

import unittest

from ledare.layout.devices import mos
from ledare.layout.tech import Tech
from ledare.pdk import testing as pdk_testing


class SourceDrainTest(unittest.TestCase):
    def test_descriptors_have_the_rows_lengths(self) -> None:
        for name in ("gf180mcuD", "sky130A"):
            pdk = pdk_testing.load(name)
            geometry = pdk.descriptor.source_drain
            core = pdk.device_class("core").descriptor
            shortest = min(core.nmos.min_length_nm, core.pmos.min_length_nm)
            # Netlists give every gate length the same lengths, so rows must
            # draw them too.
            for length in (shortest, 2 * shortest, 10 * shortest):
                with self.subTest(pdk=name, length=length):
                    rows = mos.dimensions(Tech(pdk), length)
                    self.assertEqual(
                        (rows.shared, rows.end),
                        (geometry.shared_nm, geometry.end_nm),
                    )

    def test_flared_source_drain_matches_rows_and_class_qualification(self) -> None:
        for name in ("gf180mcuD", "sky130A"):
            pdk = pdk_testing.load(name)
            core = pdk.device_class("core").descriptor
            shortest = min(core.nmos.min_length_nm, core.pmos.min_length_nm)
            min_finger_width = min(
                core.nmos.min_finger_width_nm, core.pmos.min_finger_width_nm
            )
            for length in (shortest, 2 * shortest, 10 * shortest):
                with self.subTest(pdk=name, length=length):
                    rows_flared = mos.flared_dimensions(Tech(pdk), length)
                    if min_finger_width < rows_flared.width_nm:
                        self.assertTrue(
                            core.HasField("flared_source_drain"),
                            f"{name} core allows fingers narrower than "
                            f"{rows_flared.width_nm} nm and must declare "
                            "flared_source_drain",
                        )
                        flared = core.flared_source_drain
                        self.assertEqual(
                            (
                                flared.width_nm,
                                flared.neck_nm,
                                flared.end_nm,
                                flared.shared_nm,
                            ),
                            (
                                rows_flared.width_nm,
                                rows_flared.neck_nm,
                                rows_flared.end_nm,
                                rows_flared.shared_nm,
                            ),
                        )
                    else:
                        self.assertFalse(
                            core.HasField("flared_source_drain"),
                            f"{name} core needs no flaring ({min_finger_width} >= "
                            f"{rows_flared.width_nm}) and must omit "
                            "flared_source_drain",
                        )

        gf = pdk_testing.load("gf180mcuD")
        self.assertTrue(
            gf.device_class("core").descriptor.HasField("flared_source_drain")
        )
        self.assertFalse(
            gf.device_class("thick_oxide").descriptor.HasField("flared_source_drain")
        )

        sky = pdk_testing.load("sky130A")
        for device_class in sky.descriptor.device_classes:
            with self.subTest(pdk="sky130A", device_class=device_class.name):
                self.assertFalse(device_class.HasField("flared_source_drain"))


if __name__ == "__main__":
    unittest.main()
