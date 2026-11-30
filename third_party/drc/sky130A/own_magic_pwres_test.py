# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Check the drawn P-well resistor guard ring and strap."""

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
from third_party.drc.sky130A import fixtures_magic_pwres as fixture


class MagicPwresTest(unittest.TestCase):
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
                "magic_takeover magic_pwres].each",
                source,
                count=1,
            )
        )
        self.resources = dataclasses.replace(original, package_root=self.work)
        self.serial = 0

    def check(self, cell: gdstk.Cell, expected: str | tuple[str, ...] = "") -> None:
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
            deck.configuration.id: {item.name for item in deck.rules if item.violations}
            for deck in report.decks
        }
        wanted = {expected} if isinstance(expected, str) else set(expected)
        wanted.discard("")
        self.assertEqual(actual["own"], wanted, actual)
        self.assertFalse(actual["klayout_drc"], actual)

    def test_ring_and_strap(self) -> None:
        """Closed rings pass; broken well, tap or M1 rings and absent MCON report once.

        The transformed child also checks corner closure. Removing PWRES
        proves the surrounding guard shape is selected by its identifier.
        """
        self.check(fixture.case())
        self.check(
            fixture.case(break_nwell=True, break_tap=True, break_m1=True), "pwres.9"
        )
        # TAP and M1 stay closed. The exposed N+ tap also correctly
        # triggers the implant and well-enclosure outputs.
        self.check(
            fixture.case(break_nwell=True),
            ("pwres.9", "n/psd.9", "difftap.10"),
        )
        self.check(fixture.case(break_tap=True), "pwres.9")
        self.check(fixture.case(break_m1=True), "pwres.9")
        self.check(fixture.case(no_mcon=True), "pwres.9")
        self.check(fixture.case(break_m1=True, no_marker=True))

    def test_pinned_device_library(self) -> None:
        """All 266 tops check marker selection; the archive has no PWRES device."""
        path = (
            self.resources.pdk_root
            / "sky130A/libs.ref/sky130_fd_pr/gds/sky130_fd_pr.gds"
        )
        layout = kdb.Layout()
        layout.read(str(path))
        tops = sorted(cell.name for cell in layout.top_cells())
        self.assertEqual(len(tops), 266)
        pwres_layer = layout.find_layer(64, 13)
        self.assertIsNone(pwres_layer)
        own = next(
            deck.klayout_drc
            for deck in rule_configuration("sky130A").decks
            if deck.id == "own"
        )
        found: dict[str, list[str]] = {}
        for cell in tops:
            rules = runner._klayout(
                self.resources, own, path, cell, self.work / "library" / cell
            )
            errors = [
                rule.name
                for rule in rules
                if rule.name == "pwres.9" and rule.violations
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
