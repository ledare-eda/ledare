# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Boundary and exemption cases for Magic-held difftap geometry."""

from __future__ import annotations

import unittest

from third_party.drc.sky130A import fixtures as base
from third_party.drc.sky130A import fixtures_magic_difftap as f
from third_party.drc.sky130A.magic_test_support import MagicFixtureTest


class DifftapTest(MagicFixtureTest):
    def test_poly_length_proxy(self) -> None:
        """Magic's 0.150 um gate length proxy is held by PDK poly.1a.

        One 5 nm step below the figure fails; equality passes. The
        width stays 0.420 um, so the channel-width arm stays quiet.
        """
        report = self.check(
            base.fet_model_bin(0.145, width=0.420, kind="nfet"), pdk_error=True
        )
        klayout = next(
            deck for deck in report.decks if deck.configuration.id == "klayout_drc"
        )
        self.assertIn(
            "poly.1a", {rule.name for rule in klayout.rules if rule.violations}
        )
        self.check(base.fet_model_bin(0.150, width=0.420, kind="nfet"))

    def test_channel_width(self) -> None:
        """Width, not gate length, uses each area's 5 nm boundary."""
        self.check(f.channel(0.415), "difftap.2")
        self.check(f.channel(0.420))
        self.check(f.channel(0.355, core=True), "difftap.2b")
        self.check(f.channel(0.360, core=True))

    def test_butt_width(self) -> None:
        """Both well dopings and one/two neighbours hit distinct limits.

        The second P-diff touches this fixture's N-well edge, so its
        independent enclosure and P+ tap criteria also report.
        """
        self.check(f.butt(0.285), ("difftap.4", "licon.5b"), pdk_error=True)
        self.check(f.butt(0.290))
        self.check(f.butt(0.395, second=True), "difftap.5", pdk_error=True)
        self.check(f.butt(0.400, second=True), pdk_error=True)
        self.check(
            f.butt(0.285, well=True),
            ("difftap.4", "licon.5b"),
            pdk_error=True,
        )
        self.check(f.butt(0.290, well=True))
        self.check(
            f.butt(0.395, second=True, well=True),
            ("difftap.5", "difftap.8"),
            pdk_error=True,
        )
        self.check(
            f.butt(0.400, second=True, well=True),
            "difftap.8",
            pdk_error=True,
        )

    def test_butt_overhang(self) -> None:
        """Either side's overhang fails; an aligned N+/P+ butt passes.

        The zero-overhang check is stronger than difftap.7's 130 nm
        spacing on the same two edges, so it emits only difftap.6.
        The implant outputs independently report the close masks.
        """
        self.check(f.butt(offset=0.005), ("difftap.6", "n/psd.5b", "n/psd.7"))
        self.check(f.butt(offset=0.125), ("difftap.6", "n/psd.5b", "n/psd.7"))
        self.check(f.butt(offset=-0.005), ("difftap.6", "n/psd.5a", "n/psd.7"))
        self.check(f.butt())

    def test_p_diff_enclosure(self) -> None:
        """Intersecting P+ DIFF needs 180 nm; UHVI exempts it.

        KLayout independently flags the UHVI/N-well relationship.
        """
        self.check(f.p_diff_margin(0.175), "difftap.8")
        self.check(f.p_diff_margin(0.180))
        self.check(f.p_diff_margin(0.175, uhvi=True), pdk_error=True)

    def test_core_error_splits(self) -> None:
        """Core figures are met by equal or stronger drawn checks.

        The two-sided tap, P+ enclosure, N+ tap enclosure and N+
        separation reproduce c5, c8/c12, c10 and c13/c14. Their
        periphery outputs are the sole own markers for those splits.
        """
        self.check(f.in_core(f.butt(0.375, second=True)), "difftap.5", pdk_error=True)
        self.check(f.in_core(f.p_diff_margin(0.145)), "difftap.8")
        self.check(
            f.in_core(base.well_active_distance("difftap.10", 0.145)),
            "difftap.10",
        )
        self.check(
            f.in_core(base.well_active_distance("difftap.9", 0.315)),
            "difftap.9",
        )

    def test_core_n_diff_well_boundary(self) -> None:
        """A touching or crossing N+ DIFF must fail c13/c14 coverage."""
        self.check(
            f.in_core(base.well_active_distance("difftap.9", 0)),
            "difftap.9",
        )
        self.check(
            f.in_core(base.well_active_distance("difftap.9", -0.005)),
            "difftap.9",
        )

    def test_core_hdiff_width(self) -> None:
        """KLayout owns widths below 140 nm; own owns 140–150 nm."""
        self.check(f.narrow_core_hdiff(0.145), "difftap.c11")
        self.check(f.narrow_core_hdiff(0.150), "hvdifftap.14")
        report = self.check(f.narrow_core_hdiff(0.135), pdk_error=True)
        pdk = next(
            deck for deck in report.decks if deck.configuration.id == "klayout_drc"
        )
        self.assertIn("difftap.2", {rule.name for rule in pdk.rules if rule.violations})


if __name__ == "__main__":
    unittest.main()
