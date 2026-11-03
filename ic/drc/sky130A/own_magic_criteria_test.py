"""Check the punch-through prose rows without duplicate DRC outputs."""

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

from ic.drc import runner
from ic.drc.resources import Resources, rule_configuration
from ic.drc.sky130A import fixtures as f
from ic.drc.sky130A import fixtures_magic_criteria as fixture


class MagicCriteriaTest(unittest.TestCase):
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
                "magic_takeover magic_criteria].each",
                source,
                count=1,
            )
        )
        self.resources = dataclasses.replace(original, package_root=self.work)

    def check(self, index: int, cell: gdstk.Cell, expected: str = "") -> None:
        gds = self.work / f"case{index}.gds"
        f.write(gds, cell, 90, True)
        report = runner.check(
            rule_configuration("sky130A"),
            gds,
            "fixture",
            self.work / f"run{index}",
            self.resources,
        )
        actual = {
            deck.configuration.id: {item.name for item in deck.rules if item.violations}
            for deck in report.decks
        }
        self.assertEqual(actual["own"], {expected} if expected else set(), actual)
        self.assertFalse(actual["klayout_drc"], actual)
        self.assertFalse(actual["magic_antenna"], actual)

    def test_pplus_boundary(self) -> None:
        """45/50 nm checks the P+ criterion; HVI is another device class."""
        self.check(1, fixture.pplus_margin(0.045), "criteria.PPTS")
        self.check(2, fixture.pplus_margin(0.050))
        self.check(3, fixture.pplus_margin(0.045, hvi=True))

    def test_nplus_owned_by_existing_rule(self) -> None:
        """The existing 340 nm N+ gap is stricter than the 150 nm row."""
        self.check(4, fixture.nplus_gap(0.335), "difftap.9")
        self.check(5, fixture.nplus_gap(0.340))

    def test_pinned_device_library(self) -> None:
        """All device tops check the LV P+ margin in real marker context."""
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
                if rule.name == "criteria.PPTS" and rule.violations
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
