"""Check drawn EDID geometry for drain-extended N-FET rules."""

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
from ic.drc.sky130A import fixtures_magic_denmos as fixture


class MagicDenmosTest(unittest.TestCase):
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
                "magic_takeover magic_denmos].each",
                source,
                count=1,
            )
        )
        self.resources = dataclasses.replace(original, package_root=self.work)
        self.serial = 0

    def check(
        self, rule: str, value: float, expected: str = "", *, irregular: bool = False
    ) -> None:
        self.serial += 1
        gds = self.work / f"case{self.serial}.gds"
        f.write(
            gds,
            fixture.jogged_width(value) if irregular else fixture.device(rule, value),
            90,
            True,
        )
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
        """The marked device varies each dimension by one 5 nm grid step.

        A rotated mirrored child tests both orientations; all other
        device dimensions remain nominal so the intended rule is alone.
        """
        for rule, limit in (
            ("denmos.1", 1.055),
            ("denmos.2", 0.280),
            ("denmos.4", 0.170),
            ("denmos.7", 5.000),
        ):
            with self.subTest(rule=rule):
                self.check(rule, limit - 0.005, rule)
                self.check(rule, limit)

    def test_magic_source_drain_proxy(self) -> None:
        """The published minimum and Magic's combined 2.510 um figure are distinct.

        The lower interval is already reported by denmos.6; the first
        5 nm step above it is Magic's extra case, and equality passes.
        """
        self.check("denmos.6", 1.580, "denmos.6")
        self.check("denmos.6", 1.585, "denmos.6.magic_proxy")
        self.check("denmos.6.magic_proxy", 2.505, "denmos.6.magic_proxy")
        self.check("denmos.6.magic_proxy", 2.510)

    def test_pinned_device_library(self) -> None:
        """All 266 device tops, including RF HV cells, remain clean."""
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
                if rule.name.startswith("denmos.") and rule.violations
            ]
            if errors:
                found[cell] = errors
        self.assertFalse(found, found)

    def test_jogged_channel_width(self) -> None:
        """A jog with a 4.995 um channel fails though its overall bbox exceeds 5 um."""
        self.check("denmos.7", 4.995, "denmos.7", irregular=True)
        self.check("denmos.7", 5.000, irregular=True)

    def test_edid_context(self) -> None:
        """A short ordinary gate without areaid.en is not a DE-MOS gate."""
        gds = self.work / "no_edid.gds"
        f.write(gds, fixture.device("denmos.1", 1.050, marker=False), 90, True)
        report = runner.check(
            rule_configuration("sky130A"),
            gds,
            "fixture",
            self.work / "no_edid",
            self.resources,
        )
        actual = {
            deck.configuration.id: {item.name for item in deck.rules if item.violations}
            for deck in report.decks
        }
        self.assertFalse(actual["own"], actual)
        self.assertFalse(actual["klayout_drc"], actual)
        self.assertFalse(actual["magic_antenna"], actual)


if __name__ == "__main__":
    if not sys.flags.isolated:
        code = f"import sys, runpy; sys.path[:] = {sys.path!r}; runpy.run_path({__file__!r}, run_name='__main__')"
        raise SystemExit(
            subprocess.call([sys.executable, "-I", "-c", code, *sys.argv[1:]])
        )
    unittest.main()
