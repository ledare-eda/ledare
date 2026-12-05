# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""DRC of shapes of one net that meet at a corner (corner_cases.py), on
each routing conductor of a PDK: the PDK's decks find, on each layer, the
rules of the kinds that corner_cases.py lists for the case, a width inside
the metal or a space outside it, and no others. That the crate
`connectivity`'s `cornered` finds those kinds, and `notch_sites`, which
`finish` runs, names each, conductor by conductor, is the crate's own test
(finish/connectivity_tests.rs's
`every_routing_conductors_corners_by_the_decks_kinds`)."""

from __future__ import annotations

import os
import sys
import tempfile
import unittest
from pathlib import Path

from ledare.layout import corner_cases, gds
from ledare.layout.cell import Cell
from ledare.layout.tech import Tech
from ledare.pdk import testing as pdk_testing
from ledare.toolbox.drc import drc_check

PDK = ""

# Each deck rule that a case can break, by the layer and the kind of check.
_RULES = {
    "gf180mcuD": {
        **{
            (f"m{k}", kind): f"M{k}.{rule}"
            for k in range(1, 5)
            for kind, rule in (("width", "1"), ("space", "2a"))
        },
        ("m5", "width"): "MT.1",
        ("m5", "space"): "MT.2a",
    },
    "sky130A": {
        ("li", "width"): "li.1",
        ("li", "space"): "li.3",
        **{
            (f"m{k}", kind): f"m{k}.{rule}"
            for k in range(1, 6)
            for kind, rule in (("width", "1"), ("space", "2"))
        },
    },
}


class CornerCheckTest(unittest.TestCase):
    def test_the_decks_find_the_kinds_of_each_case(self) -> None:
        pdk = pdk_testing.load(PDK)
        tech = Tech(pdk)
        root = Path(os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp())
        layers = list(tech.conductors)
        rules = _RULES[PDK]
        for name, (_, kinds) in corner_cases.CASES.items():
            with self.subTest(case=name):
                # Each layer's shapes far from the others'.
                cell = Cell(name)
                for k, layer in enumerate(layers):
                    for shape in corner_cases.shapes(tech, name, layer, k * 40_000):
                        cell.add(shape.layer, shape.rect, shape.net)
                directory = root / name
                directory.mkdir(parents=True, exist_ok=True)
                drawing = directory / "layout.gds"
                gds.write(cell, tech, drawing)
                drc = drc_check.drc_report(pdk, drawing, directory / "drc")
                broken = {
                    rule.name
                    for deck in drc.decks
                    for rule in deck.rules
                    if rule.violations
                }
                expected = {(layer, kind) for layer in layers for kind in kinds}
                self.assertEqual(broken, {rules[key] for key in expected})


if __name__ == "__main__":
    PDK = sys.argv[1]
    del sys.argv[1:2]
    unittest.main()
