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


if __name__ == "__main__":
    unittest.main()
