"""Check drawn EDID geometry for drain-extended P-FET rules."""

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
from ic.drc.sky130A import fixtures_magic_depmos as fixture


class MagicDepmosTest(unittest.TestCase):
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
                "magic_takeover magic_depmos].each",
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
        """One 5 nm step around each dimension tests the EDID P-FET class.

        A mirrored quarter-turn child verifies orientation while the
        N-well hole, DNWELL and contacted drain stay nominal.
        """
        for rule, limit in (
            ("depmos.1", 1.050),
            ("depmos.2", 0.280),
            ("depmos.4", 0.170),
            ("depmos.7", 5.000),
        ):
            with self.subTest(rule=rule):
                self.check(rule, limit - 0.005, rule)
                self.check(rule, limit)

    def test_magic_source_drain_proxy(self) -> None:
        """The 1.190 um minimum and Magic's combined 2.110 um are separate.

        One 5 nm step on either side of their boundary tests that
        each violation is owned by exactly one output.
        """
        self.check("depmos.6", 1.185, "depmos.6")
        self.check("depmos.6", 1.190, "depmos.6.magic_proxy")
        self.check("depmos.6.magic_proxy", 2.105, "depmos.6.magic_proxy")
        self.check("depmos.6.magic_proxy", 2.110)

    def test_edid_context(self) -> None:
        """Without the drawn identifier the same gate is not a DE P-FET."""
        gds = self.work / "no_edid.gds"
        f.write(gds, fixture.device("depmos.1", 1.045, marker=False), 90, True)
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

    def test_pinned_device_library(self) -> None:
        """All pinned device tops, including RF HV cells, remain clean."""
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
                if rule.name.startswith("depmos.") and rule.violations
            ]
            if errors:
                found[cell] = errors
        self.assertFalse(found, found)

    def test_jogged_channel_width(self) -> None:
        """A jog with a 4.995 um channel fails though its overall bbox exceeds 5 um."""
        self.check("depmos.7", 4.995, "depmos.7", irregular=True)
        self.check("depmos.7", 5.000, irregular=True)


if __name__ == "__main__":
    if not sys.flags.isolated:
        code = f"import sys, runpy; sys.path[:] = {sys.path!r}; runpy.run_path({__file__!r}, run_name='__main__')"
        raise SystemExit(
            subprocess.call([sys.executable, "-I", "-c", code, *sys.argv[1:]])
        )
    unittest.main()
