# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Table Ig antenna regressions against all configured SKY130 decks."""

from __future__ import annotations

import unittest

from third_party.drc.sky130A import fixtures_antenna as f
from third_party.drc.sky130A.magic_test_support import MagicFixtureTest


class AntennaTest(MagicFixtureTest):
    def test_poly_sidewall(self) -> None:
        """Magic does not evaluate poly's active-plane sidewall."""
        self.check(f.poly_tail(20.385), ".poly.1")
        self.check(f.poly_tail(20.380))

    def test_licon_raw_area(self) -> None:
        """Sixteen original cuts exceed three gate areas; fifteen meet it."""
        self.check(f.licon_array(16), ".licon.1")
        self.check(f.licon_array(15))

    def test_mcon_raw_area(self) -> None:
        self.check(f.upper_cut_array("mcon", 16), ".mcon.1")
        self.check(f.upper_cut_array("mcon", 15))

    def test_upper_cut_raw_areas(self) -> None:
        for cut, breaking, meeting, rule in (
            ("via", 41, 40, ".via.1"),
            ("via2", 23, 22, ".via2.1"),
            ("via3", 23, 22, "via3.1"),
            ("via4", 2, 1, "via4.1"),
        ):
            with self.subTest(cut=cut):
                self.check(f.upper_cut_array(cut, breaking), rule)
                if cut == "via4":
                    report = self.check(f.upper_cut_array(cut, meeting), pdk_error=True)
                    guidelines = next(
                        deck
                        for deck in report.decks
                        if deck.configuration.id == "guidelines"
                    )
                    findings = {
                        rule.name for rule in guidelines.rules if rule.violations
                    }
                    self.assertEqual(findings, {"x.18_via4"})
                else:
                    self.check(f.upper_cut_array(cut, meeting))

    def test_metal1_and_substrate_short(self) -> None:
        self.check(f.conductor_tail("m1", 85.550), ".met1.1")
        self.check(f.conductor_tail("m1", 85.540))
        # The same long wire is exempt once its gate reaches a substrate tap.
        self.check(f.metal_tail(700), ".met1.1")
        self.check(f.metal_tail(700, short=True))

    def test_via4_near_limit(self) -> None:
        # A 1.05 um2 gate makes one 0.8 um via4 change EGAR by 0.61.
        self.check(f.upper_cut_array("via4", 10, gate_length=1.05), "via4.1")
        self.check(f.upper_cut_array("via4", 9, gate_length=1.05))

    def test_one_marker_for_one_gate_at_risk(self) -> None:
        report = self.check(f.metal_tail(700), ".met1.1")
        own = next(deck for deck in report.decks if deck.configuration.id == "own")
        rule = next(rule for rule in own.rules if rule.name == ".met1.1")
        self.assertEqual(len(rule.violations), 1)

    def test_two_markers_for_two_gates_on_one_net(self) -> None:
        report = self.check(f.two_gates_one_metal1_net(700), ".met1.1")
        own = next(deck for deck in report.decks if deck.configuration.id == "own")
        rule = next(rule for rule in own.rules if rule.name == ".met1.1")
        self.assertEqual(len(rule.violations), 2)

    def test_m2_joined_piece(self) -> None:
        self.check(f.m2_joined_tail(85.620), ".met2.1")
        self.check(f.m2_joined_tail(85.610))

    def test_gate_in_subcell_metal_in_top(self) -> None:
        report = self.check(f.hierarchical_m1_tail(85.550), ".met1.1")
        own = next(deck for deck in report.decks if deck.configuration.id == "own")
        rule = next(rule for rule in own.rules if rule.name == ".met1.1")
        self.assertEqual(len(rule.violations), 1)
        self.check(f.hierarchical_m1_tail(85.540))

    def test_short_reached_only_at_m2(self) -> None:
        self.check(f.tap_reached_at_m2(), ".met1.1")

    def test_short_exempts_cut_and_upper_metal(self) -> None:
        self.check(f.upper_cut_array("via", 41), ".via.1")
        self.check(f.upper_cut_array("via", 41, short=True))
        self.check(f.conductor_tail("m4", 36.905), "met4.1")
        self.check(f.shorted_upper_metal("m4", 36.905))

    def test_diode_k_on_mcon(self) -> None:
        self.check(f.upper_cut_array("mcon", 16), ".mcon.1")
        self.check(f.upper_cut_array("mcon", 16, diode=True))

    def test_diode_k_on_via(self) -> None:
        self.check(f.upper_cut_array("via", 41), ".via.1")
        self.check(f.upper_cut_array("via", 41, diode=True))

    def test_diode_k_on_metal(self) -> None:
        self.check(f.metal_tail(560), ".met1.1")
        self.check(f.metal_tail(560, diode=True))

    def test_other_conductor_sidewalls(self) -> None:
        for layer, breaking, meeting, rule in (
            ("li", 56.085, 56.075, ".li.1"),
            ("m2", 85.620, 85.610, ".met2.1"),
            ("m3", 37.305, 37.295, ".met3.1"),
            ("m4", 36.905, 36.895, "met4.1"),
            ("m5", 23.605, 23.595, "met5.1"),
        ):
            with self.subTest(layer=layer):
                self.check(f.conductor_tail(layer, breaking), rule)
                self.check(f.conductor_tail(layer, meeting))

    def test_diode_credit_and_bonus(self) -> None:
        self.check(f.conductor_tail("li", 150), ".li.1")
        self.check(f.conductor_tail("li", 150, diode=True))
        self.check(f.metal_tail(500), ".met1.1")
        self.check(f.metal_tail(500, diode=True))

    def test_capm_bottom_plate_does_not_short_gate(self) -> None:
        self.check(f.capm_decoupling_tail(75), "met4.1")
        self.check(f.capm_decoupling_tail(30))

    def test_capm_bottom_plate_does_not_credit_gate_diode(self) -> None:
        self.check(f.capm_decoupling_tail(75, bottom_diode=True), "met4.1")
        self.check(f.capm_decoupling_tail(30, bottom_diode=True))

    def test_cap2m_bottom_plate_does_not_short_gate(self) -> None:
        self.check(f.cap2m_decoupling_tail(20.6), "met5.1")
        self.check(f.cap2m_decoupling_tail(20.5))


if __name__ == "__main__":
    unittest.main()
