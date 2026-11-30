# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Manhattan and 45-degree edge checks formerly held by Magic."""

from __future__ import annotations

import unittest

from third_party.drc.sky130A import fixtures_magic_x as f
from third_party.drc.sky130A.magic_test_support import MagicFixtureTest


class XTest(MagicFixtureTest):
    def test_x2(self) -> None:
        """Diff, tap, poly and LI chamfers escape corner-only PDK tests.

        Each 45-degree control distinguishes Manhattan from the less
        restrictive x.3a rule; the diffusion and tap are implanted.
        """
        for layer, purpose in ((65, 20), (65, 44), (66, 20), (67, 20)):
            with self.subTest(layer=layer):
                self.check(f.slope(layer, purpose), "x.2")
                self.check(f.slope(layer, purpose, diagonal=True), "x.2")
                self.check(f.slope(layer, purpose, rectangular=True))

    def test_x2_exemptions(self) -> None:
        """Each named drawn area suppresses only its own angle case."""
        for layer, purpose, marker in (
            (65, 20, "uhvi"),
            (65, 44, "en"),
            (66, 20, "esd"),
            (67, 20, "sc"),
        ):
            with self.subTest(marker=marker):
                self.check(f.slope(layer, purpose, diagonal=True, exemption=marker))

    def test_x2_module_via(self) -> None:
        """An areaid.mt via misses the PDK rectangle selector."""
        self.check(f.via_in_module(), "x.2", pdk_error=True)

    def test_x3a(self) -> None:
        """A sloped metal and marker fail; a 45-degree metal passes.

        The metal reproduces Magic's lost edge check. The marker shows
        the generic loop reaches an unlisted published purpose.
        """
        self.check(f.slope(68, 20), "x.3a")
        self.check(f.slope(68, 20, diagonal=True))
        self.check(f.slope(81, 4), "x.3a")
        self.check(f.slope(83, 44))


if __name__ == "__main__":
    unittest.main()
