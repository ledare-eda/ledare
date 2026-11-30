# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Published periphery checks own the active pairs on the criteria page."""

from __future__ import annotations

import unittest

from third_party.drc.sky130A import fixtures_magic_criteria as fixture
from third_party.drc.sky130A.magic_test_support import MagicFixtureTest


class MagicCriteriaTest(MagicFixtureTest):
    def test_pplus_uses_difftap8_once(self) -> None:
        """A 45 nm P+ DIFF enclosure has one difftap.8 output."""
        self.check(fixture.pplus_margin(0.045), "difftap.8")
        self.check(fixture.pplus_margin(0.180))

    def test_ppts_uhvi_exemption(self) -> None:
        """The published difftap.8 figure does not apply inside UHVI."""
        self.check(fixture.pplus_margin(0.045), "difftap.8")
        self.check(fixture.pplus_margin(0.045, uhvi=True))


if __name__ == "__main__":
    unittest.main()
