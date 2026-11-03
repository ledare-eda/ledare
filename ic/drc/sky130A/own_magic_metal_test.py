"""Check each direct HugeM boundary in all configured decks."""

from __future__ import annotations

import dataclasses
import re
import sys
import tempfile
import unittest
from pathlib import Path

import gdstk
import klayout.db as kdb

from ic.drc import runner
from ic.drc.resources import Resources, rule_configuration
from ic.drc.sky130A import fixtures as base
from ic.drc.sky130A import fixtures_magic_metal as f


class MagicMetalTest(unittest.TestCase):
    def setUp(self) -> None:
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.directory = Path(temporary.name)
        resources = Resources.for_pdk("sky130A")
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
                "magic_takeover magic_metal]",
                original,
                count=1,
            )
        )
        self.resources = dataclasses.replace(resources, package_root=self.directory)
        self.serial = 0

    def check(
        self,
        cell: gdstk.Cell,
        expected: str = "",
        rotation: int = 0,
        pdk_error: bool = False,
    ) -> None:
        self.serial += 1
        gds = self.directory / f"{self.serial}.gds"
        base.write(gds, cell, rotation, True)
        report = runner.check(
            rule_configuration("sky130A"),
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
        self.assertEqual(any(failures.values()), pdk_error, failures)

    def test_direct_boundaries(self) -> None:
        """Grid-below and meeting gaps on all four metals and orientations.

        A 2.995 um plate is below HugeM; 3.005 um belongs to the PDK.
        Those contexts distinguish this boundary from both neighbors.
        """
        for metal, rule, reach in (
            ("m1", "m1.3b", 0.280),
            ("m2", "m2.3b", 0.280),
            ("m3", "m3.3d", 0.400),
            ("m4", "m4.5b", 0.400),
        ):
            for rotation in (0, 90, 180, 270):
                with self.subTest(metal=metal, rotation=rotation):
                    self.check(f.direct(metal, reach - 0.005), rule, rotation)
                    self.check(f.direct(metal, reach), rotation=rotation)
            self.check(f.direct(metal, reach - 0.005, 2.995))
            self.check(f.direct(metal, reach - 0.005, 3.005), pdk_error=True)

    def test_hole_empty_area_is_subsumed(self) -> None:
        """A sub-0.14 um² empty annulus has an illegal island clearance.

        Gross-small holes already fail the PDK area check. For an
        island of legal minimum width and area, a smaller empty annulus
        forces metal spacing below the PDK minimum. A second own output
        would duplicate that violation.
        """
        for metal in ("m1", "m2"):
            with self.subTest(metal=metal):
                self.check(f.island_in_hole(metal), pdk_error=True)

    def test_device_library(self) -> None:
        """Run the new direct boundary outputs on every pinned device top."""
        gds = (
            self.resources.pdk_root
            / "sky130A/libs.ref/sky130_fd_pr/gds/sky130_fd_pr.gds"
        )
        self.assertTrue(gds.is_file())
        layout = kdb.Layout()
        layout.read(str(gds))
        deck = next(
            d.klayout_drc for d in rule_configuration("sky130A").decks if d.id == "own"
        )
        found: dict[str, list[str]] = {}
        for cell in sorted(c.name for c in layout.top_cells()):
            rules = runner._klayout(
                self.resources, deck, gds, cell, self.directory / "library" / cell
            )
            for rule in rules:
                if (
                    rule.name in {"m1.3b", "m2.3b", "m3.3d", "m4.5b"}
                    and rule.violations
                ):
                    found[f"{cell}:{rule.name}"] = [
                        place.value
                        for violation in rule.violations
                        for place in violation.places
                    ]
        self.assertEqual(found, {})


def measure_blocks(root: Path) -> int:
    """Measure the cap, RPM and direct HugeM sections on built block GDS."""
    case = MagicMetalTest("test_direct_boundaries")
    case.setUp()
    try:
        deck_path = case.directory / "sky130A/own.drc"
        deck_path.write_text(
            deck_path.read_text().replace(
                "magic_takeover magic_metal]",
                "magic_takeover magic_capm magic_rpm magic_metal]",
            )
        )
        deck = next(
            d.klayout_drc for d in rule_configuration("sky130A").decks if d.id == "own"
        )
        names = {
            "capm.3",
            "capm.4",
            "capm.8",
            "rpm.7",
            "rpm.8",
            "rpm.9",
            "m1.3b",
            "m2.3b",
            "m3.3d",
            "m4.5b",
        }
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
            counts = {
                rule.name: len(rule.violations)
                for rule in rules
                if rule.name in names and rule.violations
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
