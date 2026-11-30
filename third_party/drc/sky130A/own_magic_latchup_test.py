# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Check the three Magic-retirement latch-up predicates."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

from third_party.drc import runner
from third_party.drc.resources import Resources, rule_configuration
from third_party.drc.sky130A import fixtures as base
from third_party.drc.sky130A import fixtures_magic_latchup as fixture


class MagicLatchupTest(unittest.TestCase):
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

    def check(
        self, rule: str, gap: float, *, contact: bool = True, length: float = 1
    ) -> bool:
        cell = fixture.case(rule, gap, contact=contact, length=length)
        gds = self.work / f"{rule}_{gap}_{contact}_{length}.gds"
        base.write(gds, cell)
        rules = runner._klayout(
            self.resources, self.own, gds, "fixture", self.work / gds.stem
        )
        return any(item.name == rule and item.violations for item in rules)

    def test_distances_and_contact(self) -> None:
        """All three Magic cases fail when the far DIFF edge is 15.005 um away.

        A far edge at 14.995 um passes. The near edge is one micron
        closer; no-contact and deep-well scope are tested separately.
        """
        for rule in ("LU.2", "LU.2.1", "LU.3"):
            with self.subTest(rule=rule):
                self.assertTrue(self.check(rule, 14.005))
                self.assertTrue(self.check(rule, 13.995, contact=False))
                self.assertFalse(self.check(rule, 13.995))

    def test_entire_diffusion_needs_reach(self) -> None:
        """A tap near one end cannot excuse a far end of the same DIFF.

        This catches the polygon-level interaction shortcut: Magic's
        reach test subtracts the grown tap region from diffusion area.
        """
        for rule in ("LU.2", "LU.2.1", "LU.3"):
            with self.subTest(rule=rule):
                self.assertTrue(self.check(rule, 5.000, length=21.000))

    def test_opposite_dopant_is_outside_rule(self) -> None:
        """A well alone does not turn P-diff into N-diff or vice versa."""
        for rule in ("LU.2", "LU.2.1", "LU.3"):
            with self.subTest(rule=rule):
                gds = self.work / f"opposite_{rule}.gds"
                base.write(gds, fixture.opposite_dopant(rule))
                rules = runner._klayout(
                    self.resources, self.own, gds, "opposite_dopant", self.work / rule
                )
                self.assertFalse(
                    any(item.name == rule and item.violations for item in rules)
                )

    def test_butted_contact_still_counts(self) -> None:
        """An implant touching the tap boundary cannot erase its contact."""
        gds = self.work / "butted.gds"
        base.write(gds, base.butt_implants(False))
        rules = runner._klayout(
            self.resources, self.own, gds, "butt_implants", self.work / "butted"
        )
        self.assertFalse(any(item.name == "LU.2" and item.violations for item in rules))

    def test_tap_minimum_area(self) -> None:
        """Both Magic 0.07011 um2 tap classes fail below the boundary.

        An 0.265 um square exceeds the figure. The butted versions
        prove an opposite implant at the boundary cannot erase a tap.
        """
        for n_type, name in ((True, "nsd.10b"), (False, "psd.10b")):
            for butted in (False, True):
                for side, expected in ((0.260, True), (0.265, False)):
                    with self.subTest(name=name, side=side, butted=butted):
                        gds = self.work / f"{name}_{side}_{butted}.gds"
                        cell = (
                            fixture.tap_area_butted(side, n_type=n_type)
                            if butted
                            else fixture.tap_area(side, n_type=n_type)
                        )
                        base.write(gds, cell)
                        rules = runner._klayout(
                            self.resources,
                            self.own,
                            gds,
                            cell.name,
                            self.work / gds.stem,
                        )
                        actual = any(
                            item.name == name and item.violations for item in rules
                        )
                        self.assertEqual(bool(actual), expected)


if __name__ == "__main__":
    unittest.main()
