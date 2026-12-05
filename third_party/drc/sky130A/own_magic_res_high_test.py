# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Run every configured deck with the high-resistor terminal rule."""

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
from third_party.drc.sky130A import fixtures_magic_res_high as f
from third_party.drc.sky130A import pdk_resources


class MagicResHighTest(unittest.TestCase):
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
                r"magic_takeover[^]]*]",
                "magic_takeover magic_res_high]",
                original,
                count=1,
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

    def test_terminal_slots(self) -> None:
        """Two slots pass; a missing or square upper cut fails once.

        The lower head remains a legal slot, and a rotated child proves
        the check is per head rather than a whole-strip contact count.
        """
        self.check(f.resistor_head())
        self.check(f.resistor_head(missing=True), "res_high.slot", 90)
        self.check(f.resistor_head(square=True), "res_high.slot")

    def test_xhigh_slot_and_pdk_conflict(self) -> None:
        """A legal slot fails PDK licon.1; absent slots still need an output.

        Removing both slots leaves no cut for the PDK's licon.1 check,
        which proves that its over-strict cut check cannot own absence.
        """
        for missing, all_missing in ((False, False), (True, False), (False, True)):
            with self.subTest(missing=missing, all_missing=all_missing):
                self.serial += 1
                gds = self.directory / f"xhigh_{self.serial}.gds"
                base.write(gds, f.xhigh_head(missing=missing, all_missing=all_missing))
                report = runner.check(
                    pdk_resources.rule_configuration(),
                    gds,
                    "fixture",
                    self.directory / f"xhigh_run_{self.serial}",
                    self.resources,
                )
                failures = {
                    deck.configuration.id: {
                        rule.name for rule in deck.rules if rule.violations
                    }
                    for deck in report.decks
                }
                self.assertEqual("licon.1" in failures["klayout_drc"], not all_missing)
                self.assertEqual(
                    "res_xhigh.slot" in failures["own"], missing or all_missing
                )

    def test_device_library(self) -> None:
        """Check every pinned device top for a missing high-poly slot."""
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
                if rule.name == "res_high.slot" and rule.violations:
                    found[cell] = [
                        place.value
                        for violation in rule.violations
                        for place in violation.places
                    ]
        self.assertEqual(found, {})


def measure_blocks(root: Path) -> int:
    """Run the high-resistor rule on every built SKY130 block GDS."""
    case = MagicResHighTest("test_terminal_slots")
    case.setUp()
    try:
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
            count = sum(
                len(rule.violations) for rule in rules if rule.name == "res_high.slot"
            )
            total += count
            print(f"{gds.name}: {count}")
        print(f"{len(paths)} block GDS files; {total} new-rule violations")
        return int(total != 0)
    finally:
        case.doCleanups()


if __name__ == "__main__":
    if len(sys.argv) == 2 and sys.argv[1].startswith("--measure-blocks="):
        raise SystemExit(measure_blocks(Path(sys.argv[1].split("=", 1)[1])))
    unittest.main()
