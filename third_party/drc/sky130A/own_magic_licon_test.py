# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Exercise the drawn licon cases in all configured SKY130 decks."""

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
from third_party.drc.sky130A import fixtures_magic_licon as f
from third_party.drc.sky130A import pdk_resources


class MagicLiconTest(unittest.TestCase):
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
                "magic_takeover magic_licon]",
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

    def test_licon5a(self) -> None:
        """The 35/40 nm diff margin and all rotated sides isolate enclosure.

        Cut, LI, implant and diffusion stay legal in both cases, so a
        missing conductor or wrong implant cannot mask this predicate.
        """
        for rotation in (0, 90, 180, 270):
            self.check(f.diff_margin(0.035), "licon.5a", rotation)
            self.check(f.diff_margin(0.040), rotation=rotation)

    def test_licon5b(self) -> None:
        """The 55/60 nm gap is measured to the shared diff/tap edge.

        Both active sides keep their correct implant and licon;
        rotations test each butt orientation without unrelated errors.
        """
        for rotation in (0, 90, 180, 270):
            self.check(f.tap_butt_margin(0.055), "licon.5b", rotation)
            self.check(f.tap_butt_margin(0.060), rotation=rotation)

    def test_licon5c(self) -> None:
        """Two 55 nm margins fail; a 60 nm side or wide neighbor passes.

        The 40 nm all-sides rule is met throughout, and child rotation
        checks the four equivalent corners.
        """
        for rotation in (0, 90, 180, 270):
            self.check(f.corner_margin("diff", 0.055, 0.055), "licon.5c", rotation)
            self.check(f.corner_margin("diff", 0.060, 0.055), rotation=rotation)
        self.check(f.corner_margin("diff", 0.055, 0.200))

    def test_licon6(self) -> None:
        """Crossing, contained and touching cuts distinguish straddling.

        A transformed child keeps the cut's dimensions and LI support
        while the tap boundary moves across it.
        """
        self.check(f.tap_straddle(1.005), "licon.6", 90)
        self.check(f.tap_straddle(0.995))
        self.check(f.tap_straddle(1.000))

    def test_licon7(self) -> None:
        """An isolated tap needs 120 nm on one side of every cut corner.

        The 115/120 nm pair and a 200 nm alternate side distinguish
        directional enclosure from a four-sided enclosure check.
        """
        self.check(f.corner_margin("tap", 0.115, 0.115), "licon.7", 90)
        self.check(f.corner_margin("tap", 0.120, 0.115))
        self.check(f.corner_margin("tap", 0.115, 0.200))

    def test_licon8(self) -> None:
        """The 45/50 nm poly margin checks the boundary in every direction.

        NPC remains well outside the cut, avoiding its separate
        enclosure rule in both breaking and meeting cases.
        """
        for rotation in (0, 90, 180, 270):
            self.check(f.poly_margin(0.045), "licon.8", rotation)
            self.check(f.poly_margin(0.050), rotation=rotation)

    def test_licon8a(self) -> None:
        """A poly contact may have one 75 nm side if its neighbor is 80 nm.

        Every drawing meets licon.8's 50 nm minimum; the two-sided
        75 nm corner alone breaks directional enclosure.
        """
        self.check(f.corner_margin("poly", 0.075, 0.075), "licon.8a", 90)
        self.check(f.corner_margin("poly", 0.080, 0.075))
        self.check(f.corner_margin("poly", 0.075, 0.200))

    def test_liconc4(self) -> None:
        """Core and RPM select the otherwise missing PSDM overlap case.

        A touching edge and the outside-core context show that c4
        does not repeat the existing licon.9 output.
        """
        self.check(f.core_psdm_overlap(-0.005), "licon.c4", 90)
        self.check(f.core_psdm_overlap(0))
        self.check(f.core_psdm_overlap(-0.005, core=False))

    def test_licon11a(self) -> None:
        """A 45/50 nm core contact gap checks the non-HVTP branch.

        Its HVTP counterpart and a rotated child ensure the two core
        outputs cannot both claim the same gate.
        """
        self.check(f.core_gate_contact(0.045), "licon.11a", 90)
        self.check(f.core_gate_contact(0.050))

    def test_licon11b(self) -> None:
        """The phighvt marker selects its separate 45/50 nm output.

        The implant, well and core masks remain present in both
        drawings, isolating the contact-to-gate spacing threshold.
        """
        self.check(f.core_gate_contact(0.045, hvtp=True), "licon.11b", 90)
        self.check(f.core_gate_contact(0.050, hvtp=True))

    def test_licon10(self) -> None:
        """The 245/250 nm gap sees a drawn varactor in either orientation.

        The drawn tap, well, channel and LI isolate the varactor
        predicate while a rotation checks the other contact edge.
        """
        self.check(f.varactor_contact(0.245), "licon.10", 90)
        self.check(f.varactor_contact(0.250))

    def test_licon11(self) -> None:
        """A periphery contact 50/55 nm from a gate selects the 55 nm rule.

        A rotated child checks the opposite edge, while the same
        geometry inside core belongs to the already coded 50 nm rule.
        """
        self.check(f.periphery_gate_contact(0.050), "licon.11", 90)
        self.check(f.periphery_gate_contact(0.055))
        self.check(f.core_gate_contact(0.050))

    def test_licon11c_11d(self) -> None:
        """Named phv and nshort cells use their 40/45 nm figures.

        Their drawn HVI/NWELL or narrow gate identifies the branch;
        a nearby generic periphery cell selects licon.11 instead.
        """
        self.check(f.named_gate_contact(0.035, phv=True), "licon.11c", 90)
        self.check(f.named_gate_contact(0.040, phv=True))
        self.check(f.named_gate_contact(0.040, phv=False), "licon.11d")
        self.check(f.named_gate_contact(0.045, phv=False))

    def test_liconc3(self) -> None:
        """Core square cuts 160/165 nm apart exercise the missing gap.

        Both contacts share legal LI and diffusion; slots remain owned
        by their separate spacing rules and periphery is exempt.
        """
        self.check(f.core_cut_spacing(0.160), "licon.c3", 90)
        self.check(f.core_cut_spacing(0.165))

    def test_liconc1_core_allowance(self) -> None:
        """Core 130 nm spacing meets c1; 125 nm must still fail."""
        self.check(f.core_poly_licon_active(0.125), "licon.c1")
        self.check(f.core_poly_licon_active(0.130))
        self.check(f.core_poly_licon_active(0.135))

    def test_poly_cut_over_active_has_one_owner(self) -> None:
        """An overlapping cut belongs to PDK licon.17, not the gap outputs.

        A negative gap reproduces the prior double report while the
        positive-gap cases above retain the package's spacing check.
        """
        gds = self.directory / "overlap.gds"
        base.write(gds, f.core_poly_licon_active(-0.005))
        report = runner.check(
            pdk_resources.rule_configuration(),
            gds,
            "fixture",
            self.directory / "overlap",
            self.resources,
        )
        by_deck = {
            deck.configuration.id: {rule.name for rule in deck.rules if rule.violations}
            for deck in report.decks
        }
        self.assertIn("licon.17", by_deck["klayout_drc"])
        self.assertNotIn("licon.c1", by_deck["own"])
        self.assertNotIn("licon.14", by_deck["own"])

    def test_device_library(self) -> None:
        """Check every pinned device top for the new contact outputs."""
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
                if (
                    rule.name
                    in {
                        "licon.5a",
                        "licon.5b",
                        "licon.5c",
                        "licon.6",
                        "licon.7",
                        "licon.8",
                        "licon.8a",
                        "licon.11a",
                        "licon.11b",
                        "licon.10",
                        "licon.11",
                        "licon.11c",
                        "licon.11d",
                        "licon.c3",
                        "licon.c4",
                    }
                    and rule.violations
                ):
                    found[f"{cell}:{rule.name}"] = [
                        place.value
                        for violation in rule.violations
                        for place in violation.places
                    ]
        self.assertEqual(found, {})


def measure_blocks(root: Path) -> int:
    """Check all four pending sections on every built SKY130 block GDS."""
    case = MagicLiconTest("test_licon5a")
    case.setUp()
    try:
        deck_path = case.directory / "sky130A/own.drc"
        deck_path.write_text(
            deck_path.read_text().replace(
                "magic_takeover magic_licon]",
                "magic_takeover magic_capm magic_rpm magic_metal magic_licon]",
            )
        )
        deck = next(
            d.klayout_drc
            for d in pdk_resources.rule_configuration().decks
            if d.id == "own"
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
            "licon.5a",
            "licon.5b",
            "licon.5c",
            "licon.6",
            "licon.7",
            "licon.8",
            "licon.8a",
            "licon.10",
            "licon.11",
            "licon.11a",
            "licon.11b",
            "licon.11c",
            "licon.11d",
            "licon.c3",
            "licon.c4",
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
