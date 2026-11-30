# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Remaining geometric criteria at the figures in the pinned SKY130 source."""

from __future__ import annotations

import unittest

from third_party.drc import report_pb2
from third_party.drc.sky130A import fixtures as f
from third_party.drc.sky130A import fixtures_criteria as criteria
from third_party.drc.sky130A import fixtures_deck_feol as feol
from third_party.drc.sky130A.magic_test_support import MagicFixtureTest


def _klayout_failures(report: report_pb2.Report) -> set[str]:
    return {
        rule.name
        for deck in report.decks
        if deck.configuration.id == "klayout_drc"
        for rule in deck.rules
        if rule.violations
    }


class CriteriaTest(MagicFixtureTest):
    def test_minfwr_core_tap_gap(self) -> None:
        """KLayout omits core TAP even below difftap.c1's 140 nm."""
        self.check(criteria.core_tap(0.135))
        self.check(criteria.core_tap(0.140))
        report = self.check(criteria.periphery_tap(0.135), pdk_error=True)
        self.assertIn(
            "difftap.1_c",
            {r.name for d in report.decks for r in d.rules if r.violations},
        )

    def test_minfwr_crossing_tap(self) -> None:
        """The PDK sizes a rectangular TAP crossing areaid.ce."""
        report = self.check(criteria.crossing_tap(0.145), pdk_error=True)
        self.assertIn(
            "difftap.1_b",
            {r.name for d in report.decks for r in d.rules if r.violations},
        )
        self.check(criteria.crossing_tap(0.150))

    def test_minfwr_l_diff_gap(self) -> None:
        """An L-shaped DIFF straddling the core marker escapes width checks."""
        rectangular = self.check(criteria.crossing_tap(0.145), pdk_error=True)
        self.assertIn(
            "difftap.1_b",
            {r.name for d in rectangular.decks for r in d.rules if r.violations},
        )
        for width in (0.135, 0.140):
            report = self.check(criteria.l_diff_crossing_core(width))
            self.assertFalse(
                {
                    rule.name
                    for deck in report.decks
                    for rule in deck.rules
                    if rule.name.startswith("difftap.1") and rule.violations
                }
            )

    def test_capm12_generator_area(self) -> None:
        """The generator's 30 by 30 um limit bounds MiM area to 900."""
        self.check(criteria.large_mim(30.005), "capm.12")
        self.check(criteria.large_mim(30.000))

    def test_npnwlu_periphery_p_tap(self) -> None:
        """The P+ TAP pair uses difftap.11's 130 nm layout figure."""
        self.check(criteria.active_near_well(0.125), "difftap.11")
        self.check(criteria.active_near_well(0.130))
        self.check(criteria.active_near_well(0.225))

    def test_npnwlu_uhvi_exemptions(self) -> None:
        """The periphery rules explicitly exempt these pairs in UHVI."""
        self.check(criteria.active_near_well(0.125), "difftap.11")
        for kind in ("n_diff", "p_diff", "p_tap"):
            with self.subTest(kind=kind):
                self.check(criteria.active_near_well(0.225, kind=kind, uhvi=True))
                self.check(criteria.active_near_well(0.230, kind=kind, uhvi=True))

    def test_npnwlu_touch(self) -> None:
        """The existing 130 nm check owns a tap touching the well."""
        self.check(criteria.active_near_well(0), "difftap.11")

    def test_minpwwid_stricter_nwell_spacing(self) -> None:
        """A 330 nm P-well channel still breaks 1.270 um nwell.2a."""
        for gap in (0.325, 0.330):
            report = self.check(feol.contacted_well_pair(gap), pdk_error=True)
            self.assertIn("nwell.2a", _klayout_failures(report))
        self.check(feol.contacted_well_pair(1.270))

    def test_minpwwid_surrounded_pwell(self) -> None:
        """The stronger PDK rule also sees an enclosed P-well pocket."""
        for width in (0.325, 0.330):
            report = self.check(criteria.pwell_hole(width), pdk_error=True)
            self.assertIn("nwell.2a", _klayout_failures(report))
        self.check(criteria.pwell_hole(1.270))

    def test_sdm3_stricter_sandwiched_tap(self) -> None:
        """A 340 nm tap between diffusions still breaks difftap.5."""
        for width in (0.335, 0.340):
            self.check(criteria.sdm3_sandwiched_tap(width), "difftap.5")
        self.check(criteria.sdm3_sandwiched_tap(0.400))

    def test_xnwesd_stricter_n_tap_enclosure(self) -> None:
        """A 40 nm N-well enclosure still breaks difftap.10."""
        for enclosure in (0.035, 0.040):
            self.check(f.well_active_distance("difftap.10", enclosure), "difftap.10")
        self.check(f.well_active_distance("difftap.10", 0.180))

    def test_xnwesd_uhvi_boundary(self) -> None:
        """Difftap.10 exempts UHVI, including its 35 nm case."""
        self.check(f.well_active_distance("difftap.10", 0.175), "difftap.10")
        self.check(criteria.uhvi_n_tap_enclosure(0.035))
        self.check(criteria.uhvi_n_tap_enclosure(0.040))

    def test_xnwpts_implant_coverage(self) -> None:
        """P+ TAP/N-well overlap breaks both applicable layout checks."""
        for overlap in (0.055, 0.060, 0.065):
            self.check(criteria.p_tap_crossing_well(overlap), ("n/psd.9", "difftap.11"))
        self.check(criteria.active_near_well(0.230))


if __name__ == "__main__":
    unittest.main()
