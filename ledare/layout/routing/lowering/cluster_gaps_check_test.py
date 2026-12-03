# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The lowering's reading of cuts as an array (the test-only Rust adapter)
against each of the gf180mcuD decks that Ledare runs, the PDK's and the
DRC package's: each of cluster_cases.py's groups, every cut a via of its
own, asks for gaps exactly where each deck finds V2.2b in it, but for the
cases that the deck misses (`MISSES`), each with why: a fix of a deck
fails this test until its case leaves that deck's entry. The soundness
test's reading (the Rust deck reader) finds a pair exactly where
either deck finds V2.2b."""

from __future__ import annotations

import os
import tempfile
import unittest
from pathlib import Path

from ledare.layout import gds
from ledare.layout.cell import Cell
from ledare.layout.geometry import Rect
from ledare.layout.routing.lowering.array_conformance import read_arrays
from ledare.layout.routing.lowering.cluster_cases import CASES, MISSES
from ledare.layout.tech import Tech
from ledare.pdk import testing as pdk_testing
from ledare.signoff.drc import drc_check


class ClusterGapsCheckTest(unittest.TestCase):
    def test_the_lowering_reads_arrays_as_the_decks_do(self) -> None:
        pdk = pdk_testing.load("gf180mcuD")
        tech = Tech(pdk)
        root = Path(os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp())
        for name, (cuts, array) in CASES.items():
            with self.subTest(case=name):
                reading = read_arrays(pdk.descriptor, [shape for _, shape in cuts], [])
                self.assertEqual(reading.rule_under_space, array)
                cell = Cell(name)
                box = Rect.bounding(s.rect for _, s in cuts).grown(400)
                for metal in ("m2", "m3"):
                    cell.add(metal, box, "a")
                for _, shape in cuts:
                    cell.add(shape.layer, shape.rect, "a")
                directory = root / name
                directory.mkdir(parents=True, exist_ok=True)
                drawing = directory / "layout.gds"
                gds.write(cell, tech, drawing)
                drc = drc_check.drc_report(pdk, drawing, directory / "drc")
                found = {deck.deck: deck for deck in drc.decks}
                self.assertEqual(set(MISSES) - set(found), set())
                # The soundness test's reading finds a pair exactly where a
                # deck finds V2.2b, both together.
                self.assertEqual(
                    bool(reading.problems),
                    any(
                        "V2.2b" in {r.name for r in found[deck].rules if r.violations}
                        for deck in MISSES
                    ),
                )
                for deck, misses in MISSES.items():
                    rules = {r.name for r in found[deck].rules if r.violations}
                    self.assertEqual(
                        "V2.2b" in rules,
                        array and name not in misses,
                        f"{deck}: {sorted(rules)} {misses.get(name, '')}",
                    )
                    self.assertEqual(rules - {"V2.2b"}, set(), deck)


if __name__ == "__main__":
    unittest.main()
