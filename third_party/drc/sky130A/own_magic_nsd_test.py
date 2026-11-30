# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Confirm nsd.9 is already held by the own n/psd.9 output."""

from __future__ import annotations

import unittest

from third_party.drc.sky130A import fixtures_magic_nsd as f
from third_party.drc.sky130A.magic_test_support import MagicFixtureTest


class NsdTest(MagicFixtureTest):
    def test_nsd9(self) -> None:
        """Both N+ active masks fail without NSDM and pass with it.

        These are the two former Magic cases. The preexisting drawn
        n/psd.9 output already owns them, so a new output would repeat
        the same violation.
        """
        for active in ("diff", "tap"):
            with self.subTest(active=active):
                self.check(f.n_active(active, False), "n/psd.9")
                self.check(f.n_active(active, True))


if __name__ == "__main__":
    unittest.main()
