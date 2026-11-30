# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Boundary and scope fixtures for optional SKY130 guideline readings."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

import gdstk

from third_party.drc import decks_pb2, report_pb2, rules_pb2, runner
from third_party.drc.resources import Resources, configuration
from third_party.drc.sky130A import fixtures as f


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

    def report(self, cell: gdstk.Cell) -> report_pb2.Report:
        self.serial += 1
        gds = self.directory / f"{self.serial}.gds"
        f.write(gds, cell)
        return runner.check(
            self.config,
            gds,
            "fixture",
            self.directory / str(self.serial),
            self.resources,
        )

    def assert_finding(
        self,
        cell: gdstk.Cell,
        name: str,
        found: bool,
        extra: tuple[str, ...] = (),
    ) -> None:
        result = self.report(cell)
        names = {rule.name for rule in result.decks[0].rules if rule.violations}
        expected = ({name} if found else set()) | set(extra)
        self.assertEqual(names, expected, name)
        rule = next(rule for rule in result.decks[0].rules if rule.name == name)
        self.assertEqual(rule.kind, rules_pb2.guideline)
        self.assertTrue(rule.purposes)
        self.assertTrue(rule.title)
        self.assertTrue(rule.guideline and name.startswith(rule.guideline))

    def test_m23c(self) -> None:
        for gap, found in ((0.140, True), (0.145, True), (0.150, False)):
            self.assert_finding(f.floating_m2_gap(gap), "m2.3c", found, ("x.18_via",))

    def test_x18_redundant_cuts(self) -> None:
        for count in (1, 2):
            cell = gdstk.Cell("redundant_cut")
            f.box(cell, "li", (-0.2, -0.2, 1.2, 0.6))
            f.box(cell, "m1", (-0.2, -0.2, 1.2, 0.6))
            for index in range(count):
                x = index * 0.5
                f.box(cell, "mcon", (x, 0, x + 0.17, 0.17))
            self.assert_finding(cell, "x.18_mcon", count == 1)
        cell = gdstk.Cell("core_cut")
        f.box(cell, "li", (-0.2, -0.2, 1.2, 0.6))
        f.box(cell, "m1", (-0.2, -0.2, 1.2, 0.6))
        f.box(cell, "mcon", (0, 0, 0.17, 0.17))
        f.box(cell, "core", (-0.3, -0.3, 1.3, 0.7))
        self.assert_finding(cell, "x.18_mcon", False)
        no_room = gdstk.Cell("no_room")
        f.box(no_room, "li", (-0.08, -0.08, 0.25, 0.25))
        f.box(no_room, "m1", (-0.08, -0.08, 0.25, 0.25))
        f.box(no_room, "mcon", (0, 0, 0.17, 0.17))
        self.assert_finding(no_room, "x.18_mcon", False)
        for cut, lower, upper, size in (
            ("via", "m1", "m2", 0.15),
            ("via2", "m2", "m3", 0.20),
            ("via3", "m3", "m4", 0.20),
            ("via4", "m4", "m5", 0.80),
        ):
            cell = gdstk.Cell("via_redundancy")
            for metal in (lower, upper):
                f.box(cell, metal, (-0.3, -0.3, 2, 2))
            f.box(cell, cut, (0, 0, size, size))
            self.assert_finding(cell, f"x.18_{cut}", True)

    def test_stacked_redundant_cuts(self) -> None:
        cell = gdstk.Cell("stacked_redundant_cuts")
        for layer in ("m1", "m2", "m3"):
            f.box(cell, layer, (-0.3, -0.3, 1.3, 0.7))
        f.box(cell, "via", (0, 0, 0.15, 0.15))
        f.box(cell, "via2", (0.05, 0, 0.25, 0.20))
        result = self.report(cell)
        found = {
            rule.name: len(rule.violations)
            for rule in result.decks[0].rules
            if rule.violations
        }
        self.assertEqual(found, {"x.18_via": 1, "x.18_via2": 1})

    def test_substrate_cut(self) -> None:
        for cutoff, found in ((0.5, True), (1.5, False)):
            cell = gdstk.Cell("substrate_cut")
            f.box(cell, "tap", (0, 0, 1, 1))
            f.box(cell, "psdm", (-0.1, -0.1, 1.1, 1.1))
            f.box(cell, "areaid_st", (-0.1, -0.1, cutoff, 1.1))
            self.assert_finding(cell, "x.23f", found)

    def test_precision_routing(self) -> None:
        for intruder in ("diff", "tap", "m2", "m3", "m4", "m5"):
            for overlap in (True, False):
                cell = gdstk.Cell("precision_routing")
                f.box(cell, "poly", (0, 0, 2, 1))
                f.box(cell, "res", (0, 0, 2, 1))
                f.box(cell, "urpm", (0, 0, 2, 1))
                f.box(
                    cell, intruder, (0.5 if overlap else 3, 0, 1 if overlap else 4, 1)
                )
                self.assert_finding(cell, f"PRECISION_ROUTING_{intruder}", overlap)
        both = gdstk.Cell("precision_two_intruders")
        for layer in ("poly", "res", "urpm"):
            f.box(both, layer, (0, 0, 2, 1))
        for layer in ("m2", "m3"):
            f.box(both, layer, (0.5, 0, 1, 1))
        result = self.report(both)
        found = {
            rule.name: len(rule.violations)
            for rule in result.decks[0].rules
            if rule.violations
        }
        self.assertEqual(found, {"PRECISION_ROUTING_m2": 1, "PRECISION_ROUTING_m3": 1})

    def test_precision_routing_touch_and_abutting_layers(self) -> None:
        for touch in (True, False):
            cell = gdstk.Cell("precision_layer_identity")
            for layer in ("poly", "res", "urpm"):
                f.box(cell, layer, (0, 0, 2, 1))
            if touch:
                # m3 touches the body and m2 intrusion at its right edge.
                f.box(cell, "m2", (1.5, 0.2, 2, 0.8))
                f.box(cell, "m3", (2, 0.2, 2.5, 0.8))
                expected = {"PRECISION_ROUTING_m2": (1500, 200, 2000, 800)}
            else:
                # The two intrusions abut within the body.
                f.box(cell, "m2", (0.25, 0.1, 0.75, 0.9))
                f.box(cell, "m3", (0.75, 0.1, 1.25, 0.9))
                expected = {
                    "PRECISION_ROUTING_m2": (250, 100, 750, 900),
                    "PRECISION_ROUTING_m3": (750, 100, 1250, 900),
                }
            result = self.report(cell)
            actual = {
                rule.name: (
                    place.bounds_nm.x0,
                    place.bounds_nm.y0,
                    place.bounds_nm.x1,
                    place.bounds_nm.y1,
                )
                for rule in result.decks[0].rules
                for violation in rule.violations
                for place in violation.places
            }
            self.assertEqual(actual, expected)


if __name__ == "__main__":
    unittest.main()
