# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Verify varactor mask rules and the PDK's generic tap spacing ownership."""

from __future__ import annotations

import dataclasses
import re
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

import gdstk
import klayout.db as kdb

from third_party.drc import runner
from third_party.drc.resources import Resources, rule_configuration
from third_party.drc.sky130A import fixtures as f
from third_party.drc.sky130A import fixtures_magic_varac as fixture


class MagicVaracTest(unittest.TestCase):
    def setUp(self) -> None:
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.work = Path(temporary.name)
        original_resources = Resources.for_pdk("sky130A")
        assert original_resources.package_root is not None
        original = original_resources.package_root / "sky130A/own.drc"
        alternate = self.work / "sky130A"
        alternate.mkdir()
        (alternate / "sections").symlink_to(
            original.parent / "sections", target_is_directory=True
        )
        source = original.read_text()
        assert "magic_takeover" in source
        (alternate / "own.drc").write_text(
            re.sub(
                r"magic_takeover[^]]*]\.each",
                "magic_takeover magic_varac].each",
                source,
                count=1,
            )
        )
        self.resources = dataclasses.replace(original_resources, package_root=self.work)
        self.serial = 0

    def check(
        self, cell: gdstk.Cell, expected: str = "", expected_pdk: str = ""
    ) -> None:
        self.serial += 1
        gds = self.work / f"case{self.serial}.gds"
        f.write(gds, cell, 90, True)
        try:
            report = runner.check(
                rule_configuration("sky130A"),
                gds,
                "fixture",
                self.work / f"run{self.serial}",
                self.resources,
            )
        except runner.ToolError as error:
            log = self.work / f"run{self.serial}/own/klayout.log"
            self.fail(f"{error}\n{log.read_text() if log.exists() else ''}")
        actual = {
            deck.configuration.id: {rule.name for rule in deck.rules if rule.violations}
            for deck in report.decks
        }
        self.assertEqual(actual["own"], {expected} if expected else set(), actual)
        self.assertEqual(
            actual["klayout_drc"], {expected_pdk} if expected_pdk else set(), actual
        )

    def test_numeric_boundaries(self) -> None:
        """Each figure and one 5 nm step below it isolates a mask relation.

        The rotated, mirrored child keeps the TAP, NSDM, N-well and POLY
        context. Gate length, width, marker, licon and enclosure each vary
        alone, so a wrong derived-device proxy would be visible.
        """
        for rule, limit in (
            ("varac.1", 0.180),
            ("varac.2", 1.000),
            ("varac.3", 0.180),
            ("varac.4", 0.250),
            ("varac.5", 0.150),
        ):
            with self.subTest(rule=rule):
                self.check(fixture.varactor(rule, limit - 0.005), rule)
                self.check(fixture.varactor(rule, limit))

    def test_hvt_and_pdiff(self) -> None:
        """HVT varactors exercise Magic's omission; P+ DIFF tests the Boolean rule.

        The clean HVT control and P+ neighbor differ only in the drawn
        P+ mask, which identifies the N-well-wide exclusion precisely.
        """
        self.check(fixture.varactor("", hvt=True))
        self.check(fixture.varactor("varac.5", 0.145, hvt=True), "varac.5")
        self.check(fixture.varactor("varac.7"), "varac.7")
        self.check(fixture.varactor("varac.7", hvt=True), "varac.7")

    def test_varactor_tap_spacing_is_pdk_owned(self) -> None:
        """The generic PDK tap spacing catches 265 nm; 270 nm passes.

        This proves varac.6 needs no duplicate own output even when the
        varactor is reconstructed directly from POLY/TAP/NWELL masks.
        """
        self.check(fixture.varactor("varac.6", 0.265), expected_pdk="difftap.3")
        self.check(fixture.varactor("varac.6", 0.270))

    def test_pinned_device_library(self) -> None:
        """All foundry device tops include the published varactor variants."""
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
        found: dict[str, list[str]] = {}
        names = {"varac.1", "varac.2", "varac.3", "varac.4", "varac.5", "varac.7"}
        for cell in tops:
            try:
                rules = runner._klayout(
                    self.resources, own, path, cell, self.work / "library" / cell
                )
            except runner.ToolError as error:
                log = self.work / "library" / cell / "klayout.log"
                self.fail(f"{error}\n{log.read_text() if log.exists() else ''}")
            errors = [
                rule.name for rule in rules if rule.name in names and rule.violations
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
