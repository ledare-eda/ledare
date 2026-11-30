# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Pin the PDK overlap that prevents duplicate own VPP LI outputs."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

import gdstk

from third_party.drc import runner
from third_party.drc.resources import Resources, rule_configuration
from third_party.drc.sky130A import fixtures as base
from third_party.drc.sky130A import fixtures_magic_li as f


class MagicLiTest(unittest.TestCase):
    def setUp(self) -> None:
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.directory = Path(temporary.name)
        self.resources = Resources.for_pdk("sky130A")
        self.serial = 0

    def check(self, cell: gdstk.Cell, expected_pdk: str = "") -> None:
        self.serial += 1
        gds = self.directory / f"{self.serial}.gds"
        base.write(gds, cell, 90, True)
        report = runner.check(
            rule_configuration("sky130A"),
            gds,
            "fixture",
            self.directory / f"run_{self.serial}",
            self.resources,
        )
        failures = {
            deck.configuration.id: {rule.name for rule in deck.rules if rule.violations}
            for deck in report.decks
        }
        self.assertEqual(
            failures.pop("klayout_drc"), {expected_pdk} if expected_pdk else set()
        )
        self.assertFalse(any(failures.values()), failures)

    def test_named_vpp_width(self) -> None:
        """A legal 140 nm VPP width already fails PDK li.1 in periphery.

        Inside areaid.ce, 140 nm passes and 135 nm fails PDK li.8.
        Thus no sub-140 nm VPP width is uniquely unreported.
        """
        self.check(f.width(0.140), "li.1")
        self.check(f.width(0.140, core=True))
        self.check(f.width(0.135, core=True), "li.8")

    def test_named_vpp_spacing(self) -> None:
        """A legal 140 nm VPP gap already fails PDK li.3 in periphery.

        Inside areaid.ce, 140 nm passes and 135 nm fails PDK li.7.
        Another own output would duplicate each breaking case.
        """
        self.check(f.spacing(0.140), "li.3")
        self.check(f.spacing(0.140, core=True))
        self.check(f.spacing(0.135, core=True), "li.7")


if __name__ == "__main__":
    unittest.main()
