"""Published-figure boundaries in the separate GF guideline deck."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

import gdstk

from ic.drc import decks_pb2, rules_pb2, runner
from ic.drc.gf180mcuD import fixtures as f
from ic.drc.resources import Resources, configuration


class GuidelineTest(unittest.TestCase):
    def setUp(self) -> None:
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.directory = Path(temporary.name)
        self.serial = 0
        full = configuration("gf180mcuD")
        deck = next(deck for deck in full.decks if deck.id == "guidelines")
        self.config = decks_pb2.Decks(pdk=full.pdk, decks=[deck])
        self.resources = Resources.for_pdk(full.pdk)

    def assert_finding(self, cell: gdstk.Cell, name: str, broken: bool) -> None:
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
        found = {rule.name for rule in result.decks[0].rules if rule.violations}
        self.assertEqual(found, {name} if broken else set(), name)
        rule = next(rule for rule in result.decks[0].rules if rule.name == name)
        self.assertEqual(rule.kind, rules_pb2.guideline)
        self.assertTrue(rule.purposes)

    def test_contact_enclosure(self) -> None:
        for margin, broken in ((0.115, True), (0.120, False)):
            cell = gdstk.Cell("contact_enclosure")
            f.box(cell, "contact", (0, 0, 0.22, 0.22))
            f.box(cell, "m1", (-margin, -margin, 0.22 + margin, 0.22 + margin))
            f.box(cell, "poly", (-0.3, -0.3, 0.52, 0.52))
            self.assert_finding(cell, "CO.6iii", broken)

    def test_via_enclosures(self) -> None:
        metals = ("m1", "m2", "m3", "m4", "m5")
        for level in range(1, 5):
            for side, suffix in ((0, "3iii"), (1, "4iii")):
                for margin, broken in ((0.115, True), (0.120, False)):
                    cell = gdstk.Cell("via_enclosure")
                    f.box(cell, f"via{level}", (0, 0, 0.26, 0.26))
                    margins = (0.200, 0.200)
                    widths = list(margins)
                    widths[side] = margin
                    for layer, width in zip(metals[level - 1 : level + 1], widths):
                        f.box(cell, layer, (-width, -width, 0.26 + width, 0.26 + width))
                    self.assert_finding(cell, f"V{level}.{suffix}", broken)

    def test_resistor_widths(self) -> None:
        for layer, name, threshold in (
            ("comp", "DF.1b", 0.300),
            ("lvpwell", "LPW.Note1", 2.000),
        ):
            for width, broken in ((threshold - 0.005, True), (threshold, False)):
                cell = gdstk.Cell("resistor_width")
                f.box(cell, layer, (0, 0, width, 3))
                f.box(cell, "res_mk", (0, 0, width, 3))
                self.assert_finding(cell, name, broken)

    def test_esd_gate_dimensions(self) -> None:
        for implant, hv, length_id, length in (
            ("nplus", False, "LVESD.3(a)", 0.300),
            ("nplus", True, "G_HVNESD.3", 0.800),
            ("pplus", True, "G_HVPESD.3", 0.700),
        ):
            for channel, broken in ((length - 0.005, True), (length, False)):
                finger = 25
                cell = gdstk.Cell("esd_gate")
                f.box(cell, "comp", (0, 0, 2, finger))
                f.box(cell, "poly", (0.5, -0.5, 0.5 + channel, finger + 0.5))
                f.box(cell, implant, (-0.1, -0.1, 2.1, finger + 0.1))
                f.box(cell, "esd_mk", (-0.2, -0.2, 2.2, finger + 0.2))
                if hv:
                    f.box(cell, "dualgate", (-0.2, -0.2, 2.2, finger + 0.2))
                self.assert_finding(cell, length_id, channel < length)

    def test_redundant_cuts(self) -> None:
        for cut, lower, upper, size in (
            ("contact", "comp", "m1", 0.22),
            ("via1", "m1", "m2", 0.26),
            ("via2", "m2", "m3", 0.26),
            ("via3", "m3", "m4", 0.26),
            ("via4", "m4", "m5", 0.26),
        ):
            for count in (1, 2):
                cell = gdstk.Cell("redundant_cuts")
                for layer in (lower, upper):
                    f.box(cell, layer, (-0.2, -0.2, 1.2, 0.6))
                for index in range(count):
                    x = index * 0.6
                    f.box(cell, cut, (x, 0, x + size, size))
                self.assert_finding(cell, "DMF.3", count == 1)
            no_room = gdstk.Cell("no_room")
            for layer in (lower, upper):
                f.box(no_room, layer, (-0.12, -0.12, size + 0.12, size + 0.12))
            f.box(no_room, cut, (0, 0, size, size))
            self.assert_finding(no_room, "DMF.3", False)

    def test_acute_and_curved_shapes(self) -> None:
        acute = gdstk.Cell("acute")
        acute.add(gdstk.Polygon([(0, 0), (2, 0), (0.3, 2)], layer=22))
        self.assert_finding(acute, "SH.2", True)
        rectangle = gdstk.Cell("rectangle")
        f.box(rectangle, "comp", (0, 0, 2, 2))
        self.assert_finding(rectangle, "SH.2", False)
        circle = gdstk.Cell("circle")
        circle.add(gdstk.ellipse((1, 1), 1, tolerance=0.05, layer=22))
        self.assert_finding(circle, "SH.1", True)
        marked = gdstk.Cell("marked_circle")
        marked.add(gdstk.ellipse((1, 1), 1, tolerance=0.05, layer=34))
        f.box(marked, "ind_mk", (-0.1, -0.1, 2.1, 2.1))
        self.assert_finding(marked, "SH.1", False)

    def test_metal_minimum_margin(self) -> None:
        for layer, width, gap in (
            ("m1", 0.230, 0.230),
            ("m2", 0.280, 0.280),
            ("m3", 0.280, 0.280),
            ("m4", 0.280, 0.280),
            ("m5", 0.440, 0.460),
        ):
            for extra, found in ((0, True), (0.005, False)):
                cell = gdstk.Cell("metal_minimum")
                size = width + extra
                space = gap + extra
                f.box(cell, layer, (0, 0, size, 2))
                f.box(cell, layer, (size + space, 0, 2 * size + space, 2))
                self.assert_finding(cell, "DFM.2", found)
            blocked = gdstk.Cell("blocked_metal_pair")
            f.box(blocked, layer, (0, 0, width, 2))
            f.box(blocked, layer, (width + gap, 0, 2 * width + gap, 2))
            f.box(
                blocked,
                layer,
                (2 * width + 2 * gap, 0, 3 * width + 2 * gap, 2),
            )
            self.assert_finding(blocked, "DFM.2", False)
            isolated = gdstk.Cell("isolated")
            f.box(isolated, layer, (0, 0, width, 0.6))
            self.assert_finding(isolated, "DFM.2", False)
            notch = gdstk.Cell("notch")
            number, datatype = f.LAYERS[layer]
            notch.add(
                gdstk.Polygon(
                    [
                        (0, 0),
                        (2, 0),
                        (2, 2),
                        (1.2, 2),
                        (1.2, 1),
                        (0.8, 1),
                        (0.8, 2),
                        (0, 2),
                    ],
                    layer=number,
                    datatype=datatype,
                )
            )
            self.assert_finding(notch, "DFM.2", False)


if __name__ == "__main__":
    unittest.main()
