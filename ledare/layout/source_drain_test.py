# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Checks that the source and drain geometry in the PDKs' descriptors, which
netlists give MOSFETs, is what Ledare's rows draw (`SourceDrain` in
pdk.proto). check_test checks it against Magic's extraction too."""

from __future__ import annotations

import unittest

from ledare.layout.devices import mos
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import pdk_pb2
from ledare.pdk import testing as pdk_testing


class SourceDrainTest(unittest.TestCase):
    def test_descriptors_have_the_rows_lengths(self) -> None:
        for name in ("gf180mcuD", "sky130A"):
            pdk = pdk_testing.load(name)
            geometry = pdk.descriptor.source_drain
            tech = Tech(pdk)
            self.assertTrue(pdk.descriptor.layout.mos_classes, name)
            for entry in pdk.descriptor.layout.mos_classes:
                device_class = pdk.device_class(entry.device_class).descriptor
                view = tech.of_class(entry.device_class)
                shortest = min(
                    device_class.nmos.min_length_nm,
                    device_class.pmos.min_length_nm,
                )
                # Netlists give every gate length the same lengths, so rows must
                # draw them too.
                for length in (shortest, 2 * shortest, 10 * shortest):
                    with self.subTest(
                        pdk=name, device_class=entry.device_class, length=length
                    ):
                        rows = mos.dimensions(view, length)
                        self.assertEqual(
                            (rows.shared, rows.end),
                            (geometry.shared_nm, geometry.end_nm),
                        )

    def test_marked_class_view_keeps_contacted_source_drain_lengths(self) -> None:
        """Under a Dualgate 6 V view, contacted regions still match
        `Pdk.source_drain` (`mos.dimensions` computes them from contact rules)."""
        descriptor = pdk_pb2.Pdk()
        descriptor.CopyFrom(pdk_testing.load("gf180mcuD").descriptor)
        layer = descriptor.layout.layers.add()
        layer.name = "dualgate"
        layer.gds.layer = 55
        layer.gds.datatype = 0
        layer.min_width_nm = 700
        layer.min_space_nm = 440
        marker = descriptor.layout.mos_markers.add()
        marker.layer = "dualgate"
        marker.diffusion_enclosure_nm = 240
        marker.poly_enclosure_nm = 400
        for target in ("diff", "tap", "poly", "nwell"):
            out = marker.outside.add()
            out.layer = target
            out.space_nm = 240
        for name, width, space in (
            ("diff", 300, 360),
            ("tap", 300, 360),
            ("poly", 200, 0),
            ("nwell", 0, 1700),
        ):
            ml = marker.layers.add()
            ml.name = name
            ml.min_width_nm = width
            ml.min_space_nm = space
        for a, b, space, enc in (
            ("poly", "diff", 300, None),
            ("poly", "tap", 300, None),
            ("tap", "diff", 360, None),
            ("diff", "tap", 360, None),
            ("nwell", "diff", 600, 600),
            ("nwell", "tap", 160, 160),
        ):
            r = marker.rules.add()
            r.layer = a
            r.other = b
            r.space_nm = space
            if enc is not None:
                r.enclosure_nm = enc
        marker.uncontacted_nm = 400
        marker.own_wells = True
        entry = descriptor.layout.mos_classes.add()
        entry.device_class = "thick_oxide"
        entry.markers.append("dualgate")

        pdk = pdk_lib.Pdk(descriptor)
        view = Tech(pdk).of_class("thick_oxide")
        thick = pdk.device_class("thick_oxide").descriptor
        shortest = min(thick.nmos.min_length_nm, thick.pmos.min_length_nm)
        geometry = descriptor.source_drain
        for length in (shortest, 2 * shortest, 10 * shortest):
            rows = mos.dimensions(view, length)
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
