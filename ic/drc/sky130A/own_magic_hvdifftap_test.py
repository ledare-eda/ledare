"""Verify HV active mask rules and the configured PDK decks together."""

from __future__ import annotations

import dataclasses
import re
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

import klayout.db as kdb

from ic.drc import runner
from ic.drc.resources import Resources, rule_configuration
from ic.drc.sky130A import fixtures as f
from ic.drc.sky130A import fixtures_magic_hvdifftap as fixture


class MagicHvdifftapTest(unittest.TestCase):
    def setUp(self) -> None:
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.work = Path(temporary.name)
        original = Resources.for_pdk("sky130A")
        assert original.package_root is not None
        own = original.package_root / "sky130A/own.drc"
        alternate = self.work / "sky130A"
        alternate.mkdir()
        (alternate / "sections").symlink_to(
            own.parent / "sections", target_is_directory=True
        )
        source = own.read_text()
        assert "magic_takeover" in source
        (alternate / "own.drc").write_text(
            re.sub(
                r"magic_takeover[^]]*]\.each",
                "magic_takeover magic_dnwell magic_hvi magic_varac magic_hvtp magic_lvtn magic_hvpoly magic_hvdifftap].each",
                source,
                count=1,
            )
        )
        self.resources = dataclasses.replace(original, package_root=self.work)
        self.serial = 0

    def check(
        self, rule: str, value: float, expected: str = "", **kwargs: bool
    ) -> None:
        self.serial += 1
        gds = self.work / f"case{self.serial}.gds"
        f.write(gds, fixture.case(rule, value, **kwargs), 90, True)
        report = runner.check(
            rule_configuration("sky130A"),
            gds,
            "fixture",
            self.work / f"run{self.serial}",
            self.resources,
        )
        actual = {
            deck.configuration.id: {item.name for item in deck.rules if item.violations}
            for deck in report.decks
        }
        self.assertEqual(actual["own"], {expected} if expected else set(), actual)
        self.assertFalse(actual["klayout_drc"], actual)
        self.assertFalse(actual["magic_antenna"], actual)

    def test_boundaries(self) -> None:
        """The selected raw DIFF, TAP and HVI boundaries cover each numeric predicate.

        Every breaking geometry is one 5 nm grid step below its value;
        each companion meets it after a mirrored quarter-turn child transform.
        """
        for rule, limit in (
            ("hvdifftap.14", 0.290),
            ("hvdifftap.15a", 0.300),
            ("hvdifftap.15b", 0.370),
            ("hvdifftap.16", 0.700),
            ("hvdifftap.17", 0.330),
            ("hvdifftap.18", 0.430),
            ("hvdifftap.19", 0.330),
            ("hvdifftap.20", 0.430),
            ("hvdifftap.22", 0.180),
            ("hvdifftap.23", 0.180),
        ):
            with self.subTest(rule=rule):
                self.check(rule, limit - 0.005, rule)
                self.check(rule, limit)

    def test_straddle(self) -> None:
        """Crossing HVI reports .21; coincidence belongs to .22 alone."""
        self.check("hvdifftap.21", -0.005, "hvdifftap.21")
        self.check("hvdifftap.21", 0, "hvdifftap.22")
        self.check("hvdifftap.21", 0.180)

    def test_word_exemptions(self) -> None:
        """UHVI and PWELL resistor suppress their cases; areaid.hl marks HV well."""
        self.check("hvdifftap.22", 0.175, uhvi=True)
        self.check("hvdifftap.20", 0.425, pwell_res=True)
        self.check("hvdifftap.17", 0.325, "hvdifftap.17", hl=True)

    def test_resistor_uses_pdk_minimum(self) -> None:
        """A 0.145 um HV P-diff resistor is owned by KLayout's 0.150 um rule."""
        gds = self.work / "resistor.gds"
        f.write(gds, fixture.case("hvdifftap.14a", 0.145), 90, True)
        report = runner.check(
            rule_configuration("sky130A"),
            gds,
            "fixture",
            self.work / "resistor",
            self.resources,
        )
        actual = {
            deck.configuration.id: {item.name for item in deck.rules if item.violations}
            for deck in report.decks
        }
        self.assertEqual(actual["klayout_drc"], {"difftap.1_a"}, actual)
        self.assertFalse(actual["own"], actual)
        self.assertFalse(actual["magic_antenna"], actual)

    def test_nwell_gap_owned_by_hvi(self) -> None:
        """The .24 geometry first violates the stronger drawn HVI/N-well gap."""
        gds = self.work / "nwell_gap.gds"
        f.write(gds, fixture.case("hvdifftap.24", 0.425), 90, True)
        report = runner.check(
            rule_configuration("sky130A"),
            gds,
            "fixture",
            self.work / "nwell_gap",
            self.resources,
        )
        actual = {
            deck.configuration.id: {item.name for item in deck.rules if item.violations}
            for deck in report.decks
        }
        self.assertEqual(actual["own"], {"hvi.5"}, actual)
        self.assertFalse(actual["klayout_drc"], actual)
        self.assertFalse(actual["magic_antenna"], actual)

    def test_pinned_device_library(self) -> None:
        """All pinned device tops exercise HVI and active-marker context."""
        path = (
            self.resources.pdk_root
            / "sky130A/libs.ref/sky130_fd_pr/gds/sky130_fd_pr.gds"
        )
        layout = kdb.Layout()
        layout.read(str(path))
        tops = sorted(cell.name for cell in layout.top_cells())
        self.assertEqual(len(tops), 266)
        own = next(
            deck.klayout_drc
            for deck in rule_configuration("sky130A").decks
            if deck.id == "own"
        )
        names = {
            f"hvdifftap.{suffix}"
            for suffix in (
                "14",
                "15a",
                "15b",
                "16",
                "17",
                "18",
                "19",
                "20",
                "21",
                "22",
                "23",
            )
        }
        found: dict[str, list[str]] = {}
        for cell in tops:
            rules = runner._klayout(
                self.resources, own, path, cell, self.work / "library" / cell
            )
            errors = [
                f"{rule.name}: {place.value}"
                for rule in rules
                if rule.name in names
                for violation in rule.violations
                for place in violation.places
            ]
            if errors:
                found[cell] = errors
        self.assertFalse(found, found)


if __name__ == "__main__":
    if not sys.flags.isolated:
        code = f"import sys, runpy; sys.path[:] = {sys.path!r}; runpy.run_path({__file__!r}, run_name='__main__')"
        raise SystemExit(
            subprocess.call([sys.executable, "-I", "-c", code, *sys.argv[1:]])
        )
    unittest.main()
