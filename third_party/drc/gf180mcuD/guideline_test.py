# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Published-figure boundaries in the separate GF guideline deck."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

import gdstk

from third_party.drc import decks_pb2, report_pb2, rules_pb2, runner
from third_party.drc.gf180mcuD import fixtures as f
from third_party.drc.gf180mcuD import pdk_resources


class GuidelineTest(unittest.TestCase):
    def setUp(self) -> None:
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.directory = Path(temporary.name)
        self.serial = 0
        full = pdk_resources.configuration()
        deck = next(deck for deck in full.decks if deck.id == "guidelines")
        self.config = decks_pb2.Decks(pdk=full.pdk, decks=[deck])
        self.resources = pdk_resources.resources()

    def report(self, cell: gdstk.Cell, rotation: int = 0) -> report_pb2.Report:
        self.serial += 1
        gds = self.directory / f"{self.serial}.gds"
        f.write(gds, cell, rotation=rotation)
        return runner.check(
            self.config,
            gds,
            "fixture",
            self.directory / str(self.serial),
            self.resources,
        )

    def assert_finding(
        self, cell: gdstk.Cell, name: str, broken: bool, rotation: int = 0
    ) -> None:
        result = self.report(cell, rotation=rotation)
        found = {rule.name for rule in result.decks[0].rules if rule.violations}
        self.assertEqual(found, {name} if broken else set(), name)
        rule = next(rule for rule in result.decks[0].rules if rule.name == name)
        self.assertEqual(rule.kind, rules_pb2.guideline)
        self.assertTrue(rule.purposes)
        self.assertTrue(rule.title)
        self.assertTrue(rule.guideline and name.startswith(rule.guideline))

    def test_contact_enclosure(self) -> None:
        for margin, broken in ((0.115, True), (0.120, False)):
            cell = gdstk.Cell("contact_enclosure")
            f.box(cell, "contact", (0, 0, 0.22, 0.22))
            f.box(cell, "m1", (-margin, -margin, 0.22 + margin, 0.22 + margin))
            f.box(cell, "poly", (-0.3, -0.3, 0.52, 0.52))
            self.assert_finding(cell, "CO.6iii", broken)

    def test_pl3b_compound_comp(self) -> None:
        for space, connected, broken in (
            (0.255, True, True),
            (0.260, True, False),
            (0.255, False, False),
        ):
            result = self.report(f.compound_gate_pair(space, connected))
            found = {rule.name for rule in result.decks[0].rules if rule.violations}
            self.assertEqual("PL.3b_LV" in found, broken)

    def test_pl3b_field_slot(self) -> None:
        for medium_voltage in (False, True):
            result = self.report(f.pl3b_field_slot(medium_voltage))
            found = {rule.name for rule in result.decks[0].rules if rule.violations}
            self.assertNotIn("PL.3b_MV" if medium_voltage else "PL.3b_LV", found)

    def test_pl3b_compound_mv_boundary(self) -> None:
        for space, broken in ((0.395, True), (0.400, False)):
            cell = f.compound_gate_pair(space)
            f.box(cell, "dualgate", (-0.4, -0.4, 3.4, 1.4))
            result = self.report(cell)
            found = {rule.name for rule in result.decks[0].rules if rule.violations}
            self.assertEqual("PL.3b_MV" in found, broken)

    def test_sh3_end_width_invariance(self) -> None:
        for width in (0.4, 0.6):
            result = self.report(f.sh3_review("end_width", width))
            found = {rule.name for rule in result.decks[0].rules if rule.violations}
            self.assertNotIn("SH.3", found)

    def test_sh3_step_place(self) -> None:
        """SH.3's figure has its step under the gate, at no stated distance."""
        for kind, broken in (
            ("offset", True),
            ("edge_step", True),
            ("edge_step_turned", True),
            ("near_step", False),
            ("near_step_turned", False),
            ("far_step", False),
            ("shared_step", False),
            ("end", False),
            ("control", False),
        ):
            with self.subTest(kind=kind):
                result = self.report(f.sh3_review(kind))
                found = {rule.name for rule in result.decks[0].rules if rule.violations}
                self.assertEqual("SH.3" in found, broken)

    def test_sh7_one_arm(self) -> None:
        result = self.report(f.sh7_one_arm())
        found = {rule.name for rule in result.decks[0].rules if rule.violations}
        self.assertNotIn("SH.7", found)
        self.assertIn("SH.6", found)

    def test_sh8_minimum_tab_cap(self) -> None:
        for width, broken in (
            (0.400, True),
            (0.495, True),
            (0.505, False),
            (0.600, False),
        ):
            result = self.report(f.sh8_tab(width))
            found = {rule.name for rule in result.decks[0].rules if rule.violations}
            self.assertEqual("SH.8" in found, broken, width)
        big = f.sh8_tab(4, 10)
        result = self.report(big)
        found = {rule.name for rule in result.decks[0].rules if rule.violations}
        self.assertNotIn("SH.8", found)

        result = self.report(f.sh8_long_thin_tab())
        found = {rule.name for rule in result.decks[0].rules if rule.violations}
        self.assertNotIn("SH.8", found)

    def test_sh9_type_c_contact_column(self) -> None:
        for partial in (True, False):
            result = self.report(f.sh9_contact_column(partial))
            found = {rule.name for rule in result.decks[0].rules if rule.violations}
            self.assertEqual("SH.9" in found, partial)

    def test_sh9_types_a_b_contact_step(self) -> None:
        result = self.report(f.sh9_contact_step())
        found = {rule.name for rule in result.decks[0].rules if rule.violations}
        self.assertIn("SH.9", found)

    def test_sh7_open_transistor_loop(self) -> None:
        for three_gates in (False, True):
            result = self.report(f.open_transistor_loop(three_gates))
            found = {rule.name for rule in result.decks[0].rules if rule.violations}
            self.assertEqual("SH.7" in found, three_gates)
            self.assertIn("SH.6", found)

    def test_sh8_wider_appendix(self) -> None:
        for on_tab in (False, True):
            result = self.report(f.wide_comp_tab(on_tab))
            found = {rule.name for rule in result.decks[0].rules if rule.violations}
            self.assertEqual("SH.8" in found, on_tab)

    def test_dmf5_wide_line(self) -> None:
        for draw, threshold, name in (
            (f.wide_via_line, 0.520, "DMF.5_Via1_Metal1"),
            (f.wide_poly_contact_line, 0.440, "DMF.5_Contact_Poly2"),
        ):
            with self.subTest(name=name):
                for width, excess, broken in (
                    (threshold, 0.055, True),
                    (threshold, 0.070, False),
                    (threshold + 0.005, 0.055, False),
                ):
                    result = self.report(draw(width, excess))
                    found = {
                        rule.name for rule in result.decks[0].rules if rule.violations
                    }
                    self.assertEqual(name in found, broken)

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

    def test_sh5_gate_bend(self) -> None:
        """The pictured 45 degree bend is found inside active only."""
        result = self.report(f.accuracy_gate(True))
        found = {rule.name for rule in result.decks[0].rules if rule.violations}
        self.assertEqual(found, {"SH.4", "SH.5"})
        rule = next(rule for rule in result.decks[0].rules if rule.name == "SH.5")
        self.assertEqual(rule.kind, rules_pb2.guideline)
        self.assertTrue(rule.purposes)
        self.assert_finding(f.accuracy_gate(False), "SH.5", False)
        self.assert_finding(f.accuracy_gate(True, memory=True), "SH.5", False)
        self.assert_finding(f.accuracy_gate(True, bend_outside=True), "SH.5", False)

    def test_sh5_memory_mark_exceptions(self) -> None:
        """Each memory mark exempts the same bend flagged without a mark."""
        result = self.report(f.accuracy_gate(True))
        rule = next(item for item in result.decks[0].rules if item.name == "SH.5")
        self.assertTrue(rule.violations)
        for mark in (
            "otp_mk",
            "mtpmark",
            "neo_ee_mk",
            "efuse_mk",
            "ymtp_mk",
            "mcell_feol_mk",
        ):
            with self.subTest(mark=mark):
                self.assert_finding(
                    f.accuracy_gate(True, memory=True, memory_mark=mark),
                    "SH.5",
                    False,
                )

    def test_sh3_sh4_sh6_memory_mark_exceptions(self) -> None:
        """Every named memory mark exempts the SH.3/4/6 patterns."""
        for mark in (
            "otp_mk",
            "mtpmark",
            "neo_ee_mk",
            "efuse_mk",
            "ymtp_mk",
            "mcell_feol_mk",
        ):
            for rule in ("SH.3", "SH.4", "SH.6"):
                cell = f.comp_u(0.995) if rule == "SH.6" else f.shape_guideline(rule)
                bounds = cell.bounding_box()
                assert bounds is not None
                (x0, y0), (x1, y1) = bounds
                f.box(cell, mark, (x0 - 1, y0 - 1, x1 + 1, y1 + 1))
                self.assert_finding(cell, rule, False)

    def test_dmf1_bus_turns(self) -> None:
        """Each metal's two-line boundary differs from one and mitered turns."""
        for level in range(1, 6):
            name = f"DMF.1_Metal{level}"
            self.assert_finding(f.bus_turns(level, True), name, True)
            self.assert_finding(f.bus_turns(level, False), name, False)
            self.assert_finding(f.bus_turns(level, True, count=2), name, True)
            self.assert_finding(f.bus_turns(level, False, count=2), name, False)
            self.assert_finding(f.bus_turns(level, True, count=1), name, False)

    def test_dmf1_separate_rectangles_and_unequal_pitch(self) -> None:
        """Merged touching rectangles and unequal-pitch isolated lines count."""
        for level in range(1, 6):
            name = f"DMF.1_Metal{level}"
            self.assert_finding(
                f.bus_turns(level, True, count=2, split=True), name, True
            )
            self.assert_finding(
                f.bus_turns(level, True, unequal_pitch=True), name, True
            )

    def test_dmf1_neighbours_and_unblocked_arms(self) -> None:
        """A bus pair faces along both arms without intervening metal."""
        for level in range(1, 6):
            name = f"DMF.1_Metal{level}"
            for form in ("pair", "opposite_third"):
                self.assert_finding(f.bus_turn_probe(level, form), name, True)
            for form in (
                "opposite_pair",
                "small_inside",
                "corner_overlap",
                "blocked",
            ):
                self.assert_finding(f.bus_turn_probe(level, form), name, False)

    def test_dmf1_each_multi_turn_corner(self) -> None:
        """Both corners of each U or Z line report at the two-line edge."""
        for level in range(1, 6):
            name = f"DMF.1_Metal{level}"
            for z_turn in (True, False):
                result = self.report(f.multi_turn_bus(level, 2, z_turn=z_turn))
                rule = next(item for item in result.decks[0].rules if item.name == name)
                self.assertEqual(len(rule.violations), 4)
                self.assert_finding(
                    f.multi_turn_bus(level, 1, z_turn=z_turn), name, False
                )

    def test_dfm11_dense_gate_pair(self) -> None:
        """The pictured wider/closer choice differs from the better one."""
        for wrong in (True, False):
            result = self.report(f.dense_gate_pair(wrong))
            rule = next(item for item in result.decks[0].rules if item.name == "DFM.11")
            self.assertEqual(bool(rule.violations), wrong)
            self.assertEqual(rule.kind, rules_pb2.guideline)
            self.assertTrue(rule.purposes)

    def test_dfm11_three_jogged_gates_and_orientation(self) -> None:
        """The adjacent closer pair is found among three gates in both axes."""
        for rotation in (0, 90):
            for wrong in (True, False):
                result = self.report(
                    f.dense_gate_pair(wrong, extra_gate=True), rotation
                )
                rule = next(
                    item for item in result.decks[0].rules if item.name == "DFM.11"
                )
                self.assertEqual(bool(rule.violations), wrong)

    def test_dfm11_stepped_active_straight_gates(self) -> None:
        """A 5 nm gap reversal crosses equality on stepped COMP in both axes."""
        for rotation in (0, 90):
            self.assert_finding(f.stepped_gate_pairs(0.995), "DFM.11", True, rotation)
            self.assert_finding(f.stepped_gate_pairs(1.000), "DFM.11", False, rotation)

    def test_dfm11_constant_width_jogs(self) -> None:
        """A 45-degree jog keeps its gate width at both slanted edges."""
        for rotation in (0, 90):
            for wrong in (True, False):
                result = self.report(
                    f.dense_gate_pair(wrong, constant_width=True), rotation
                )
                rule = next(
                    item for item in result.decks[0].rules if item.name == "DFM.11"
                )
                self.assertEqual(bool(rule.violations), wrong)

    def test_dfm11_stepped_heads_and_both_edges(self) -> None:
        """Outside-COMP Poly2 heads and an eight-vertex width step count."""
        for rotation in (0, 90):
            for form in ({"heads": True}, {"both_edges": True}):
                self.assert_finding(
                    f.stepped_gate_pairs(0.995, **form), "DFM.11", True, rotation
                )
                self.assert_finding(
                    f.stepped_gate_pairs(1.000, **form), "DFM.11", False, rotation
                )

    def test_dfm11_separate_comp_gate_pair(self) -> None:
        """One gate pair crossing two separate transistor widths is compared."""
        for rotation in (0, 90):
            for wrong in (True, False):
                self.assert_finding(
                    f.separate_comp_gate_pair(wrong), "DFM.11", wrong, rotation
                )

    def test_dfm11_cmos_separate_comp_gate_pair(self) -> None:
        """N and P COMP widths compare, with equal gaps as the control."""
        for rotation in (0, 90):
            self.assert_finding(
                f.separate_comp_gate_pair(True, cmos=True),
                "DFM.11",
                True,
                rotation,
            )
            self.assert_finding(
                f.separate_comp_gate_pair(False, cmos=True, equal_gap=True),
                "DFM.11",
                False,
                rotation,
            )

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
        for cut, lower, upper, size, name in (
            ("contact", "comp", "m1", 0.22, "DMF.3_Contact_COMP"),
            ("contact", "poly", "m1", 0.22, "DMF.3_Contact_Poly2"),
            ("via1", "m1", "m2", 0.26, "DMF.3_Via1"),
            ("via2", "m2", "m3", 0.26, "DMF.3_Via2"),
            ("via3", "m3", "m4", 0.26, "DMF.3_Via3"),
            ("via4", "m4", "m5", 0.26, "DMF.3_Via4"),
        ):
            for count in (1, 2):
                cell = gdstk.Cell("redundant_cuts")
                for layer in (lower, upper):
                    f.box(cell, layer, (-0.2, -0.2, 1.2, 0.6))
                for index in range(count):
                    x = index * 0.6
                    f.box(cell, cut, (x, 0, x + size, size))
                self.assert_finding(cell, name, count == 1)
            no_room = gdstk.Cell("no_room")
            for layer in (lower, upper):
                f.box(no_room, layer, (-0.12, -0.12, size + 0.12, size + 0.12))
            f.box(no_room, cut, (0, 0, size, size))
            self.assert_finding(no_room, name, False)

        both = gdstk.Cell("two_contact_landings")
        for x, landing in ((0, "comp"), (2, "poly")):
            f.box(both, landing, (x - 0.2, -0.2, x + 1.2, 0.6))
            f.box(both, "m1", (x - 0.2, -0.2, x + 1.2, 0.6))
            f.box(both, "contact", (x, 0, x + 0.22, 0.22))
        result = self.report(both)
        found = {rule.name for rule in result.decks[0].rules if rule.violations}
        self.assertEqual(found, {"DMF.3_Contact_COMP", "DMF.3_Contact_Poly2"})

    def test_stacked_redundant_cuts(self) -> None:
        cell = gdstk.Cell("stacked_redundant_cuts")
        for layer in ("m1", "m2", "m3"):
            f.box(cell, layer, (-0.3, -0.3, 1.3, 0.7))
        f.box(cell, "via1", (0, 0, 0.26, 0.26))
        f.box(cell, "via2", (0.07, 0, 0.33, 0.26))
        result = self.report(cell)
        found = {
            rule.name: len(rule.violations)
            for rule in result.decks[0].rules
            if rule.violations
        }
        self.assertEqual(found, {"DMF.3_Via1": 1, "DMF.3_Via2": 1})

    def test_each_dmf5_via_landing(self) -> None:
        metals = ("m1", "m2", "m3", "m4", "m5")
        for level in range(1, 5):
            lower, upper = metals[level - 1 : level + 1]
            for end_layer, other_layer, side in (
                (lower, upper, 3),
                (upper, lower, 4),
            ):
                cell = gdstk.Cell("via_end_landing")
                f.box(cell, end_layer, (0, 0, 0.4, 0.75))
                f.box(cell, end_layer, (0, 0.3, 0.4, 0.92))
                f.box(cell, other_layer, (-0.4, 0.3, 0.8, 1.2))
                f.box(cell, f"via{level}", (0.07, 0.60, 0.33, 0.86))
                result = self.report(cell)
                found = {
                    rule.name: len(rule.violations)
                    for rule in result.decks[0].rules
                    if rule.violations
                }
                self.assertEqual(
                    found,
                    {
                        f"DMF.5_Via{level}_Metal{level if side == 3 else level + 1}": 1,
                        f"V{level}.{side}iii": 1,
                    },
                )

    def test_stacked_via_end_landings(self) -> None:
        cell = f.via_line(1)
        f.box(cell, "m3", (0, 0, 0.4, 0.75))
        f.box(cell, "m3", (0, 0.3, 0.4, 0.92))
        f.box(cell, "via2", (0.07, 0.60, 0.33, 0.86))
        result = self.report(cell)
        found = {
            rule.name: len(rule.violations)
            for rule in result.decks[0].rules
            if rule.violations
        }
        self.assertEqual(
            found,
            {
                "DMF.5_Via1_Metal1": 1,
                "DMF.5_Via2_Metal3": 1,
                "V1.3iii": 1,
                "V2.4iii": 1,
            },
        )

    def test_acute_and_curved_shapes(self) -> None:
        acute = gdstk.Cell("acute")
        acute.add(gdstk.Polygon([(0, 0), (2, 0), (0.3, 2)], layer=22))
        self.assert_finding(acute, "SH.2_COMP", True)
        rectangle = gdstk.Cell("rectangle")
        f.box(rectangle, "comp", (0, 0, 2, 2))
        self.assert_finding(rectangle, "SH.2_COMP", False)
        circle = gdstk.Cell("circle")
        circle.add(gdstk.ellipse((1, 1), 1, tolerance=0.05, layer=22))
        self.assert_finding(circle, "SH.1_COMP", True)
        marked = gdstk.Cell("marked_circle")
        marked.add(gdstk.ellipse((1, 1), 1, tolerance=0.05, layer=34))
        f.box(marked, "ind_mk", (-0.1, -0.1, 2.1, 2.1))
        self.assert_finding(marked, "SH.1_Metal1", False)
        for layer in ("poly", "m1", "m2", "m3", "m4", "m5"):
            number, datatype = f.LAYERS[layer]
            curved = gdstk.Cell("curved_layer")
            curved.add(
                gdstk.ellipse(
                    (1, 1), 1, tolerance=0.05, layer=number, datatype=datatype
                )
            )
            name = "Poly2" if layer == "poly" else f"Metal{layer[1:]}"
            self.assert_finding(curved, f"SH.1_{name}", True)
            sharp = gdstk.Cell("sharp_layer")
            sharp.add(
                gdstk.Polygon(
                    [(0, 0), (2, 0), (0.3, 2)], layer=number, datatype=datatype
                )
            )
            self.assert_finding(sharp, f"SH.2_{name}", True)

    def test_metal_minimum_margin(self) -> None:
        for layer, width, gap in (
            ("m1", 0.230, 0.230),
            ("m2", 0.280, 0.280),
            ("m3", 0.280, 0.280),
            ("m4", 0.280, 0.280),
            ("m5", 0.440, 0.460),
        ):
            name = f"DFM.2_Metal{layer[1:]}"
            for extra, found in ((0, True), (0.005, False)):
                cell = gdstk.Cell("metal_minimum")
                size = width + extra
                space = gap + extra
                f.box(cell, layer, (0, 0, size, 2))
                f.box(cell, layer, (size + space, 0, 2 * size + space, 2))
                self.assert_finding(cell, name, found)
            blocked = gdstk.Cell("blocked_metal_pair")
            f.box(blocked, layer, (0, 0, width, 2))
            f.box(blocked, layer, (width + gap, 0, 2 * width + gap, 2))
            f.box(
                blocked,
                layer,
                (2 * width + 2 * gap, 0, 3 * width + 2 * gap, 2),
            )
            self.assert_finding(blocked, name, False)
            # An L-shaped obstacle wrapping over the pair still blocks the
            # outside corridor at minimum spacing and clears it one grid step
            # farther out.
            for clearance, found in ((gap, False), (gap + 0.005, True)):
                wrapped = gdstk.Cell("wrapped_obstacle")
                f.box(wrapped, layer, (0, 0, width, 2))
                f.box(wrapped, layer, (width + gap, 0, 2 * width + gap, 2))
                f.box(wrapped, layer, (-clearance - width, 0, -clearance, 2 + gap))
                f.box(
                    wrapped,
                    layer,
                    (-clearance - width, 2 + gap, width, 2 + gap + width),
                )
                self.assert_finding(wrapped, name, found)
            isolated = gdstk.Cell("isolated")
            f.box(isolated, layer, (0, 0, width, 0.6))
            self.assert_finding(isolated, name, False)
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
            self.assert_finding(notch, name, False)
            # Same-polygon notch drawn as abutting rectangles merges into one
            # body and stays excluded rather than reading as two parallel lines.
            rect_notch = gdstk.Cell("rect_notch")
            f.box(rect_notch, layer, (0, 0, 2 * width + gap, 0.5))
            f.box(rect_notch, layer, (0, 0.5, width, 2.5))
            f.box(rect_notch, layer, (width + gap, 0.5, 2 * width + gap, 2.5))
            self.assert_finding(rect_notch, name, False)
            # Lines widened by abutting or overlapping strips merge before width
            # and outside-clearance checks.
            for overlap in (0.0, 0.005):
                widened = gdstk.Cell("widened_strips")
                f.box(widened, layer, (0, 0, width, 2))
                f.box(widened, layer, (-0.005, 0, overlap, 2))
                f.box(widened, layer, (width + gap, 0, 2 * width + gap, 2))
                f.box(
                    widened,
                    layer,
                    (2 * width + gap - overlap, 0, 2 * width + gap + 0.005, 2),
                )
                self.assert_finding(widened, name, False)
            # One widened line (with an abutting outside strip) beside one
            # minimum-width line still reports when both outsides have room.
            one_widened = gdstk.Cell("one_widened_strip")
            f.box(one_widened, layer, (0, 0, width, 2))
            f.box(one_widened, layer, (-0.005, 0, 0, 2))
            f.box(one_widened, layer, (width + gap, 0, 2 * width + gap, 2))
            self.assert_finding(one_widened, name, True)


if __name__ == "__main__":
    unittest.main()
