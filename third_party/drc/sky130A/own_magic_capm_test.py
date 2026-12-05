# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""All configured decks check isolated Magic-retirement MiM cases."""

from __future__ import annotations

import dataclasses
import re
import tempfile
import unittest
from pathlib import Path

import gdstk
import klayout.db as kdb

from third_party.drc import runner
from third_party.drc.sky130A import fixtures as base
from third_party.drc.sky130A import fixtures_magic_capm as f
from third_party.drc.sky130A import pdk_resources


class MagicCapmTest(unittest.TestCase):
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
                r"magic_takeover[^]]*]", "magic_takeover magic_capm]", original, count=1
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

    def test_capm3(self) -> None:
        """Crossing and enclosed edges distinguish the missing case from the PDK check.

        The passing plate has an ample 0.2 um enclosure; rotated child
        geometry checks the opposite edge as well.
        """
        for rotation in (0, 90, 180, 270):
            with self.subTest(rotation=rotation):
                self.check(f.plate(1.995), "capm.3", rotation)
                self.check(f.plate(2.2), rotation=rotation)

    def test_capm4(self) -> None:
        """A crossing via3 is missed by enclosure; an inside via3 is legal.

        Both orientations retain metal on both sides of the cut, so
        unrelated via and metal checks do not obscure the target.
        """
        for rotation in (0, 90):
            with self.subTest(rotation=rotation):
                self.check(f.top_cut(2.005), "capm.4", rotation)
                self.check(f.top_cut(1.8), rotation=rotation)

    def test_capm8(self) -> None:
        """One grid step below and at the Magic-derived clearance.

        The overlap case exercises the separate no-overlap clause;
        child rotation checks the cut against another plate edge.
        """
        for rotation in (0, 90):
            with self.subTest(rotation=rotation):
                self.check(f.lower_cut(0.135), "capm.8", rotation)
                self.check(f.lower_cut(0.140), rotation=rotation)
        self.check(f.lower_cut(-0.005), "capm.8")

    def test_device_library(self) -> None:
        """Every pinned device top is checked for the three new MiM outputs.

        This uses the whole archive, including non-capacitor cells, so
        stray purpose-layer combinations cannot escape by cell type.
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
                if rule.name in {"capm.3", "capm.4", "capm.8"} and rule.violations:
                    found[f"{cell}:{rule.name}"] = [
                        place.value
                        for violation in rule.violations
                        for place in violation.places
                    ]
        self.assertEqual(found, {})


if __name__ == "__main__":
    unittest.main()
