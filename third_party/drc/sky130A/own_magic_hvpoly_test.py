# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Check raw HVI gates beyond the model-classified rectangular gate scope."""

from __future__ import annotations

import dataclasses
import re
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

import klayout.db as kdb

from third_party.drc import runner
from third_party.drc.resources import Resources, rule_configuration
from third_party.drc.sky130A import fixtures as f
from third_party.drc.sky130A import fixtures_magic_hvpoly as fixture


class MagicHvpolyTest(unittest.TestCase):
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
                "magic_takeover magic_hvpoly].each",
                source,
                count=1,
            )
        )
        self.resources = dataclasses.replace(original, package_root=self.work)

    def check(
        self,
        index: int,
        length: float,
        *,
        irregular: bool = False,
        straddle: bool = False,
        expected: str = "",
    ) -> None:
        gds = self.work / f"case{index}.gds"
        f.write(
            gds, fixture.gate(length, irregular=irregular, straddle=straddle), 90, True
        )
        report = runner.check(
            rule_configuration("sky130A"),
            gds,
            "fixture",
            self.work / f"run{index}",
            self.resources,
        )
        actual = {
            deck.configuration.id: {rule.name for rule in deck.rules if rule.violations}
            for deck in report.decks
        }
        self.assertEqual(actual["own"], {expected} if expected else set(), actual)
        self.assertFalse(actual["klayout_drc"], actual)

    def test_boundaries(self) -> None:
        """An irregular gate reaches the raw .13 scope; a boundary crossing tests .14.

        One grid step around 0.500 um, rotated mirrored hierarchy, and
        a whole HVI gate distinguish the two rules from poly.13.
        """
        self.check(1, 0.495, irregular=True, expected="hvpoly.13")
        self.check(2, 0.500, irregular=True)
        self.check(3, 0.500, straddle=True, expected="hvpoly.14")
        self.check(4, 0.500)

    def test_pinned_device_library(self) -> None:
        """Every device top, including HV FETs, must satisfy both rules."""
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
            rules = runner._klayout(
                self.resources, own, path, cell, self.work / "library" / cell
            )
            errors = [
                rule.name
                for rule in rules
                if rule.name in {"hvpoly.13", "hvpoly.14"} and rule.violations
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
