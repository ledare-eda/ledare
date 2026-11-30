# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""The deep N-well gap is checked in the own deck and configured PDK decks."""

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
from third_party.drc.sky130A import fixtures_magic_dnwell as fixture


class MagicDnwellTest(unittest.TestCase):
    def setUp(self) -> None:
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.work = Path(temporary.name)
        resources = Resources.for_pdk("sky130A")
        assert resources.package_root is not None
        original = resources.package_root / "sky130A/own.drc"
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
                "magic_takeover magic_dnwell].each",
                source,
                count=1,
            )
        )
        self.resources = dataclasses.replace(resources, package_root=self.work)
        self.serial = 0

    def check(
        self, cell: gdstk.Cell, expected_own: str = "", expected_pdk: str = ""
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
        self.assertEqual(
            actual["own"], {expected_own} if expected_own else set(), actual
        )
        self.assertEqual(
            actual["klayout_drc"], {expected_pdk} if expected_pdk else set(), actual
        )

    def test_pdiff_crosses_deep_well(self) -> None:
        """A crossing and coincident boundary distinguish straddle from touch.

        A mirrored, rotated child checks imported geometry; the P+ drawing
        and implant remain valid in both cases, so other decks must pass.
        """
        self.check(fixture.pdiff_boundary(0.005), "dnwell.5")
        self.check(fixture.pdiff_boundary(0.0))

    def test_vhvi_spacing_gap(self) -> None:
        """6.295 and 6.300 um exercise the PDK's extra VHVI exemption.

        The ordinary-location control belongs only to the PDK. The three
        cases prove the own section reports the missing VHVI slice once.
        """
        self.check(fixture.deep_well_pair(6.295, vhvi=True), "dnwell.3")
        self.check(fixture.deep_well_pair(6.300, vhvi=True))
        self.check(fixture.deep_well_pair(6.295, vhvi=True, uhvi=True))
        self.check(fixture.deep_well_pair(6.295, vhvi=False), expected_pdk="dnwell.2")

    def test_pinned_device_library(self) -> None:
        """Every pinned device top tests the new raw-mask rules in context.

        These foundry cells include deep wells and high-voltage devices;
        a new finding needs review before being accepted as a real error.
        """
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
            added = [
                rule.name
                for rule in rules
                if rule.name in {"dnwell.3", "dnwell.5"} and rule.violations
            ]
            if added:
                found[cell] = added
        self.assertFalse(found, found)


if __name__ == "__main__":
    if not sys.flags.isolated:
        code = f"import sys, runpy; sys.path[:] = {sys.path!r}; runpy.run_path({__file__!r}, run_name='__main__')"
        raise SystemExit(
            subprocess.call([sys.executable, "-I", "-c", code, *sys.argv[1:]])
        )
    unittest.main()
