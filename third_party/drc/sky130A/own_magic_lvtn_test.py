# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Verify LVTN drawn-marker spacing, enclosure, and well context."""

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
from third_party.drc.sky130A import fixtures_magic_lvtn as fixture


class MagicLvtnTest(unittest.TestCase):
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
                "magic_takeover magic_lvtn].each",
                source,
                count=1,
            )
        )
        self.resources = dataclasses.replace(original_resources, package_root=self.work)
        self.serial = 0

    def check(self, cell: gdstk.Cell, expected: str = "") -> None:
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
        self.assertFalse(actual["klayout_drc"], actual)

    def test_numeric_boundaries(self) -> None:
        """Each rule breaks one grid step below its published boundary.

        Passing limits, rotated child geometry and a contacted PFET keep
        the marker tests distinct from generic width and well checks.
        """
        for rule, limit in (
            ("lvtn.3a", 0.180),
            ("lvtn.3b", 0.235),
            ("lvtn.4b", 0.180),
            ("lvtn.9", 0.380),
            ("lvtn.10", 0.380),
        ):
            with self.subTest(rule=rule):
                self.check(fixture.lvtn_case(rule, limit - 0.005), rule)
                self.check(fixture.lvtn_case(rule, limit))

    def test_marker_overlap(self) -> None:
        """The no-overlap part of .9 reports coincident implant area once."""
        self.check(fixture.lvtn_case("lvtn.9", 0.380, overlap=True), "lvtn.9")

    def test_marking_exemptions(self) -> None:
        """UHVI exempts .3a/.4b, and Var_channel exempts .10.

        These are the contexts where a raw marker check would otherwise
        create a false positive on the foundry's specialized devices.
        """
        self.check(fixture.lvtn_case("lvtn.3a", 0.175, uhvi=True))
        self.check(fixture.lvtn_case("lvtn.4b", 0.175, uhvi=True))
        self.check(fixture.lvtn_case("lvtn.4b", 0.175, hvi=True))
        self.check(fixture.lvtn_case("lvtn.10", 0.375, varactor=True))

    def test_pinned_device_library(self) -> None:
        """Every pinned device top checks marker and gate interactions."""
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
        names = {"lvtn.3a", "lvtn.3b", "lvtn.4b", "lvtn.9", "lvtn.10"}
        for cell in tops:
            try:
                rules = runner._klayout(
                    self.resources, own, path, cell, self.work / "library" / cell
                )
            except runner.ToolError as error:
                log = self.work / "library" / cell / "klayout.log"
                self.fail(f"{error}\n{log.read_text() if log.exists() else ''}")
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
        code = (
            f"import sys, runpy; sys.path[:] = {sys.path!r}; "
            f"runpy.run_path({__file__!r}, run_name='__main__')"
        )
        raise SystemExit(
            subprocess.call([sys.executable, "-I", "-c", code, *sys.argv[1:]])
        )
    unittest.main()
