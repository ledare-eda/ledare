# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Check the HVI boundary rule against all configured decks and library tops."""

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
from third_party.drc.sky130A import fixtures_magic_hvi as fixture


class MagicHviTest(unittest.TestCase):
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
                "magic_takeover magic_hvi].each",
                source,
                count=1,
            )
        )
        self.resources = dataclasses.replace(original_resources, package_root=self.work)

    def test_hvi5(self) -> None:
        """One grid step below and at 0.700 um checks the strict boundary.

        A mirrored, rotated child checks direction independence; exact
        coincident edges test the published exception in drawn layers.
        """
        for index, (space, coincident, expected) in enumerate(
            ((0.695, False, True), (0.700, False, False), (0.0, True, False))
        ):
            cell: gdstk.Cell = fixture.hvi_well(space, coincident=coincident)
            gds = self.work / f"case{index}.gds"
            f.write(gds, cell, 90, True)
            try:
                report = runner.check(
                    rule_configuration("sky130A"),
                    gds,
                    "fixture",
                    self.work / f"run{index}",
                    self.resources,
                )
            except runner.ToolError as error:
                log = self.work / f"run{index}/own/klayout.log"
                self.fail(f"{error}\n{log.read_text() if log.exists() else ''}")
            actual = {
                deck.configuration.id: {
                    rule.name for rule in deck.rules if rule.violations
                }
                for deck in report.decks
            }
            self.assertEqual(actual["own"], {"hvi.5"} if expected else set(), actual)
            self.assertFalse(actual["klayout_drc"], actual)

    def test_pinned_device_library(self) -> None:
        """All device tops exercise HVI and well edge contexts in PDK cells."""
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
        for cell in tops:
            try:
                rules = runner._klayout(
                    self.resources, own, path, cell, self.work / "library" / cell
                )
            except runner.ToolError as error:
                log = self.work / "library" / cell / "klayout.log"
                self.fail(f"{error}\n{log.read_text() if log.exists() else ''}")
            errors = [
                rule.name for rule in rules if rule.name == "hvi.5" and rule.violations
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
