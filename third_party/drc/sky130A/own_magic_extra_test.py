# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Check geometric predicates found in the direct Magic inventory."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

import gdstk

from third_party.drc import runner
from third_party.drc.resources import Resources, rule_configuration
from third_party.drc.sky130A import fixtures as base
from third_party.drc.sky130A import fixtures_magic_extra as fixture


class MagicExtraTest(unittest.TestCase):
    def setUp(self) -> None:
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.work = Path(temporary.name)
        self.resources = Resources.for_pdk("sky130A")
        self.own = next(
            deck.klayout_drc
            for deck in rule_configuration("sky130A").decks
            if deck.id == "own"
        )

    def check(self, name: str, cell: gdstk.Cell, expected: bool) -> None:
        gds = self.work / f"{name}_{expected}_{len(list(self.work.glob('*.gds')))}.gds"
        base.write(gds, cell)
        rules = runner._klayout(
            self.resources, self.own, gds, "fixture", self.work / gds.stem
        )
        actual = any(item.name == name and item.violations for item in rules)
        self.assertEqual(bool(actual), expected)

    def test_magic_only_intervals(self) -> None:
        """Exercise each Magic side of a weaker configured predicate.

        Meeting and just violating distances isolate the 5 nm interval
        above a PDK or own rule, including the four LV/MV directions.
        """
        self.check("licon.2.magic_proxy", fixture.core_cuts(0.165), True)
        self.check("licon.2.magic_proxy", fixture.core_cuts(0.170), False)
        for p_type in (False, True):
            self.check(
                "difftap.22_23.magic_proxy", fixture.lv_mv(0.355, p_type=p_type), True
            )
            self.check(
                "difftap.22_23.magic_proxy", fixture.lv_mv(0.360, p_type=p_type), False
            )
        self.check("hvntm.3.magic_proxy", fixture.hv_diode(1.065), True)
        self.check("hvntm.3.magic_proxy", fixture.hv_diode(1.070), False)

    def test_low_voltage_diffusion_in_hv_well(self) -> None:
        """Only an unmarked P+ diffusion in the same marked well fails."""
        self.check(
            "difftap.21.magic_proxy", fixture.lv_in_hv_well(lv_inside=True), True
        )
        self.check(
            "difftap.21.magic_proxy", fixture.lv_in_hv_well(lv_inside=False), False
        )


if __name__ == "__main__":
    unittest.main()
