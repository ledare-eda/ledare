# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Breaking and meeting fixtures for SKY130's configured KLayout FEOL deck."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

import gdstk

from third_party.drc import runner
from third_party.drc.resources import Resources, rule_configuration
from third_party.drc.sky130A import fixtures as base
from third_party.drc.sky130A import fixtures_deck_feol as f


class DeckFeolTest(unittest.TestCase):
    def setUp(self) -> None:
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.directory = Path(temporary.name)
        self.serial = 0

    def check(
        self,
        cell: gdstk.Cell,
        expected: str = "",
        *,
        rotation: int = 0,
        mirror: bool = False,
        own: str = "",
    ) -> None:
        self.serial += 1
        gds = self.directory / f"{self.serial}.gds"
        base.write(gds, cell, rotation, mirror)
        report = runner.check(
            rule_configuration("sky130A"),
            gds,
            "fixture",
            self.directory / str(self.serial),
            Resources.for_pdk("sky130A"),
        )
        actual = {
            deck.configuration.id: {rule.name for rule in deck.rules if rule.violations}
            for deck in report.decks
        }
        wanted = {
            "klayout_drc": {expected} if expected else set(),
            "own": {own} if own else set(),
        }
        self.assertEqual(actual, wanted)

    def test_nwell1(self) -> None:
        """A contacted neck crosses 0.840 um by one grid step; rotation preserves it."""
        self.check(f.contacted_well_width(0.835), "nwell.1", rotation=90)
        self.check(f.contacted_well_width(0.840))

    def test_nwell2a(self) -> None:
        """Facing wells, a notch, and a diagonal corner check 1.270 um."""
        self.check(f.contacted_well_pair(1.265), "nwell.2a", mirror=True)
        self.check(f.contacted_well_pair(1.270))
        self.check(f.contacted_well_notch(1.265), "nwell.2a")
        self.check(f.contacted_well_notch(1.270))
        self.check(f.contacted_well_pair(0.895, corner=True), "nwell.2a")
        self.check(f.contacted_well_pair(0.900, corner=True))
        self.check(f.contacted_well_pair(0))

    def test_difftap1(self) -> None:
        """Both DIFF and TAP necks cross 0.150 um with legal implants and taps."""
        for layer, output in (("diff", "difftap.1_a"), ("tap", "difftap.1_c")):
            with self.subTest(layer=layer):
                self.check(f.active_width(layer, 0.145), output, rotation=90)
                self.check(f.active_width(layer, 0.150))

    def test_difftap3(self) -> None:
        """DIFF/TAP pair classes and a corner use 0.270 um Euclidean spacing."""
        for first, second in (("diff", "diff"), ("tap", "tap"), ("diff", "tap")):
            with self.subTest(first=first, second=second):
                self.check(f.active_pair(0.265, first, second), "difftap.3")
                self.check(f.active_pair(0.270, first, second))
        self.check(f.active_pair(0.190, corner=True), "difftap.3")
        self.check(f.active_pair(0.195, corner=True))

    def test_poly1a(self) -> None:
        """An isolated strip crosses the 0.150 um width figure without gate context."""
        self.check(f.strip("poly", 0.145), "poly.1a", rotation=90)
        self.check(f.strip("poly", 0.150))

    def test_poly2(self) -> None:
        """Separate strips and one connected notch test the 0.210 um gap."""
        self.check(f.pair("poly", 0.205), "poly.2", rotation=90)
        self.check(f.pair("poly", 0.210))
        self.check(f.notch("poly", 0.205), "poly.2")
        self.check(f.notch("poly", 0.210))

    def test_rpm1a(self) -> None:
        """A bare RPM strip isolates its 1.270 um minimum width."""
        self.check(f.strip("rpm", 1.265), "rpm.1a", mirror=True)
        self.check(f.strip("rpm", 1.270))

    def test_rpm2(self) -> None:
        """Two broad RPM islands isolate the 0.840 um spacing boundary."""
        self.check(f.pair("rpm", 0.835), "rpm.2")
        self.check(f.pair("rpm", 0.840))

    def test_npc1(self) -> None:
        """An isolated NPC strip straddles the 0.270 um width boundary."""
        self.check(f.strip("npc", 0.265), "npc.1", rotation=90)
        self.check(f.strip("npc", 0.270))

    def test_npc2_and_3(self) -> None:
        """The reported subminimum gap is the manual's merge condition too."""
        self.check(f.pair("npc", 0.265), "npc.2")
        self.check(f.pair("npc", 0.270))
        self.check(f.notch("npc", 0.265), "npc.2")
        self.check(f.notch("npc", 0.270))
        self.check(f.pair("npc", 0))

    def test_nsd1(self) -> None:
        """Two bare NSDM masks cross the 0.380 um periphery spacing."""
        self.check(f.pair("nsdm", 0.375), "nsdm.1", rotation=90)
        self.check(f.pair("nsdm", 0.380))

    def test_nsd2(self) -> None:
        """A bare NSDM strip isolates the 0.380 um periphery width."""
        self.check(f.strip("nsdm", 0.375), "nsdm.2", mirror=True)
        self.check(f.strip("nsdm", 0.380))

    def test_psd1(self) -> None:
        """Two bare PSDM masks cross the 0.380 um periphery spacing."""
        self.check(f.pair("psdm", 0.375), "psdm.1", rotation=90)
        self.check(f.pair("psdm", 0.380))

    def test_psd2(self) -> None:
        """A bare PSDM strip isolates the 0.380 um periphery width."""
        self.check(f.strip("psdm", 0.375), "psdm.2", mirror=True)
        self.check(f.strip("psdm", 0.380))

    def test_licon1_and_3(self) -> None:
        """Both sides must equal 170 nm; short and long cuts fail."""
        self.check(f.licon_size(0.165), "licon.1")
        self.check(f.licon_size(0.175), "licon.1", rotation=90)
        self.check(f.licon_size(0.170, 0.165), "licon.1")
        self.check(f.licon_size(0.170, 0.175), "licon.1")
        self.check(f.licon_size(0.170))

    def test_licon2(self) -> None:
        """Two ordinary periphery cuts cross the 170 nm gap by one grid step."""
        self.check(f.licon_pair(0.165), "MR_licon.SP.1", rotation=90)
        self.check(f.licon_pair(0.170))

    def test_licon13(self) -> None:
        """85/90 nm spacing and 5 nm overlap select the rule's two outputs."""
        self.check(f.active_licon_npc(0.085), "licon.13", rotation=90)
        self.check(f.active_licon_npc(0.090))
        self.check(f.active_licon_npc(-0.005), "licon.13_a")

    def test_licon17(self) -> None:
        """Overlap trips only PDK licon.17; abut is owned by licon.14."""
        self.check(f.licon_poly_tap(-0.005), "licon.17")
        self.check(f.licon_poly_tap(0), own="licon.14")
        self.check(f.licon_poly_tap(0.190))

    def test_licon6(self) -> None:
        """A 5 nm tap straddle is owned by the package; touch and cover pass."""
        self.check(f.tap_straddled_by_licon(1.005), own="licon.6", rotation=90)
        self.check(f.tap_straddled_by_licon(1.000))
        self.check(f.tap_straddled_by_licon(0.995))

    def test_licon_shape_isolation(self) -> None:
        """An orthogonal plus cut has 170 nm edges yet is not a rectangle."""
        self.check(f.licon_plus(True), "licon.1_c")
        self.check(f.licon_plus(False))

    def test_nsd8(self) -> None:
        """An NSDM patch over P+ diffusion is caught; no patch passes."""
        self.check(f.opposite_implant_on_diff(True, True), "nsdm_psdm_overlap")
        self.check(f.opposite_implant_on_diff(True, False))

    def test_psd8(self) -> None:
        """A PSDM patch over N+ diffusion uses the same PDK output."""
        self.check(f.opposite_implant_on_diff(False, True), "nsdm_psdm_overlap")
        self.check(f.opposite_implant_on_diff(False, False))

    def test_x1b_feol(self) -> None:
        """Each present drawn FEOL mask reports 1 nm off grid and meets 5 nm."""
        for layer in ("poly", "rpm", "npc", "nsdm", "psdm"):
            with self.subTest(layer=layer):
                self.check(f.offgrid_mask(layer, 0.001), f"{layer}_OFFGRID")
                self.check(f.offgrid_mask(layer, 0.005))
        for layer, output in (
            ("well", "nwell_OFFGRID"),
            ("diff", "diff_OFFGRID"),
            ("tap", "tap_OFFGRID"),
            ("licon", "licon_OFFGRID"),
        ):
            with self.subTest(layer=layer):
                self.check(f.offgrid_contextual(layer, 0.001), output)
                self.check(f.offgrid_contextual(layer, 0.005))

    def test_x6_feol_notches(self) -> None:
        """Every present FEOL spacing mask checks the same-polygon notch.

        LICON cannot contain a notch without first violating its mandatory
        rectangle shape, so the seven continuous FEOL mask families here
        exercise the independent spacing operations.
        """
        for bad, good, output in (
            (f.contacted_well_notch(1.265), f.contacted_well_notch(1.270), "nwell.2a"),
            (f.active_notch(0.265), f.active_notch(0.270), "difftap.3"),
            (f.notch("poly", 0.205), f.notch("poly", 0.210), "poly.2"),
            (f.notch("rpm", 0.835), f.notch("rpm", 0.840), "rpm.2"),
            (f.notch("npc", 0.265), f.notch("npc", 0.270), "npc.2"),
            (f.notch("nsdm", 0.375), f.notch("nsdm", 0.380), "nsdm.1"),
            (f.notch("psdm", 0.375), f.notch("psdm", 0.380), "psdm.1"),
        ):
            with self.subTest(output=output):
                self.check(bad, output)
                self.check(good)


if __name__ == "__main__":
    unittest.main()
