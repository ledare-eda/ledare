# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""The Magic-held photo rules on drawn PHOTO and DNWELL masks."""

from __future__ import annotations

import unittest

from third_party.drc.sky130A import fixtures_magic_photo as f
from third_party.drc.sky130A.magic_test_support import MagicFixtureTest


class PhotoTest(MagicFixtureTest):
    def test_photo2(self) -> None:
        """Both sides of the exact 3 um width, including Magic's min."""
        self.check(f.width(2.995), "photo.2")
        self.check(f.width(3.000))
        self.check(f.width(3.005), "photo.2")

    def test_photo3(self) -> None:
        """A 5 nm gap shortfall is caught; equality passes."""
        self.check(f.photo_pair(4.995), "photo.3")
        self.check(f.photo_pair(5.000))

    def test_photo4(self) -> None:
        """Foreign DNWELL is spaced; an overlapping own well is ignored."""
        self.check(f.photo_deep_well(5.295), "photo.4")
        self.check(f.photo_deep_well(5.300))
        self.check(f.photo_deep_well(6.300, overlap_own_well=True))

    def test_photo_deep_well_spacing(self) -> None:
        """Inset marks isolate the 5 um criterion from PHOTO spacing.

        Sparse deep wells also lack the independent outer N-well ring.
        """
        self.check(f.photo_well_pair(4.995), ("PDDnwSpc", "nwell.5"), pdk_error=True)
        self.check(f.photo_well_pair(5.000), "nwell.5", pdk_error=True)

    def test_photo_other_deep_well_spacing(self) -> None:
        """One marked well isolates the 5.3 um criterion.

        Sparse deep wells also lack the independent outer N-well ring.
        """
        self.check(f.photo_well_other(5.295), ("PDDnwSpc1", "nwell.5"), pdk_error=True)
        self.check(f.photo_well_other(5.300), "nwell.5", pdk_error=True)

    def test_photo_nwell_width(self) -> None:
        """Both sides of 0.840 um; sparse wells need separate contacts."""
        other = ("nwell.4", "nwell.5")
        self.check(f.photo_nwell_width(0.835), ("PDNwmCD", *other), pdk_error=True)
        self.check(f.photo_nwell_width(0.840), other)
        self.check(f.photo_nwell_width(0.845), ("PDNwmCD", *other))


if __name__ == "__main__":
    unittest.main()
