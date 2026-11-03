"""Boundary and scope fixtures for optional SKY130 guideline readings."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

import gdstk

from ic.drc import decks_pb2, rules_pb2, runner
from ic.drc.resources import Resources, configuration
from ic.drc.sky130A import fixtures as f


class GuidelineTest(unittest.TestCase):
    def setUp(self) -> None:
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.directory = Path(temporary.name)
        self.serial = 0
        full = configuration("sky130A")
        deck = next(deck for deck in full.decks if deck.id == "guidelines")
        self.config = decks_pb2.Decks(pdk=full.pdk, decks=[deck])
        self.resources = Resources.for_pdk(full.pdk)

    def assert_finding(
        self,
        cell: gdstk.Cell,
        name: str,
        found: bool,
        extra: tuple[str, ...] = (),
    ) -> None:
        self.serial += 1
        gds = self.directory / f"{self.serial}.gds"
        f.write(gds, cell)
        result = runner.check(
            self.config,
            gds,
            "fixture",
            self.directory / str(self.serial),
            self.resources,
        )
        names = {rule.name for rule in result.decks[0].rules if rule.violations}
        expected = ({name} if found else set()) | set(extra)
        self.assertEqual(names, expected, name)
        rule = next(rule for rule in result.decks[0].rules if rule.name == name)
        self.assertEqual(rule.kind, rules_pb2.guideline)
        self.assertTrue(rule.purposes)

    def test_m23c(self) -> None:
        for gap, found in ((0.140, True), (0.145, True), (0.150, False)):
            self.assert_finding(f.floating_m2_gap(gap), "m2.3c", found, ("x.18",))

    def test_x18_redundant_cuts(self) -> None:
        for count in (1, 2):
            cell = gdstk.Cell("redundant_cut")
            f.box(cell, "li", (-0.2, -0.2, 1.2, 0.6))
            f.box(cell, "m1", (-0.2, -0.2, 1.2, 0.6))
            for index in range(count):
                x = index * 0.5
                f.box(cell, "mcon", (x, 0, x + 0.17, 0.17))
            self.assert_finding(cell, "x.18", count == 1)
        cell = gdstk.Cell("core_cut")
        f.box(cell, "li", (-0.2, -0.2, 1.2, 0.6))
        f.box(cell, "m1", (-0.2, -0.2, 1.2, 0.6))
        f.box(cell, "mcon", (0, 0, 0.17, 0.17))
        f.box(cell, "core", (-0.3, -0.3, 1.3, 0.7))
        self.assert_finding(cell, "x.18", False)
        no_room = gdstk.Cell("no_room")
        f.box(no_room, "li", (-0.08, -0.08, 0.25, 0.25))
        f.box(no_room, "m1", (-0.08, -0.08, 0.25, 0.25))
        f.box(no_room, "mcon", (0, 0, 0.17, 0.17))
        self.assert_finding(no_room, "x.18", False)

    def test_substrate_cut(self) -> None:
        for cutoff, found in ((0.5, True), (1.5, False)):
            cell = gdstk.Cell("substrate_cut")
            f.box(cell, "tap", (0, 0, 1, 1))
            f.box(cell, "psdm", (-0.1, -0.1, 1.1, 1.1))
            f.box(cell, "areaid_st", (-0.1, -0.1, cutoff, 1.1))
            self.assert_finding(cell, "x.23f", found)

    def test_precision_routing(self) -> None:
        for overlap in (True, False):
            cell = gdstk.Cell("precision_routing")
            f.box(cell, "poly", (0, 0, 2, 1))
            f.box(cell, "res", (0, 0, 2, 1))
            f.box(cell, "urpm", (0, 0, 2, 1))
            f.box(cell, "m2", (0.5 if overlap else 3, 0, 1 if overlap else 4, 1))
            self.assert_finding(cell, "PRECISION_ROUTING", overlap)


if __name__ == "__main__":
    unittest.main()
