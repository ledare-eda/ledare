# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Findings identify exact pinned deck files or a manual source."""

from __future__ import annotations

import hashlib
import sys
import unittest
from pathlib import Path

from google.protobuf import text_format

from third_party.drc import upstream_bugs_pb2
from third_party.drc.resources import locate

BUGS = sys.argv.pop(1)
SKY130_ROOT = sys.argv.pop(1)
GF180_ROOT = sys.argv.pop(1)

# Each manual's repository, as sources.bzl pins it: its commit, and the
# directories and kinds of the tables that a finding may cite.
_MANUALS = {
    "google/gf180mcu-pdk": (
        "de3240d7529a6970437ac3344820aaae7839f215",
        (
            "docs/physical_verification/design_manual/tables_clear/",
            "docs/analog/spice/elec_specs/tables_clear/",
        ),
        (".csv",),
    ),
    "google/skywater-pdk": (
        "7198cf647113f56041e02abf3eb623692820c5e1",
        ("docs/rules/",),
        (".csv", ".tsv"),
    ),
}


class UpstreamBugsTest(unittest.TestCase):
    def test_findings_and_pins(self) -> None:
        bugs = text_format.Parse(
            locate(BUGS).read_text(),
            upstream_bugs_pb2.UpstreamBugs(),
        )
        self.assertTrue(bugs.bugs)
        ids: set[str] = set()
        roots = {
            "sky130A": locate(SKY130_ROOT).parent,
            "gf180mcuD": locate(GF180_ROOT).parent,
        }
        for bug in bugs.bugs:
            with self.subTest(bug=bug.id):
                self.assertNotIn(bug.id, ids)
                ids.add(bug.id)
                for value in (
                    bug.id,
                    bug.rule,
                    bug.rule_text,
                    bug.finding,
                    bug.code_location,
                    bug.confidence,
                    bug.status,
                ):
                    self.assertTrue(value)
                if bug.HasField("manual"):
                    self.assertFalse(bug.deck)
                    self.assertFalse(bug.files)
                    self.assertFalse(bug.deck_outputs)
                    self.assertIn(bug.manual.repository, _MANUALS)
                    commit, directories, suffixes = _MANUALS[bug.manual.repository]
                    self.assertEqual(bug.manual.commit, commit)
                    self.assertTrue(bug.manual.path.startswith(directories))
                    self.assertTrue(bug.manual.path.endswith(suffixes))
                    self.assertNotIn("..", Path(bug.manual.path).parts)
                else:
                    self.assertTrue(bug.deck)
                    self.assertTrue(bug.files)
                    for file in bug.files:
                        self.assertTrue(file.path.startswith(bug.pdk + "/"))
                        self.assertNotIn("..", Path(file.path).parts)
                        content = (roots[bug.pdk] / file.path).read_bytes()
                        self.assertEqual(
                            hashlib.sha256(content).hexdigest(), file.sha256
                        )
                if bug.status == upstream_bugs_pb2.UpstreamBug.reported:
                    self.assertTrue(bug.upstream_url.startswith("https://"))
                else:
                    self.assertEqual(
                        bug.status, upstream_bugs_pb2.UpstreamBug.not_reported
                    )
                    self.assertFalse(bug.upstream_url)
        workaround = next(b for b in bugs.bugs if b.id == "gf180-no-qt-version")
        self.assertEqual(
            workaround.workaround, "third_party/pdk/gf180mcu_klayout_drc.patch"
        )
        logger = next(b for b in bugs.bugs if b.id == "gf180-lvs-host-pmap")
        self.assertEqual(
            logger.workaround, "third_party/pdk/gf180mcu_klayout_lvs.patch"
        )
        # The LVS comparison bugs, the DRC decks' bugs, and the fill
        # scripts' and Magic's readings of fill marks, that the repository's
        # patches fix.
        for id, patch in {
            "gf180-lvs-resistor-m": "gf180mcu_klayout_lvs_resistor_m.patch",
            "sky130-lvs-top-pins": "sky130_klayout_lvs_top_pins.patch",
            "gf180-antenna-equality": "gf180mcu_klayout_antenna_equality.patch",
            "gf180-antenna-well-credit": "gf180mcu_klayout_antenna_well_credit.patch",
            "gf180-antenna-mimb-stack": "gf180mcu_klayout_antenna_mimb_stack.patch",
            "gf180-antenna-mimb-plate-short": (
                "gf180mcu_klayout_antenna_mimb_plate_short.patch"
            ),
            "gf180-de3-equality": "gf180mcu_klayout_de3_equality.patch",
            "gf180-fill-threads": "gf180mcu_klayout_fill_threads.patch",
            "gf180-fill-unused-cells": "gf180mcu_klayout_fill_unused_cells.patch",
            "gf180-fill-metal-blockage": "gf180mcu_klayout_fill_metal_blockage.patch",
            "gf180-magic-blockage-import": "gf180mcu_magic_blockage_import.patch",
            "sky130-magic-waffle-drop-import": "sky130_magic_waffle_drop_import.patch",
        }.items():
            fixed = next(b for b in bugs.bugs if b.id == id)
            self.assertEqual(fixed.workaround, f"third_party/pdk/{patch}")
            self.assertEqual(fixed.confidence, upstream_bugs_pb2.UpstreamBug.reproduced)
        perimeter = next(
            b for b in bugs.bugs if b.id == "gf180-magic-ext2spice-diode-perimeter"
        )
        self.assertEqual(
            perimeter.workaround, "third_party/magic/ext2spice_diode_perimeter.patch"
        )
        self.assertNotIn("gf180-nplus-region", ids)
        by_id = {bug.id: bug for bug in bugs.bugs}
        for id, outputs in {
            "gf180-tap-reach": ["DF.13_LV", "DF.13_MV"],
            "gf180-nplus-case": ["NP.5ci", "NP.5cii", "NP.5di", "NP.5dii"],
            "gf180-pplus-case": ["PP.5ci", "PP.5cii", "PP.5di", "PP.5dii"],
            "gf180-slotting-keepouts": [f"MSLOT{level}.9" for level in range(1, 6)],
        }.items():
            self.assertEqual(list(by_id[id].deck_outputs), outputs)
        for id in (
            "gf180-mv-exclusions",
            "gf180-ldmos-tap-distance",
            "gf180-neoee-zero-boundaries",
        ):
            self.assertEqual(
                by_id[id].confidence, upstream_bugs_pb2.UpstreamBug.interpretation
            )
            self.assertIn("fixture", by_id[id].finding)
            if id != "gf180-mv-exclusions":
                self.assertFalse(by_id[id].reproducer)
        exclusions = by_id["gf180-mv-exclusions"]
        self.assertIn("Committed fixtures reproduce", exclusions.finding)
        self.assertEqual(exclusions.reproducer, "//third_party/drc/gf180mcuD:deck_test")
        dummy = by_id["gf180-dummy-overlap"]
        self.assertEqual(dummy.confidence, upstream_bugs_pb2.UpstreamBug.interpretation)
        self.assertIn("Committed fixtures reproduce", dummy.finding)
        self.assertEqual(dummy.reproducer, "//third_party/drc/gf180mcuD:deck_test")
        for id, path in {
            "gf180-manual-de3": "39_Dummy_layers_104.csv",
            "gf180-manual-metal-number": "22_Metaln_58.csv",
            "gf180-manual-lres-unit": "33_ANALOG_DEVICE2_82.csv",
        }.items():
            self.assertEqual(Path(by_id[id].manual.path).name, path)


if __name__ == "__main__":
    unittest.main()
