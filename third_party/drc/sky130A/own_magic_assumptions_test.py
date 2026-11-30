# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Check geometric assumption rows against the configured decks."""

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
from third_party.drc.sky130A import fixtures_magic_assumptions as fixture


class MagicAssumptionsTest(unittest.TestCase):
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
                "magic_takeover magic_nwell magic_assumptions].each",
                source,
                count=1,
            )
        )
        self.resources = dataclasses.replace(original, package_root=self.work)
        self.serial = 0

    def check(self, cell: gdstk.Cell, expected: str | tuple[str, ...] = "") -> None:
        self.serial += 1
        gds = self.work / f"case{self.serial}.gds"
        f.write(gds, cell, 90, True)
        try:
            report = runner.check(
                rule_configuration("sky130A"),
                gds,
                "fixture",
                self.work / f"run{self.serial}",
                self.resources,
            )
        except runner.ToolError as error:
            log = self.work / f"run{self.serial}/own/klayout.log"
            self.fail(f"{error}\n{log.read_text() if log.exists() else ''}")
        actual = {
            deck.configuration.id: {item.name for item in deck.rules if item.violations}
            for deck in report.decks
        }
        wanted = {expected} if isinstance(expected, str) else set(expected)
        wanted.discard("")
        self.assertEqual(actual["own"], wanted, actual)
        self.assertFalse(actual["klayout_drc"], actual)

    def test_hv_well_gap(self) -> None:
        """Both HVI and areaid.hl mark HV wells; both well-pair classes meet at 2 um."""
        for hl, second_hv in ((False, False), (True, False), (False, True)):
            with self.subTest(hl=hl, second_hv=second_hv):
                self.check(
                    fixture.hv_well_gap(1.995, hl=hl, second_hv=second_hv),
                    ("assumptions.HVNwell_Nwell_SP" if hl or second_hv else "nwell.8"),
                )
                self.check(fixture.hv_well_gap(2.000, hl=hl, second_hv=second_hv))

    def test_vhv_magic_well_proxy(self) -> None:
        """A VHV marked pair exercises Magic's MV well spacing arm."""
        self.check(
            fixture.hv_well_gap(1.995, second_hv=True, vhv=True),
            "assumptions.HVNwell_Nwell_SP.magic_proxy",
        )
        self.check(fixture.hv_well_gap(2.000, second_hv=True, vhv=True))

    def test_field_poly_spacing(self) -> None:
        """One grid step under the field-POLY figures breaks; exact figures pass.

        poly.4 holds field POLY's parallel DIFF gaps, so PFDSE keeps its
        corners: one 55 and 25 nm off, 60.4 nm, breaks, and one 60 and 25
        nm off, 65 nm, meets. Resistor POLY is poly.9's at 0.480 um, a
        parallel gap, a corner or touching TAP, so each reports poly.9
        alone. POLY touching TAP outside the core is poly.5's, which this
        deck doesn't run, so PFTSE leaves it.
        """
        self.check(fixture.field_poly_gap(0.055, above=0.025), "assumptions.PFDSE")
        self.check(fixture.field_poly_gap(0.060, above=0.025))
        self.check(fixture.field_poly_gap(0.060, resistor=True), "poly.9")
        self.check(fixture.field_poly_gap(0.055, above=0.025, resistor=True), "poly.9")
        self.check(fixture.field_poly_gap(0.000, to_tap=True))
        self.check(fixture.field_poly_gap(0.000, to_tap=True, resistor=True), "poly.9")

    def test_attached_field_poly_spacing(self) -> None:
        """A gate's own DIFF overlap is ignored; another active is checked.

        poly.4 holds a periphery gate's parallel DIFF gaps, so PFDSE keeps
        its corners: one 55 and 25 nm off, 60.4 nm, breaks, and one 60
        and 25 nm off, 65 nm, meets. A core gate keeps parallel gaps too,
        and its TAP check: touching breaks PFTSE, and 5 nm meets it. A
        periphery gate's TAP gap is poly.5's, which this deck doesn't run.
        """
        self.check(
            fixture.attached_field_poly_gap(0.055, above=0.025),
            "assumptions.PFDSE",
        )
        self.check(fixture.attached_field_poly_gap(0.060, above=0.025))
        self.check(
            fixture.attached_field_poly_gap(0.060, core=True),
            "assumptions.PFDSE",
        )
        self.check(fixture.attached_field_poly_gap(0.065, core=True))
        self.check(fixture.attached_field_poly_gap(0.000, to_tap=True))
        self.check(
            fixture.attached_field_poly_gap(0.000, to_tap=True, core=True),
            "assumptions.PFTSE",
        )
        self.check(fixture.attached_field_poly_gap(0.005, to_tap=True, core=True))

    def test_pinned_device_library(self) -> None:
        """Every device top checks raw well and field-POLY relationships in marker context."""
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
                if rule.name.startswith("assumptions.") and rule.violations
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
