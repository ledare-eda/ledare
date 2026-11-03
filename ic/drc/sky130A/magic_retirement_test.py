"""Require a live holder for every pinned Magic full-style DRC rule."""

from __future__ import annotations

import datetime
import hashlib
import re
import tempfile
import unittest
from pathlib import Path

import gdstk
from google.protobuf import text_format

from ic.drc import magic_retirement_pb2 as pb
from ic.drc import magic_rules, runner
from ic.drc.resources import Resources, configuration, locate


class MagicRetirementTest(unittest.TestCase):
    def test_every_declaration_has_an_existing_configured_holder(self) -> None:
        """Compare physical tech lines, then resolve each live output.

        Reading the three active variant forms through the runner's
        parser catches new and renamed Magic declarations. A runtime
        category inventory catches outputs hidden by deck switches.
        """
        resources = Resources.for_pdk("sky130A")
        assert resources.package_root is not None
        tech = resources.pdk_root / "sky130A/libs.tech/magic/sky130A.tech"
        data = text_format.Parse(
            locate("_main/ic/drc/sky130A/magic_retirement.txtpb").read_text(),
            pb.MagicRetirement(),
        )
        self.assertEqual(
            hashlib.sha256(tech.read_bytes()).hexdigest(), data.tech_sha256
        )
        declarations = magic_rules.drc_declarations(tech, "drc(full)")
        self.assertEqual(len(declarations), 275)
        self.assertEqual(
            [(item.line, item.text, item.message) for item in declarations],
            [(item.line, item.declaration, item.message) for item in data.checks],
        )

        config = configuration("sky130A")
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
            with self.subTest(tech_line=check.line):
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
                        source = resources.pdk_root / output.file
                    lines = source.read_text().splitlines()
                    self.assertGreater(output.line, 0)
                    self.assertLessEqual(output.line, len(lines))
                    window = "\n".join(lines[output.line - 1 : output.line + 3])
                    match = re.search(r"\.output\(\s*(['\"])(.*?)\1", window, re.DOTALL)
                    self.assertIsNotNone(match, output.file)
                    assert match is not None
                    self.assertEqual(match[2], output.name)


if __name__ == "__main__":
    unittest.main()
