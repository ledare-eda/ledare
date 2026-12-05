# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Require live holders for retired Magic DRC and antenna declarations."""

from __future__ import annotations

import datetime
import hashlib
import re
import tempfile
import unittest
from pathlib import Path

import gdstk

from third_party.drc import decks_pb2, magic_rules, runner
from third_party.drc import magic_retirement_pb2 as pb
from third_party.drc.resources import locate_package
from third_party.drc.sky130A import fixtures as base
from third_party.drc.sky130A import fixtures_antenna as antenna
from third_party.drc.sky130A import pdk_resources


class MagicRetirementTest(unittest.TestCase):
    def test_antenna_section_is_last(self) -> None:
        """The antenna section changes state for every later section."""
        resources = pdk_resources.resources()
        assert resources.package_root is not None
        source = (resources.package_root / "sky130A/own.drc").read_text()
        includes = list(re.finditer(r"%w\[([^\]]+)\]\.each do \|section\|", source))
        self.assertEqual(len(includes), 1)
        self.assertEqual(includes[0].group(1).split()[-1], "antenna")
        self.assertRegex(
            source[includes[0].end() :],
            r"\A\n  path = File.join\([^\n]+\)\n"
            r"  eval\(File.read\(path\), deck_binding, path\)\nend\s*\Z",
        )

    def test_retired_antenna_shortfalls(self) -> None:
        """Compare the old Magic engine with Table Ig specimens."""
        deck = decks_pb2.Deck(id="magic_antenna")
        deck.magic_antenna.setup.magicrc = "sky130A/libs.tech/magic/sky130A.magicrc"
        deck.magic_antenna.setup.tech = "sky130A/libs.tech/magic/sky130A.tech"
        deck.magic_antenna.style = "ngspice()"
        old = decks_pb2.Decks(pdk="sky130A", decks=[deck])
        resources = pdk_resources.resources()
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            for label, cell, legacy_fails in (
                ("poly", antenna.poly_tail(21.3), False),
                ("raw_licon", antenna.licon_array(16), False),
                ("substrate_short", antenna.metal_tail(700, short=True), True),
            ):
                with self.subTest(case=label):
                    gds = directory / f"{label}.gds"
                    base.write(gds, cell)
                    report = runner.check(
                        old, gds, "fixture", directory / label, resources
                    )
                    self.assertEqual(bool(report.violations), legacy_fails)

    def test_every_declaration_has_an_existing_configured_holder(self) -> None:
        """Compare physical tech lines, then resolve each live output.

        Reading declarations through the runner's parser catches new and
        renamed Magic checks, including those in section includes. A runtime
        category inventory catches outputs hidden by deck switches.
        """
        resources = pdk_resources.resources()
        assert resources.package_root is not None
        tech = pdk_resources.pdk_root() / "sky130A/libs.tech/magic/sky130A.tech"
        data = pb.MagicRetirement.FromString(
            locate_package("sky130A/magic_retirement.binpb").read_bytes(),
        )
        self.assertEqual(
            data.tech_file, tech.relative_to(pdk_resources.pdk_root()).as_posix()
        )
        self.assertEqual(
            hashlib.sha256(tech.read_bytes()).hexdigest(), data.tech_sha256
        )
        declarations = magic_rules.drc_declarations(tech, "drc(full)")
        self.assertEqual(len(declarations), 275)
        self.assertEqual(
            [
                (
                    item.file.relative_to(pdk_resources.pdk_root()).as_posix(),
                    item.line,
                    item.text,
                    item.message,
                )
                for item in declarations
            ],
            [
                (item.file, item.line, item.declaration, item.message)
                for item in data.checks
            ],
        )
        antenna_declarations = [
            (source.relative_to(pdk_resources.pdk_root()).as_posix(), number, line)
            for source, number, line in magic_rules.section_with_lines(tech, "extract")
            if line.startswith("antenna ")
        ]
        self.assertEqual(
            antenna_declarations,
            [(item.file, item.line, item.declaration) for item in data.antenna_checks],
        )
        self.assertEqual(
            [source.file for source in data.declaration_sources],
            sorted(
                {
                    item.file.relative_to(pdk_resources.pdk_root()).as_posix()
                    for item in declarations
                }
                | {source for source, _, _ in antenna_declarations}
            ),
        )
        for source in data.declaration_sources:
            with self.subTest(source_file=source.file):
                path = pdk_resources.pdk_root() / source.file
                self.assertEqual(
                    hashlib.sha256(path.read_bytes()).hexdigest(),
                    source.sha256,
                )

        config = pdk_resources.configuration()
        own = next(deck.klayout_drc for deck in config.decks if deck.id == "own")
        pdk = next(
            deck.klayout_drc for deck in config.decks if deck.id == "klayout_drc"
        )
        self.assertEqual(own.package_deck, "sky130A/own.drc")
        self.assertEqual(pdk.deck, "sky130A/libs.tech/klayout/drc/sky130A_mr.drc")
        includes = (resources.package_root / own.package_deck).read_text()

        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            gds = directory / "inventory.gds"
            library = gdstk.Library(precision=1e-9)
            library.new_cell("inventory").add(
                gdstk.rectangle((0, 0), (2, 2), layer=68, datatype=20)
            )
            library.write_gds(str(gds), timestamp=datetime.datetime(2000, 1, 1))
            report = runner.check(
                config, gds, "inventory", directory / "run", resources
            )
        categories = {
            deck.configuration.id: {item.name for item in deck.rules}
            for deck in report.decks
        }
        for check in data.checks:
            with self.subTest(tech_file=check.file, tech_line=check.line):
                self.assertTrue(check.held_by, "Magic check has no holder")
                for holder in check.held_by:
                    kind = holder.WhichOneof("holder")
                    if kind == "reason":
                        self.assertGreaterEqual(len(holder.reason.split()), 6)
                        continue
                    self.assertIn(kind, ("own", "klayout"))
                    output = getattr(holder, kind)
                    deck = "own" if kind == "own" else "klayout_drc"
                    self.assertIn(output.name, categories[deck])
                    if kind == "own":
                        self.assertTrue(output.file.startswith("sky130A/sections/"))
                        self.assertRegex(
                            includes, rf"\b{re.escape(Path(output.file).stem)}\b"
                        )
                        source = resources.package_root / output.file
                    else:
                        self.assertEqual(output.file, pdk.deck)
                        source = pdk_resources.pdk_root() / output.file
                    lines = source.read_text().splitlines()
                    self.assertGreater(output.line, 0)
                    self.assertLessEqual(output.line, len(lines))
                    window = "\n".join(lines[output.line - 1 : output.line + 3])
                    match = re.search(r"\.output\(\s*(['\"])(.*?)\1", window, re.DOTALL)
                    self.assertIsNotNone(match, output.file)
                    assert match is not None
                    self.assertEqual(match[2], output.name)
        antenna_source = resources.package_root / "sky130A/sections/antenna.drc"
        antenna_lines = antenna_source.read_text().splitlines()
        self.assertNotIn("magic_antenna", categories)
        self.assertEqual(len(data.antenna_checks), 9)
        for check in data.antenna_checks:
            with self.subTest(antenna_file=check.file, antenna_line=check.line):
                self.assertTrue(check.held_by)
                self.assertTrue(check.difference)
                for holder in check.held_by:
                    self.assertEqual(holder.WhichOneof("holder"), "own")
                    output = holder.own
                    self.assertEqual(output.file, "sky130A/sections/antenna.drc")
                    self.assertIn(output.name, categories["own"])
                    declaration = re.search(
                        r'\.output\("([^"]+)"',
                        antenna_lines[output.line - 1],
                    )
                    self.assertIsNotNone(declaration)
                    assert declaration is not None
                    self.assertEqual(declaration[1], output.name)


if __name__ == "__main__":
    unittest.main()
