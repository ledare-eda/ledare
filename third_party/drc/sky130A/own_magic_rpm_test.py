# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Run every configured deck with the pending RPM section included."""

from __future__ import annotations

import dataclasses
import re
import sys
import tempfile
import unittest
from pathlib import Path

import gdstk
import klayout.db as kdb

from third_party.drc import runner
from third_party.drc.sky130A import fixtures as base
from third_party.drc.sky130A import fixtures_magic_rpm as f
from third_party.drc.sky130A import pdk_resources


class MagicRpmTest(unittest.TestCase):
    def setUp(self) -> None:
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.directory = Path(temporary.name)
        resources = pdk_resources.resources()
        assert resources.package_root is not None
        source = resources.package_root / "sky130A"
        destination = self.directory / "sky130A"
        (destination / "sections").mkdir(parents=True)
        for section in (source / "sections").glob("*.drc"):
            (destination / "sections" / section.name).symlink_to(section)
        original = (source / "own.drc").read_text()
        self.assertIn("magic_takeover", original)
        (destination / "own.drc").write_text(
            re.sub(
                r"magic_takeover[^]]*]", "magic_takeover magic_rpm]", original, count=1
            )
        )
        self.resources = dataclasses.replace(resources, package_root=self.directory)
        self.serial = 0

    def check(self, cell: gdstk.Cell, expected: str = "", rotation: int = 0) -> None:
        self.serial += 1
        gds = self.directory / f"{self.serial}.gds"
        base.write(gds, cell, rotation, True)
        report = runner.check(
            pdk_resources.rule_configuration(),
            gds,
            "fixture",
            self.directory / f"run_{self.serial}",
            self.resources,
        )
        failures = {
            deck.configuration.id: {rule.name for rule in deck.rules if rule.violations}
            for deck in report.decks
        }
        self.assertEqual(
            failures.pop("own"), {expected} if expected else set(), failures
        )
        self.assertFalse(any(failures.values()), failures)

    def test_rpm7(self) -> None:
        """The 195/200 nm boundary uses an unrelated strip and a wide RPM.

        A transformed child checks all edge directions. A real
        resistor with a wide RPM margin shows the Magic-catching case
        outside poly.9's 0.480 um body halo.
        """
        for rotation in (0, 90, 180, 270):
            with self.subTest(rotation=rotation):
                self.check(f.near_poly(0.195), "rpm.7", rotation)
                self.check(f.near_poly(0.200), rotation=rotation)
        self.check(f.near_poly(0), "rpm.7")
        self.check(f.near_resistor_poly(0.195), "rpm.7")
        self.check(f.near_resistor_poly(0.200))

    def test_rpm8(self) -> None:
        """Only a positive-area crossing straddles RPM.

        The outside control and transformed crossing distinguish this
        from the separate RPM spacing case.
        """
        self.check(f.near_poly(0, straddle=True), "rpm.8", 90)
        self.check(f.near_poly(0.200))
        self.check(f.near_resistor_poly(0, straddle=True), "rpm.8")

    def test_rpm9(self) -> None:
        """A drawn HVNTM mask is 180 nm away or meets 185 nm.

        The complete resistor context and child rotation check the
        mask predicate without Magic's derived MV device classes.
        """
        self.check(f.near_hvntm(0.180), "rpm.9", 90)
        self.check(f.near_hvntm(0.185))

    def test_device_library(self) -> None:
        """Scan every pinned device top for the three drawn RPM predicates.

        Whole-library enumeration catches interactions that a fixture
        cannot predict from a device's name or model class.
        """
        gds = (
            pdk_resources.pdk_root()
            / "sky130A/libs.ref/sky130_fd_pr/gds/sky130_fd_pr.gds"
        )
        self.assertTrue(gds.is_file())
        layout = kdb.Layout()
        layout.read(str(gds))
        deck = next(
            d.klayout_drc
            for d in pdk_resources.rule_configuration().decks
            if d.id == "own"
        )
        found: dict[str, list[str]] = {}
        for cell in sorted(c.name for c in layout.top_cells()):
            rules = runner._klayout(
                self.resources, deck, gds, cell, self.directory / "library" / cell
            )
            for rule in rules:
                if rule.name in {"rpm.7", "rpm.8", "rpm.9"} and rule.violations:
                    found[f"{cell}:{rule.name}"] = [
                        place.value
                        for violation in rule.violations
                        for place in violation.places
                    ]
        self.assertEqual(found, {})


def measure_blocks(root: Path) -> int:
    """Measure the two pending sections on all built SKY130 block GDS files."""
    case = MagicRpmTest("test_rpm7")
    case.setUp()
    try:
        deck_path = case.directory / "sky130A/own.drc"
        deck_path.write_text(
            deck_path.read_text().replace(
                "magic_takeover magic_rpm]", "magic_takeover magic_capm magic_rpm]"
            )
        )
        deck = next(
            d.klayout_drc
            for d in pdk_resources.rule_configuration().decks
            if d.id == "own"
        )
        paths = sorted(root.rglob("*_sky130A.gds"))
        if not paths:
            print("No built SKY130 block GDS files", file=sys.stderr)
            return 2
        total = 0
        new_names = {"capm.3", "capm.4", "capm.8", "rpm.7", "rpm.8", "rpm.9"}
        for index, gds in enumerate(paths):
            tops = gdstk.read_gds(str(gds)).top_level()
            if len(tops) != 1:
                raise ValueError(f"{gds}: expected one top, got {len(tops)}")
            rules = runner._klayout(
                case.resources,
                deck,
                gds,
                tops[0].name,
                case.directory / "blocks" / str(index),
            )
            counts = {
                rule.name: len(rule.violations)
                for rule in rules
                if rule.name in new_names and rule.violations
            }
            total += sum(counts.values())
            print(f"{gds.name}: {counts or 0}")
        print(f"{len(paths)} block GDS files; {total} new-rule violations")
        return int(total != 0)
    finally:
        case.doCleanups()


if __name__ == "__main__":
    if len(sys.argv) == 2 and sys.argv[1].startswith("--measure-blocks="):
        raise SystemExit(measure_blocks(Path(sys.argv[1].split("=", 1)[1])))
    unittest.main()
