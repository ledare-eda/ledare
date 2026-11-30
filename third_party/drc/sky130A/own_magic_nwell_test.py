# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Boundary, exemption and net cases for the four N-well rules."""

from __future__ import annotations

import unittest

from third_party.drc.sky130A import fixtures_magic_nwell as f
from third_party.drc.sky130A.magic_test_support import MagicFixtureTest


class NwellTest(MagicFixtureTest):
    def test_nwell5(self) -> None:
        """A 5 nm shortfall is caught, equality and each exemption pass."""
        self.check(f.enclosure(0.395), "nwell.5")
        self.check(f.enclosure(0.400))
        for exemption in ("uhvi", "lw", "photo"):
            with self.subTest(exemption=exemption):
                # This broad PHOTO exemption marker also breaks photo.2.
                self.check(
                    f.enclosure(0.395, exemption),
                    "photo.2" if exemption == "photo" else "",
                )

    def test_nwell6(self) -> None:
        """A detached hole and a PDK-excluded cell test both missing arms."""
        self.check(f.hole(False), "nwell.6")
        self.check(f.hole(True))
        self.check(f.hole(True, 1.025, excluded_pdk_cell=True), "nwell.6")
        self.check(f.hole(True, 1.030, excluded_pdk_cell=True))

    def test_nwell7(self) -> None:
        """Separate and joined nets cover both arms of Magic's raw check."""
        self.check(f.separate_nets(4.495), "nwell.7")
        self.check(f.separate_nets(4.500))
        self.check(f.separate_nets(4.495, join=True), "nwell.7.magic_proxy")
        self.check(f.separate_nets(4.500, join=True))

    def test_nwell8(self) -> None:
        """HVI distinguishes the HV well; strict 2 um spacing is used."""
        self.check(f.hv_spacing(1.995), "nwell.8")
        self.check(f.hv_spacing(2.000))


if __name__ == "__main__":
    unittest.main()
