# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""The HVTP gap is checked on drawn mask edges across configured decks."""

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
from third_party.drc.sky130A import fixtures_magic_hvtp as fixture

BLOCK_ROOT = next(
    (
        arg.removeprefix("--block-root=")
        for arg in sys.argv[1:]
        if arg.startswith("--block-root=")
    ),
    "",
)
if BLOCK_ROOT:
    sys.argv.remove(f"--block-root={BLOCK_ROOT}")


class MagicHvtpTest(unittest.TestCase):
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
                "magic_takeover magic_hvtp].each",
                source,
                count=1,
            )
        )
        self.resources = dataclasses.replace(original_resources, package_root=self.work)

    def test_hvtp4(self) -> None:
        """175/180 nm tests the edge threshold, then marks the gate itself.

        The rotated, mirrored child preserves implant, N-well and tap
        context while distinguishing an ordinary PFET from an HVT PFET.
        """
        for index, (space, own_marker, expected) in enumerate(
            ((0.175, False, True), (0.180, False, False), (0.0, True, False))
        ):
            cell: gdstk.Cell = fixture.pfet_marker(space, own_marker=own_marker)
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
            self.assertEqual(actual["own"], {"hvtp.4"} if expected else set(), actual)
            self.assertFalse(actual["klayout_drc"], actual)

    def test_pinned_device_library(self) -> None:
        """Every device top checks ordinary and high-Vt P-FET contexts."""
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
                rule.name for rule in rules if rule.name == "hvtp.4" and rule.violations
            ]
            if errors:
                found[cell] = errors
        self.assertFalse(found, found)

    def test_built_blocks(self) -> None:
        """Every built block top must remain clean with all new sections.

        This measures the complete configured stack on the GDS outputs
        available in bazel-bin, using a temporary include until integration.
        """
        if not BLOCK_ROOT:
            self.skipTest("pass --block-root to measure built block GDS files")
        deck = self.work / "sky130A/own.drc"
        sections = " ".join(
            [
                "magic_dnwell",
                "magic_hvi",
                "magic_varac",
                "magic_hvtp",
                "magic_lvtn",
                "magic_hvpoly",
                "magic_hvdifftap",
                "magic_denmos",
                "magic_depmos",
                "magic_criteria",
                "magic_assumptions",
                "magic_pwres",
            ]
        )
        deck.write_text(
            deck.read_text().replace(
                "magic_hvtp].each",
                f"{sections}].each",
            )
        )
        paths = sorted(Path(BLOCK_ROOT).rglob("*sky130A.gds"))
        self.assertEqual(len(paths), 25)
        found: dict[str, dict[str, list[str]]] = {}
        for path in paths:
            layout = kdb.Layout()
            layout.read(str(path))
            tops = layout.top_cells()
            self.assertEqual(len(tops), 1, path)
            report = runner.check(
                rule_configuration("sky130A"),
                path,
                tops[0].name,
                self.work / "blocks" / path.stem,
                self.resources,
            )
            errors = {
                output.configuration.id: [
                    rule.name for rule in output.rules if rule.violations
                ]
                for output in report.decks
            }
            if any(errors.values()):
                found[path.stem] = errors
        self.assertFalse(found, found)


if __name__ == "__main__":
    if not sys.flags.isolated:
        code = (
            f"import sys, runpy; sys.path[:] = {sys.path!r}; "
            f"runpy.run_path({__file__!r}, run_name='__main__')"
        )
        raise SystemExit(
            subprocess.call(
                [
                    sys.executable,
                    "-I",
                    "-c",
                    code,
                    *([f"--block-root={BLOCK_ROOT}"] if BLOCK_ROOT else []),
                    *sys.argv[1:],
                ]
            )
        )
    unittest.main()
