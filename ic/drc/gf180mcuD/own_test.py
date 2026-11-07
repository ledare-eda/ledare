"""Per-rule fixtures for the GF180MCU gap deck."""

from __future__ import annotations

import math
import tempfile
import unittest
from pathlib import Path

import gdstk

from ic.drc import decks_pb2, report_pb2, runner
from ic.drc.gf180mcuD import fixtures as f
from ic.drc.resources import Resources, configuration
from tools.python import sharded_unittest


class OwnTest(unittest.TestCase):
    def setUp(self) -> None:
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.directory = Path(temporary.name)
        self.serial = 0

    def check(
        self,
        cell: gdstk.Cell,
        rule: str = "",
        rotation: int = 0,
        mirror: bool = False,
        pdk_error: bool = False,
        expected_pdk: tuple[str, ...] = (),
        extra_guidelines: tuple[str, ...] = (),
        extra_own: tuple[str, ...] = (),
    ) -> report_pb2.Report:
        self.serial += 1
        gds = self.directory / f"{self.serial}.gds"
        f.write(gds, cell, rotation, mirror)
        report = runner.check(
            configuration("gf180mcuD"),
            gds,
            "fixture",
            self.directory / str(self.serial),
            Resources.for_pdk("gf180mcuD"),
        )
        failures = {
            deck.configuration.id: {
                item.name or item.description for item in deck.rules if item.violations
            }
            for deck in report.decks
        }
        own = failures.pop("own")
        guidelines = failures.pop("guidelines")
        guideline_names = {
            "PL.3b_LV",
            "PL.3b_MV",
            "SH.3",
            "SH.4",
            "SH.6",
            "SH.7",
            "SH.8",
            "SH.9",
        }
        expected_guidelines = set(extra_guidelines)
        is_guideline = rule in guideline_names or rule.startswith("DMF.5_")
        if is_guideline:
            expected_guidelines.add(rule)
        self.assertEqual(guidelines, expected_guidelines, str(failures))
        self.assertEqual(
            own,
            ({rule} if rule and not is_guideline else set()) | set(extra_own),
            str(failures),
        )
        found_pdk = set().union(*failures.values()) if failures else set()
        self.assertTrue(set(expected_pdk) <= found_pdk, str(failures))
        if pdk_error or expected_pdk:
            self.assertTrue(any(failures.values()), str(failures))
        else:
            self.assertFalse(any(failures.values()), str(failures))
        return report

    def test_antenna_well_credit(self) -> None:
        """Each gate stage loses an over-limit net to the PDK Nwell credit."""
        for level in range(1, 6):
            for cut in (False, True):
                if cut and level == 5:
                    continue  # Variant D has no Via5.
                rule = f"ANT.{level + 1}" if not cut else f"ANT.{level + 8}"
                with self.subTest(rule=rule):
                    self.check(f.antenna_well_gate(level, cut, True), rule)
                    self.check(f.antenna_well_gate(level, cut, False))

    def test_antenna_mim_well_credit(self) -> None:
        """MF=15 credits a contacted junction COMP on the MIM node."""
        self.check(f.antenna_well_mim(True), "ANT.14")
        self.check(f.antenna_well_mim(False))
        self.check(f.antenna_well_mim(True, junction=True), "ANT.14")
        self.check(f.antenna_well_mim(False, junction=True))

    def test_antenna_plate_short(self) -> None:
        """Physical plates catch deficits hidden by the PDK's Via4 short."""
        for kind, rule in (("diode", "ANT.14"), ("pool", "ANT.14"), ("gate", "ANT.6")):
            guidelines = ("DMF.3_Via4",)
            if kind in ("diode", "gate"):
                guidelines += (
                    "DMF.3_Contact_COMP",
                    "DMF.3_Via1",
                    "DMF.3_Via2",
                    "DMF.3_Via3",
                )
            if kind == "gate":
                guidelines += ("DMF.3_Contact_Poly2",)
            with self.subTest(kind=kind):
                self.check(
                    f.antenna_plate_short(kind, True), rule, extra_guidelines=guidelines
                )
                self.check(
                    f.antenna_plate_short(kind, False), extra_guidelines=guidelines
                )

    def test_antenna_wrong_plate_and_duplicate(self) -> None:
        """The PDK's joined net marks the other plate; own defers."""
        pdk_name = "ANT.16_iii_ANT.14_M5_MIMB"
        report = self.check(
            f.antenna_plate_short("wrong_plate", True),
            expected_pdk=(pdk_name,),
            extra_guidelines=("DMF.3_Via4",),
        )
        pdk_places = [
            place
            for deck in report.decks
            if deck.configuration.id == "klayout_drc"
            for rule in deck.rules
            if rule.name == pdk_name
            for violation in rule.violations
            for place in violation.places
        ]
        self.assertTrue(any(place.bounds_nm.x1 >= 15000 for place in pdk_places))
        self.check(
            f.antenna_plate_short("wrong_plate", False),
            "ANT.14",
            extra_guidelines=("DMF.3_Via4",),
        )

    def test_antenna_thick_gate_credit(self) -> None:
        """MF=15 straddles the Metal1 sidewall limit on a thick gate."""
        self.check(f.antenna_well_gate(1, False, True, thick=True), "ANT.2")
        self.check(f.antenna_well_gate(1, False, False, thick=True))

    def test_antenna_thin_junction_credit(self) -> None:
        """MF=2 includes a contacted P junction as well as the N tap."""
        self.check(f.antenna_well_gate(1, False, True, junction=True), "ANT.2")
        self.check(f.antenna_well_gate(1, False, False, junction=True))

    def test_antenna_well_gate_exclusion(self) -> None:
        """An over-limit PDK net, including equality, suppresses own."""
        for place in ("above", "equal"):
            with self.subTest(place=place):
                self.check(
                    f.antenna_well_gate(1, False, True, small_well=place),
                    expected_pdk=("ANT.16_i_ANT.2",),
                )
        self.check(f.antenna_well_gate(1, False, True, small_well="below"), "ANT.2")

    def test_antenna_resistor_marked_tap(self) -> None:
        """A RES_MK tap does not join the well in the PDK net graph."""
        self.check(
            f.antenna_well_gate(1, False, True, resistive_tap=True),
            expected_pdk=("ANT.16_i_ANT.2",),
        )

    def test_antenna_res_marked_comp_credit(self) -> None:
        """Marked COMP counts, including on nets without an Nwell."""
        guidelines = ("DMF.3_Contact_COMP",)
        self.check(f.antenna_res_marked_comp(False, 900), extra_guidelines=guidelines)
        self.check(
            f.antenna_res_marked_comp(False, 1000),
            expected_pdk=("ANT.16_i_ANT.2",),
            extra_guidelines=guidelines,
        )
        self.check(f.antenna_res_marked_comp(True, 1000), extra_guidelines=guidelines)

    def test_antenna_hierarchy(self) -> None:
        """A parent Metal1 reaches one child gate and yields one marker."""
        report = self.check(f.antenna_hierarchy(True), "ANT.2")
        antenna_markers = sum(
            len(rule.violations)
            for deck in report.decks
            for rule in deck.rules
            if rule.name in ("ANT.2", "ANT.16_i_ANT.2")
        )
        self.assertEqual(antenna_markers, 1)
        self.check(f.antenna_hierarchy(False))

    def test_mt2b(self) -> None:
        """Stubbed plate pairs and a plain plate isolate the omitted case.

        The one-grid-step 595/600 nm boundary, rotations and a transformed
        child exercise the merged outline and Euclidean space operation.
        """
        for rotation in (0, 90):
            self.check(f.wide_top(0.595), "MT.2b", rotation, True)
            self.check(f.wide_top(0.600), rotation=rotation)
            self.check(f.wide_top(0.595, both_stubs=True), "MT.2b", rotation)
            self.check(f.wide_top(0.600, both_stubs=True), rotation=rotation)
        self.check(f.wide_top(0.595, stub=False), pdk_error=True)

    def test_mslot1_via_keepout(self) -> None:
        """A central via hides a 30.005 um line from the PDK morphology."""
        for level in range(1, 6):
            with self.subTest(level=level):
                self.check(f.wide_metal_via(level, 30.005), f"MSLOT{level}.1")
                self.check(f.wide_metal_via(level, 30.000))
                self.check(f.wide_metal_via(level, 30.005, False), pdk_error=True)
        for level in (1, 5):
            self.check(f.wide_metal_via(level, 30.005, jog=True), f"MSLOT{level}.1")

    def test_mslot_exemptions(self) -> None:
        """All four PDK exemption classes remove only the covered metal."""
        for kind in (
            "pad",
            "fusetop",
            "fusewindow_d",
            "ubm_peri",
            "ubm_array",
            "ubm_plate",
        ):
            with self.subTest(kind=kind):
                self.check(f.wide_metal_exempt(kind))
        report = self.check(f.wide_metal_exempt("pad", partial=True), "MSLOT5.1")
        own = next(d for d in report.decks if d.configuration.id == "own")
        marker = next(r for r in own.rules if r.name == "MSLOT5.1")
        self.assertGreaterEqual(
            min(v.places[0].bounds_nm.x0 for v in marker.violations), 7000
        )

    def test_mslot_below_and_slot(self) -> None:
        """Each below cut hides a core, while a legal slot divides it."""
        for level in range(1, 6):
            with self.subTest(level=level):
                self.check(f.wide_metal_below(level, 30.005), f"MSLOT{level}.1")
                self.check(f.wide_metal_below(level, 30.000))
        for level in range(1, 6):
            with self.subTest(slot_level=level):
                self.check(f.slotted_wide_metal(level))

    def test_pl4_partial_endcap(self) -> None:
        """DF.6 holds a gate end inside a compound COMP outline."""
        cell = f.poly_end_inside(0.220)
        poly_end = max(
            polygon.bounding_box()[1][0]
            for polygon in cell.polygons
            if (polygon.layer, polygon.datatype) == f.LAYERS["poly"]
        )
        jog_start = min(
            polygon.bounding_box()[0][0]
            for polygon in cell.polygons
            if (polygon.layer, polygon.datatype) == f.LAYERS["comp"]
            and polygon.bounding_box()[0][1] >= 2.0
        )
        self.assertLessEqual(jog_start - poly_end, 0.300 + 1e-9)
        for medium_voltage, df6, pl4 in (
            (False, "DF.6_LV", "PL.4_LV"),
            (True, "DF.6_MV", "PL.4_MV"),
        ):
            report = self.check(
                f.poly_end_inside(-0.100, medium_voltage), pdk_error=True
            )
            pdk = next(d for d in report.decks if d.configuration.id == "klayout_drc")
            self.assertIn(df6, {r.name for r in pdk.rules if r.violations})
            report = self.check(
                f.poly_end_inside(0.215, medium_voltage), pdk_error=True
            )
            pdk = next(d for d in report.decks if d.configuration.id == "klayout_drc")
            self.assertIn(pl4, {r.name for r in pdk.rules if r.violations})
            self.check(f.poly_end_inside(0.220, medium_voltage))

    def test_mt2b_narrow_l_u_ring_outlines(self) -> None:
        """L, U and ring outlines use narrow spacing; a plate uses wide."""
        for outline in ("l", "u", "ring"):
            with self.subTest(outline=outline):
                self.check(f.narrow_top_outline(outline))
        self.check(f.wide_top(0.595), "MT.2b")

    def test_mt2b_jogged_plate(self) -> None:
        """A wide core remains selected through a notch and edge jog."""
        self.check(f.jogged_wide_top(0.595), "MT.2b", 90, True)
        self.check(f.jogged_wide_top(0.600))

    def test_metal_notches(self) -> None:
        """Each drawn metal's PDK spacing output includes a U notch."""
        for layer, limit, rule in (
            ("m1", 0.230, "M1.2a"),
            ("m2", 0.280, "M2.2a"),
            ("m3", 0.280, "M3.2a"),
            ("m4", 0.280, "M4.2a"),
            ("m5", 0.460, "MT.2a"),
        ):
            report = self.check(f.notched_layer(layer, limit - 0.005), pdk_error=True)
            pdk = next(d for d in report.decks if d.configuration.id == "klayout_drc")
            self.assertIn(rule, {r.name for r in pdk.rules if r.violations})
            self.check(f.notched_layer(layer, limit))

    def test_front_end_notches(self) -> None:
        """The PDK's spacing predicates also see merged FEOL U mouths."""
        for layer, limit, rule in (
            ("nwell", 0.600, "NW.2a_LV"),
            ("comp", 0.280, "DF.3a_LV"),
            ("poly", 0.240, "PL.3a"),
            ("nplus", 0.400, "NP.2"),
            ("pplus", 0.400, "PP.2"),
            ("sab", 0.420, "SB.2"),
        ):
            extra = ("SH.6",) if layer == "comp" else ()
            report = self.check(
                f.notched_layer(layer, limit - 0.005),
                pdk_error=True,
                extra_guidelines=extra,
            )
            pdk = next(d for d in report.decks if d.configuration.id == "klayout_drc")
            self.assertIn(rule, {r.name for r in pdk.rules if r.violations})
            self.check(f.notched_layer(layer, limit), extra_guidelines=extra)

    def test_contact_notch_spacing(self) -> None:
        """An open U of legal contact squares uses CO.2a's 0.25 um gap."""
        report = self.check(f.contact_notch(0.245), pdk_error=True)
        pdk = next(d for d in report.decks if d.configuration.id == "klayout_drc")
        self.assertIn("CO.2a", {r.name for r in pdk.rules if r.violations})
        self.check(f.contact_notch(0.250))

    def test_co2b(self) -> None:
        """A 4x4 block plus a narrow row tests the PDK's cluster skip.

        The 275/280 nm boundary and a plain 4x4 block isolate this gap
        from CO.2a and from the PDK's already checked array geometry.
        """
        self.check(f.contact_array(0.275), "CO.2b", 90, True)
        self.check(f.contact_array(0.280))
        self.check(f.contact_array(0.275, tail=False), pdk_error=True)

    def test_df13(self) -> None:
        """Exact 16-12-20 geometry isolates the octagon's loose reach.

        Two off-axis LV directions and one MV direction are compared
        with an independent Euclidean calculation at and one grid
        step beyond the reach. Rotation, a transformed child and an
        axis pair exercise the candidate selector too.
        """
        for dx, dy, limit in ((16, 12, 20), (5, 19.360, 20), (12, 9, 15)):
            self.assertLessEqual(math.hypot(dx, dy), limit)
            self.assertGreater(math.hypot(dx, dy + 0.005), limit)
        for rotation in (0, 90):
            self.check(f.tap_reach(16, 13.005), "DF.13_LV", rotation, True)
            self.check(f.tap_reach(16, 13), rotation=rotation)
            self.check(f.tap_reach(12, 10.005, True), "DF.13_MV", rotation, True)
            self.check(f.tap_reach(12, 10, True), rotation=rotation)
        self.check(f.tap_reach(20, 0))
        self.check(f.tap_reach(21, 0), pdk_error=True)
        self.check(f.tap_reach(5, 20.365), "DF.13_LV")
        self.check(f.tap_reach(5, 20.360))

    def test_via2b(self) -> None:
        """A diagonal neighbour checks the PDK projection blind spot.

        The 250/255 nm component gaps have a 357.1 nm diagonal, which
        detects a one-grid-step shift of the 360 nm rule threshold.
        A 265/270 nm pair and plain arrays distinguish covered geometry.
        """
        self.assertGreater(math.hypot(0.250, 0.255), 0.355)
        self.assertLess(math.hypot(0.250, 0.255), 0.360)
        for level in range(1, 5):
            self.check(
                f.via_array(0.36, tail=False, level=level, array_space=0.27),
                f"V{level}.2b",
            )
            self.check(
                f.via_array(0.36, tail=False, level=level, array_space=0.26),
                f"V{level}.2b",
            )
            self.check(
                f.via_array(0.250, level=level, diagonal_gap_y=0.255),
                f"V{level}.2b",
                90,
                True,
            )
            self.check(f.via_array(0.265, level=level))
            self.check(f.via_array(0.250, tail=False, level=level))
            self.check(
                f.via_array(0.250, tail=False, level=level, array_space=0.355),
                pdk_error=True,
            )

    def test_via2b_narrow_clusters(self) -> None:
        """A cluster with a part under 1.86 um wide over 1.86 um or more,
        which the PDK drops whole, is left to the own deck in its 4 by 4
        cores, as CO.2b's.

        Its narrow parts' projection reaches 1860.0 um, as the PDK's
        1000 * edge_len; an integer 1860 is 1.86 um in database units,
        which finds none, so the own deck took the PDK to hold them.
        A 4 by 4 block at 0.26 um, at an arm's end or mid-arm, breaks
        the rule by its words, and only its own spaces are marked; the
        L at the array space is the control. An L of two-via arms and a
        ring of vias hold no 4 by 4 core, so they are no array.
        """
        self.check(f.via_l_cluster(0.26), "V2.2b")
        self.check(f.via_l_cluster(0.26), "V2.2b", 90, True)
        self.check(f.via_l_cluster(0.36))
        self.check(f.via_l_cluster(0.26, block=None))
        self.check(f.via_ring(0.26))
        report = self.check(f.via_l_cluster(0.26, block=6, arm=16), "V2.2b")
        places = own_places(report, "V2.2b")
        self.assertTrue(places)
        # The block's 16 vias span 3120-4940 nm by 0-1820 nm; the markers'
        # 1 nm enlargement and outward rounding reach past it by 1 nm.
        for bounds in places:
            self.assertGreaterEqual(bounds.x0, 3119)
            self.assertLessEqual(bounds.x1, 4941)
            self.assertLessEqual(bounds.y1, 1821)

    def test_via2b_narrow_neighbour(self) -> None:
        """A thin L beside an array adds no space of its own.

        Their vias grown by 0.20 um merge, but the closing parts them: the
        L stays a cluster with narrow parts and no 4 by 4 core, so its
        0.26 um spaces pass, as the L alone does. The array's neighbours
        are still held to it: a cut of the L 0.25 by 0.255 um off the
        array's corner, 0.357 um from it, is the only marker.
        """
        self.check(f.via_l_cluster(0.26, block=None))
        self.check(f.via_array_beside_l(0.26, 0.26))
        report = self.check(f.via_array_beside_l(0.25, 0.255), "V2.2b")
        places = own_places(report, "V2.2b")
        self.assertTrue(places)
        # The array's corner via ends at 2120 nm and the L's starts at
        # 2370 by 2375 nm; the L's own spaces lie past 2630 nm.
        for bounds in places:
            self.assertGreaterEqual(min(bounds.x0, bounds.y0), 1859)
            self.assertLessEqual(max(bounds.x1, bounds.y1), 2450)

    def test_pl3b(self) -> None:
        """Two gates on one COMP exercise both voltage guideline limits.

        The PDK's PL.3a covers the smaller 240 nm gap. One grid step
        below each guideline and its exact boundary distinguish this
        rule from field Poly2 or gates on separate COMP polygons.
        """
        self.check(f.gate_pair(0.255), "PL.3b_LV", 90, True)
        self.check(f.gate_pair(0.260))
        self.check(f.gate_pair(0.230), pdk_error=True)
        self.check(f.gate_pair(0.395, True), "PL.3b_MV")
        self.check(f.gate_pair(0.400, True))

    def test_df6(self) -> None:
        """Poly2 covering a COMP end bypasses the PDK edge enclosure.

        Ordinary 3.3 V and 5 V classes, a rotation and a transformed
        child exercise the end selector. A 235/240 nm end pair proves
        that the PDK's ordinary short overhang is not repeated.
        """
        self.check(f.gate_cover(), "DF.6_LV", 90, True)
        self.check(f.gate_cover(True), "DF.6_MV")
        self.check(f.gate_end(0.235), pdk_error=True)
        self.check(f.gate_end(0.240))

    def test_df6_compound_gate(self) -> None:
        """A merged L gate retains its overhang with other Poly2 present."""
        for extra_poly, split_gate in ((False, False), (True, False), (True, True)):
            self.check(
                f.gate_cover_compound(True, extra_poly, split_gate),
                "DF.6_LV",
                extra_guidelines=("SH.3",),
            )
        for extra_poly, split_gate in ((False, False), (True, False), (True, True)):
            self.check(f.gate_cover_compound(False, extra_poly, split_gate))

    def test_df6_nonrectangular_poly(self) -> None:
        """Poly2 outside COMP does not remove the clipped gate body."""
        for kind in ("fingers", "landing", "merged_poly"):
            with self.subTest(kind=kind):
                self.check(f.gate_with_poly_appendage(kind), "DF.6_LV")
                report = self.check(
                    f.gate_with_poly_appendage(kind, 0.235), pdk_error=True
                )
                pdk = next(
                    d for d in report.decks if d.configuration.id == "klayout_drc"
                )
                self.assertIn("DF.6_LV", {r.name for r in pdk.rules if r.violations})
                self.check(f.gate_with_poly_appendage(kind, 0.240))

    def test_mimtm10(self) -> None:
        """Only Via3 on the bottom plate beyond FuseTop is omitted.

        A full-size FuseTop and CAP_MK keep other MIM rules quiet;
        the moved Via3 tests the PDK's own in-top case separately.
        """
        self.check(f.mim_bottom_via(), "MIMTM.10", 90, True)
        self.check(f.mim_bottom_via(False), pdk_error=True)
        self.check(f.mim_bottom_via(disconnected=True), "MIMTM.10", pdk_error=True)
        self.check(f.mim_bottom_via(via=False))

    def test_mimtm12(self) -> None:
        """A top plate needs MIM_L_MK along one whole edge.

        The PDK deck codes no MIMTM.12; its LVS takes FuseTop for a MIM
        only where MIM_L_MK meets it, and not under a fuse mark.
        """
        for mark in ("edge", "wide", "outside", "whole"):
            with self.subTest(mark=mark):
                self.check(f.mim_length_mark(mark))
        self.check(f.mim_length_mark(), rotation=90, mirror=True)
        for mark in ("none", "short", "inset", "middle"):
            with self.subTest(mark=mark):
                self.check(f.mim_length_mark(mark), "MIMTM.12")
        self.check(f.mim_length_mark("short"), "MIMTM.12", 90, True)
        # A fuse mark takes the area that it covers out of the MIM, and no
        # more. The PDK deck reports PLFUSE over a plate, and nothing of
        # EFUSE_MK.
        for fuse, pdk_error in (("efuse_mk", False), ("plfuse", True)):
            with self.subTest(fuse=fuse):
                self.check(f.mim_length_mark("none", fuse), pdk_error=pdk_error)
                self.check(
                    f.mim_length_mark("none", fuse, "touching"),
                    "MIMTM.12",
                    pdk_error=pdk_error,
                )
                self.check(
                    f.mim_length_mark("none", fuse, "partial"),
                    "MIMTM.12",
                    pdk_error=pdk_error,
                )
                self.check(
                    f.mim_length_mark("edge", fuse, "partial"), pdk_error=pdk_error
                )

    def test_bjt_voltage_class(self) -> None:
        """An MV class marker on DRC_BJT evades the PDK's LV reading."""
        self.check(f.bjt_voltage_mark("dualgate", True), "BJT.LV", 90, True)
        self.check(f.bjt_voltage_mark("dualgate", False))
        report = self.check(
            f.bjt_voltage_mark("dualgate", True, two_comp=True),
            "BJT.LV",
            pdk_error=True,
        )
        pdk = next(
            deck for deck in report.decks if deck.configuration.id == "klayout_drc"
        )
        self.assertIn("DF.3c_MV", {rule.name for rule in pdk.rules if rule.violations})
        self.check(f.bjt_voltage_mark("v5_xtor", True), pdk_error=True)

    def test_bjt_lv_empty_marker_margin(self) -> None:
        """Dualgate on empty marker margin is not an LV BJT device."""
        self.check(f.bjt_voltage_mark("dualgate", True, margin_only=True))
        self.check(f.bjt_voltage_mark("dualgate", True), "BJT.LV")

    def test_dmf5(self) -> None:
        """A legal line landing becomes a recommended wider local pad.

        Poly2 and each via level test a missing pad, a narrow pad, an
        offset pad, a meeting pad, and a rotation.
        """
        self.check(f.poly_contact_line(), "DMF.5_Contact_Poly2", 90, True)
        self.check(f.poly_contact_line(True))
        self.check(f.poly_contact_line(pad_excess=0.065), "DMF.5_Contact_Poly2")
        self.check(f.poly_contact_line(pad_excess=0.070))
        for level in range(1, 5):
            self.check(
                f.via_line(level),
                f"DMF.5_Via{level}_Metal{level}",
                90,
                True,
                extra_guidelines=(f"V{level}.3iii",),
            )
            self.check(
                f.via_line(level, 0.515),
                f"DMF.5_Via{level}_Metal{level}",
                extra_guidelines=(f"V{level}.3iii",),
            )
            self.check(
                f.via_line(level, 0.520, 0.060),
                f"DMF.5_Via{level}_Metal{level}",
                extra_guidelines=(f"V{level}.3iii",),
            )
            self.check(f.via_line(level, 0.520), extra_guidelines=(f"V{level}.3iii",))
        crossing = gdstk.Cell("via_crossing")
        f.box(crossing, "m1", (0, 0, 0.4, 3))
        f.box(crossing, "m2", (-1, 1.3, 1.4, 1.7))
        f.box(crossing, "via1", (0.07, 1.37, 0.33, 1.63))
        self.check(crossing, extra_guidelines=("V1.3iii", "V1.4iii"))
        bent = f.via_line(1, 0.520)
        f.box(bent, "m1", (0.21, 0.85, 2, 1.25))
        self.check(bent, extra_guidelines=("V1.3iii",))

    def test_sh6(self) -> None:
        """A U and a boundary jog separate the figure from nearby shapes.

        The 995/1000 nm mouth pair is above the PDK's ordinary COMP
        notch spacing. Rotation and a child transform check orientation;
        a short step must not become a U solely by proximity.
        """
        self.check(f.comp_u(0.995), "SH.6", 90, True)
        self.check(f.gmcell_cover(f.comp_u(0.995)))
        self.check(f.comp_u(1.000), "SH.6")
        self.check(f.comp_u(1.200), "SH.6")
        self.check(f.comp_step())

    def test_sb9(self) -> None:
        """Large Poly2 protrusion is missing from both PDK enclosures.

        The 300 nm protrusion exceeds SB.10's 220 nm distance. A
        215 nm positive extension stays with the PDK's SB.9, while a
        coincident edge belongs to its SB.10.
        """
        self.check(f.salicide_edge(-0.300), "SB.9", 90, True)
        self.check(f.salicide_edge(0.220))
        self.check(f.salicide_edge(0.215), pdk_error=True)
        self.check(f.salicide_edge(0), pdk_error=True)

    def test_sb5a(self) -> None:
        """A legal Poly2 head is related to its own distant SAB only.

        The near SAB has 295/300 nm clearance to that head while the
        two SABs remain farther apart than SB.2. Rotation checks the
        field-Poly2 selector without making SB.9 report a head.
        """
        self.check(f.sab_to_related_poly(0.295), "SB.5a", 90, True)
        self.check(f.sab_to_related_poly(0.300))
        self.check(f.field_poly_two_sabs())

    def test_sb6_crossing(self) -> None:
        """The PDK holds SB.6 on whole and partial COMP-edge crossings.

        In the manual's SAB figure, SB.6 is the SAB overhang past a
        COMP edge; SB.7 is the converse relation on the other axis.
        """
        for strip in (False, True):
            for extension, bad in ((0.215, True), (0.22, False)):
                with self.subTest(strip=strip, extension=extension):
                    report = self.check(
                        f.sab_comp_crossing(extension, strip=strip),
                        pdk_error=bad,
                    )
                    pdk = next(
                        deck
                        for deck in report.decks
                        if deck.configuration.id == "klayout_drc"
                    )
                    failed = {item.name for item in pdk.rules if item.violations}
                    self.assertEqual(failed, {"SB.6"} if bad else set())

    def test_omitted_geometry_purposes(self) -> None:
        """The own deck covers the PDK helper's five missing GDS pairs."""
        for layer, name in (
            ("m1_dummy", "Metal1_Dummy"),
            ("m2_dummy", "Metal2_Dummy"),
            ("m3_slot", "Metal3_Slot"),
            ("m4_slot", "Metal4_Slot"),
            ("m5_slot", "Metal5_Slot"),
        ):
            self.check(f.omitted_geometry(layer, "offgrid"), f"{name}_OFFGRID")
            if "slot" in layer:
                self.check(f.omitted_geometry(layer, "angle"), pdk_error=True)
            else:
                self.check(f.omitted_geometry(layer, "angle"), f"{name}_ACUTE")
            self.check(f.omitted_geometry(layer, "good"))

    def test_sb7_zero_edge(self) -> None:
        """A coincident inner SAB edge is rejected by SB.6, not SB.7."""
        report = self.check(f.sab_comp_zero_edge(True), pdk_error=True)
        pdk = next(
            deck for deck in report.decks if deck.configuration.id == "klayout_drc"
        )
        failed = {item.name for item in pdk.rules if item.violations}
        self.assertEqual(failed, {"SB.6"})
        self.check(f.sab_comp_zero_edge(False))

    def test_sb11_overlap(self) -> None:
        """The figure's 0.22 um overlap and an abutting SAB/COMP."""
        for overlap, expected in ((0.215, {"SB.11"}), (0.220, set()), (0, {"SB.3"})):
            report = self.check(f.sab_comp_overlap(overlap), pdk_error=bool(expected))
            pdk = next(
                deck for deck in report.decks if deck.configuration.id == "klayout_drc"
            )
            failed = {item.name for item in pdk.rules if item.violations}
            self.assertEqual(failed, expected)

    def test_dcf_rows(self) -> None:
        """The strict 80 um trigger and one intervening row define G26.

        Both exclusion layers, a boundary marker, and a rotated child
        cover the selector, nearest-channel search, and row exemption.
        """
        for marker, rule in (("res_mk", "DCF.8b"), ("ndmy", "DCF.11b")):
            self.check(f.dummy_row(marker, 80.005), rule, 90, True)
            self.check(f.dummy_row(marker, 80.000))
            self.check(f.dummy_row(marker, 80.005, True))
            self.check(f.dummy_row_farther(marker, 80.005), rule)
            self.check(f.dummy_row_split(marker, 80.005), rule)

    def test_dcf_row_ring_l_and_fill(self) -> None:
        for marker, rule in (("res_mk", "DCF.8b"), ("ndmy", "DCF.11b")):
            for kind in ("ring", "lrow", "fill", "strip"):
                self.assert_dcf_finding(f.dcf_review_row(kind, marker), rule, False)
            self.assert_dcf_finding(f.dcf_review_row("missing", marker), rule, True)

    def test_dcf_channel_distance_boundary(self) -> None:
        for marker, rule in (("res_mk", "DCF.8b"), ("ndmy", "DCF.11b")):
            self.assert_dcf_finding(f.dcf_distance(marker, 19.995), rule, True)
            self.assert_dcf_finding(f.dcf_distance(marker, 20.005), rule, False)

    def test_dcf_dummy_square_gap_boundary(self) -> None:
        for marker, rule in (("res_mk", "DCF.8b"), ("ndmy", "DCF.11b")):
            self.assert_dcf_finding(f.dcf_review_row("fill", marker, 3), rule, False)
            self.assert_dcf_finding(f.dcf_review_row("fill", marker, 3.005), rule, True)

    def test_dcf13_ind_mk(self) -> None:
        self.assert_dcf_finding(f.dcf_distance("ind_mk", 19.995), "DCF.13", True)
        self.assert_dcf_finding(f.dcf_distance("ind_mk", 20.005), "DCF.13", False)
        cell = f.dcf_review_row("strip", "ind_mk")
        self.assert_dcf_finding(cell, "DCF.13", False)
        f.box(cell, "dummy_comp", (10, 10, 15, 15))
        self.assert_dcf_finding(cell, "DCF.13", True)

    def assert_dcf_finding(self, cell: gdstk.Cell, rule: str, broken: bool) -> None:
        self.serial += 1
        gds = self.directory / f"{self.serial}.gds"
        f.write(gds, cell)
        full = configuration("gf180mcuD")
        own_deck = next(deck for deck in full.decks if deck.id == "own")
        config = decks_pb2.Decks(pdk=full.pdk, decks=[own_deck])
        report = runner.check(
            config,
            gds,
            "fixture",
            self.directory / str(self.serial),
            Resources.for_pdk("gf180mcuD"),
        )
        own = next(deck for deck in report.decks if deck.configuration.id == "own")
        found = {item.name for item in own.rules if item.violations}
        self.assertEqual(rule in found, broken, f"{rule}: {cell.name}")

    def test_shape_figures(self) -> None:
        """The five qualitative figures use their distinguishing geometry.

        Their meeting controls remove the shoulder, taper, loop,
        appendix or kink. Gmcell covers each prohibited pattern, and
        the SH.8 main-strip contact tests the appendix boundary.
        """
        for rule in ("SH.3", "SH.4", "SH.7", "SH.8", "SH.9"):
            extra = ("CO.6iii",) if rule == "SH.8" else ()
            # The SH.4 taper has two actual Poly2 bends inside COMP.
            expected = extra + (("SH.5",) if rule == "SH.4" else ())
            report = self.check(
                f.shape_guideline(rule),
                rule,
                extra_guidelines=expected,
                extra_own=("DF.6_LV",) if rule == "SH.3" else (),
            )
            if rule == "SH.4":
                guide = next(
                    deck
                    for deck in report.decks
                    if deck.configuration.id == "guidelines"
                )
                sh5 = next(item for item in guide.rules if item.name == "SH.5")
                self.assertEqual(len(sh5.violations), 2)
            self.check(f.shape_guideline(rule, False), extra_guidelines=extra)
            self.check(f.gmcell_cover(f.shape_guideline(rule)), extra_guidelines=extra)
        self.check(f.shape_on_main_strip(), extra_guidelines=("CO.6iii",))
        self.check(f.shape_on_main_strip(True), extra_guidelines=("CO.6iii",))

    def test_pp3c_scope(self) -> None:
        """Near-edge PP.3c applies only to Pplus inside the Nwell.

        A 150 nm near-edge butted pair reports; an otherwise nearby
        Pplus wholly outside the well is beyond the manual's scope.
        """
        self.check(f.butted_near_well("pplus", 0.150), "PP.3cii")
        self.check(f.pp_outside_near_well())

    def test_implant_well_cases(self) -> None:
        """A 480 nm COMP setback chooses the PDK's lenient case.

        The implant edge lies within 430 nm of the Nwell; 155/160 nm
        extension isolates the manual's implant-keyed stricter case.
        Both implant polarities, rotation and a child transform apply.
        """
        for implant, rule in (("nplus", "NP.5di"), ("pplus", "PP.5dii")):
            self.check(f.implant_well_case(implant, 0.155), rule, 90, True)
            self.check(f.implant_well_case(implant, 0.160))

    def test_jogged_implant_well_cases(self) -> None:
        """The implant keyed near-well limit survives an orthogonal jog."""
        for implant, rule in (("nplus", "NP.5di"), ("pplus", "PP.5dii")):
            cell = f.jogged_implant_well_case(implant, 0.155)
            side = 0 if implant == "nplus" else 1
            near_edges = {
                round(polygon.bounding_box()[side][1], 3)
                for polygon in cell.polygons
                if (polygon.layer, polygon.datatype) == f.LAYERS[implant]
            }
            expected = {0.280, 0.325} if implant == "nplus" else {-0.325, -0.280}
            self.assertEqual(near_edges, expected)
            self.check(cell, rule)
            self.check(f.jogged_implant_well_case(implant, 0.160))

    def test_df11(self) -> None:
        """A step in a butt boundary shortens one edge of wide COMP.

        The 295/300 nm boundary, rotation and a transformed child test
        the true shared edge without shrinking the entire COMP.
        """
        self.check(f.butted_edge(0.295), "DF.11", 90, True)
        self.check(f.butted_edge(0.300))
        self.check(f.disjoint_butted_edges(0.295), "DF.11")
        self.check(f.disjoint_butted_edges(0.300))

    def test_pl6(self) -> None:
        """A bent Poly2 corner straddles a stepped COMP shoulder.

        The corner lies one grid step inside the shoulder, so the
        PDK's 100 nm square is not wholly inside COMP. A straight gate
        controls the same implant and gate-cap context.
        """
        # The same bend is SH.5's one active Poly2 bend after rotation.
        # DF.6 is a duplicate here: the selector reads the arm's end
        # edges as S/D sides, not a missing overhang above the arm.
        report = self.check(
            f.poly_bend(0.005),
            "PL.6",
            90,
            True,
            extra_guidelines=("SH.5",),
            extra_own=("DF.6_LV",),
        )
        guide = next(
            deck for deck in report.decks if deck.configuration.id == "guidelines"
        )
        sh5 = next(item for item in guide.rules if item.name == "SH.5")
        self.assertEqual(len(sh5.violations), 1)
        self.check(f.poly_bend(0.005, False))

    def test_precision_resistor_gaps(self) -> None:
        """The strip and its markers isolate three skipped selectors.

        SAB-covered unrelated Poly2 at 595/600 nm tests PRES.4;
        width-side SAB underhang tests PRES.6 without resistor heads;
        275 nm positive overlap stays with the PDK. Removing RES_MK
        tests the missing-marker recognition gap.
        """
        self.check(f.precision_body("space", 0.595), "PRES.4", 90, True)
        self.check(f.precision_body("space", 0.600))
        self.check(f.precision_body("underhang", 0.230), "PRES.6")
        self.check(f.precision_body("basic"))
        self.check(f.precision_body("short_overlap", 0.275), pdk_error=True)
        self.check(f.precision_body("short_overlap", 0.280))
        self.check(f.precision_body("unmarked"), "PRES.9a")
        self.check(f.precision_body("unmarked_neighbour", 0.595), "PRES.9a")

    def test_pres6_slanted_strip(self) -> None:
        """A slanted strip's short-edge direction defines SAB underhang."""
        self.check(f.slanted_precision_body(True), "PRES.6")
        self.check(f.slanted_precision_body(False))

    def test_high_resistor_gaps(self) -> None:
        """Pplus at each head gives the high-resistance strip context.

        A SAB-covered neighbour at 295/300 nm and a Poly2 overlap
        exercise both HRES.5 gaps. A two-sided width underhang skips
        the PDK's one-sided HRES.9 check; the one-sided control stays
        with it. The absent marker tests the recognition gap.
        """
        self.check(f.high_res_body("space", 0.295), "HRES.5", 90, True)
        self.check(f.high_res_body("space", 0.300))
        self.check(f.high_res_body("overlap"), "HRES.5")
        self.check(f.high_res_body("underhang", 0.230), "HRES.9")
        self.check(f.high_res_body("one_side", 0.230), pdk_error=True)
        self.check(f.high_res_body("basic"))
        self.check(f.high_res_body("unmarked"), "HRES.12a")

    def test_hres5_unmarked_body_forbidden_by_hres12a(self) -> None:
        """An unmarked body cannot evade spacing as a valid resistor."""
        self.check(f.high_res_body("unmarked_space", 0.295), "HRES.12a")
        self.check(f.high_res_body("space", 0.295), "HRES.5")
        self.check(f.high_res_body("space", 0.300))

    def test_butted_implant_spaces(self) -> None:
        """A separate active neighbour isolates each excluded implant.

        Both butt polarities, well classes, the 80/160 nm boundary,
        and a rotated child cover the PDK's dropped-source selector.
        The other active is far enough from the butted COMP that the
        opposite implant rule does not report it.
        """
        for rule, implant, well, limit in (
            ("NP.3a", "nplus", True, 0.160),
            ("NP.3cii", "nplus", False, 0.080),
            ("PP.3a", "pplus", False, 0.160),
            ("PP.3ci", "pplus", True, 0.080),
        ):
            self.check(f.butted_other(implant, limit - 0.005, well), rule, 90, True)
            self.check(f.butted_other(implant, limit, well))
        for rule, implant in (("NP.3ci", "nplus"), ("PP.3cii", "pplus")):
            self.check(f.butted_near_well(implant, 0.155), rule, 90, True)
            self.check(f.butted_near_well(implant, 0.160))

    def test_butted_implant_spaces_with_second_butt(self) -> None:
        """A butt at the other active's far edge does not hide the gap."""
        for rule, implant, well, limit in (
            ("NP.3a", "nplus", True, 0.160),
            ("NP.3cii", "nplus", False, 0.080),
            ("PP.3a", "pplus", False, 0.160),
            ("PP.3ci", "pplus", True, 0.080),
        ):
            self.check(
                f.second_butt(implant, limit - 0.005, well),
                rule,
            )
            self.check(f.second_butt(implant, limit, well))
        for rule, implant in (("NP.3ci", "nplus"), ("PP.3cii", "pplus")):
            self.check(
                f.second_butt(implant, 0.155, near=True),
                rule,
            )
            self.check(f.second_butt(implant, 0.160, near=True))


def own_places(report: report_pb2.Report, rule: str) -> list[report_pb2.Rect]:
    """The bounds of the own deck's markers of `rule`."""
    own = next(d for d in report.decks if d.configuration.id == "own")
    return [
        place.bounds_nm
        for item in own.rules
        if item.name == rule
        for violation in item.violations
        for place in violation.places
    ]


if __name__ == "__main__":
    sharded_unittest.main(by_test=True)
