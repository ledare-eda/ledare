# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Breaking and meeting GDS fixtures for GF180MCU's own KLayout deck."""

from __future__ import annotations

import tempfile
import unittest
from collections.abc import Iterable
from pathlib import Path

import gdstk

from third_party.drc import report_pb2, runner
from third_party.drc.gf180mcuD import deck_fixtures as f
from third_party.drc.gf180mcuD import fixtures as cells
from third_party.drc.gf180mcuD import pdk_resources
from third_party.python import sharded_unittest


class DeckTest(unittest.TestCase):
    def setUp(self) -> None:
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.directory = Path(temporary.name)
        self.serial = 0

    def test_grid_offgrid_coded_metal(self) -> None:
        """M1 x=2.001 um violates 5 nm grid; x=2.000 um meets it.

        GRID and OFFGRID name the same coded grid obligation. The
        rectangle's generous width and area avoid other metal checks.
        """
        self.check_geometry("offgrid", "metal1_OFFGRID")

    def test_acute_coded_resistor_marker(self) -> None:
        """A 45 degree marker edge becomes non-45 by one 5 nm step.

        Bare RES_MK has no resistor-body rules, so only the geometry
        helper can report its slanted edge.
        """
        self.check_geometry("angle", "res_mk_ACUTE")

    def test_ant1_poly_perimeter_ratio(self) -> None:
        """Long gate-connected Poly2 straddles the 200 perimeter ratio.

        A 300 nm gate over 2 um active has 0.6 um2 gate area; the
        0.2 um Poly2 thickness makes a 299.7 um strip the ratio limit.
        """
        for bad in (True, False):
            with self.subTest(bad=bad):
                name = f"antenna_poly_{bad}"
                gds = self.directory / f"{name}.gds"
                f.antenna_poly(gds, 299.405 if bad else 299.4)
                report = runner.check(
                    pdk_resources.rule_configuration(),
                    gds,
                    "fixture",
                    self.directory / name,
                    pdk_resources.resources(),
                )
                marked = {r.name for d in report.decks for r in d.rules if r.violations}
                self.assertEqual(marked, {"ANT.1"} if bad else set())

    def test_ant2_metal1_perimeter_ratio(self) -> None:
        """M1 perimeter checks below, at, and above its 400 ratio.

        The gate is 0.54 um2 and M1 is 0.6 um wide, so a 199.4 um
        metal length has perimeter 400 um and ratio exactly 400, which
        meets the maximum.
        """
        for end, marked_expected in (
            (201.795, set()),
            (201.8, set()),
            (201.805, {"ANT.16_i_ANT.2"}),
        ):
            with self.subTest(end=end):
                name = f"antenna_metal1_{end}"
                gds = self.directory / f"{name}.gds"
                f.antenna_metal1(gds, end)
                report = runner.check(
                    pdk_resources.rule_configuration(),
                    gds,
                    "fixture",
                    self.directory / name,
                    pdk_resources.resources(),
                )
                marked = {r.name for d in report.decks for r in d.rules if r.violations}
                self.assertEqual(marked, marked_expected)

    def test_ant8_contact_area_ratio(self) -> None:
        """One hundred contacts give 4.84 um2 area against 0.484 um2 gate.

        The meeting ratio is 10; shrinking channel width by one 5 nm
        step raises the ratio. Contact size and 280 nm array gaps remain
        legal in both cases.
        """
        for bad in (True, False):
            with self.subTest(bad=bad):
                name = f"antenna_contacts_{bad}"
                gds = self.directory / f"{name}.gds"
                f.antenna_contacts(gds, bad)
                report = runner.check(
                    pdk_resources.rule_configuration(),
                    gds,
                    "fixture",
                    self.directory / name,
                    pdk_resources.resources(),
                )
                marked = {r.name for d in report.decks for r in d.rules if r.violations}
                self.assertEqual(marked, {"ANT.8"} if bad else set())

    def test_ant3_metal2_perimeter_ratio(self) -> None:
        """One Via1 joins a long M2 strip at the 400 ratio limit."""
        self.check_antenna_upper_metal(2, "ANT.16_i_ANT.3")

    def test_ant4_metal3_perimeter_ratio(self) -> None:
        """Single lower vias isolate M3's 400 ratio boundary."""
        self.check_antenna_upper_metal(3, "ANT.16_i_ANT.4")

    def test_ant5_metal4_perimeter_ratio(self) -> None:
        """Single lower vias isolate ordinary M4's 0.54 um factor."""
        self.check_antenna_upper_metal(4, "ANT.16_i_ANT.5")

    def test_ant6_metal5_perimeter_ratio(self) -> None:
        """Variant D's thick M5 has 1.19 um sidewall factor.

        A 0.595 um2 gate and 200 um M5 perimeter meet ratio 400;
        changing only its long edge by 5 nm tests the comparison.
        """
        self.check_antenna_upper_metal(5, "ANT.16_i_ANT.6")

    def check_antenna_upper_metal(self, level: int, output: str) -> None:
        end = 101.8 if level == 5 else 201.8
        for end_at, expected in (
            (end - 0.005, set()),
            (end, set()),
            (end + 0.005, {output}),
        ):
            with self.subTest(level=level, end=end_at):
                name = f"antenna_metal{level}_{end_at}"
                gds = self.directory / f"{name}.gds"
                f.antenna_upper_metal(gds, level, end_at)
                report = runner.check(
                    pdk_resources.rule_configuration(),
                    gds,
                    "fixture",
                    self.directory / name,
                    pdk_resources.resources(),
                )
                marked = {r.name for d in report.decks for r in d.rules if r.violations}
                self.assertEqual(marked, expected)

    def test_ant9_via1_area_ratio(self) -> None:
        """One hundred Via1 cuts put 6.76 um2 on a 0.338 um2 gate.

        That is ratio 20 exactly, which meets the maximum. Moving the
        active edge one 5 nm step each way tests both sides of it.
        """
        self.check_antenna_via_area(1, "ANT.16_i_ANT.9")

    def test_ant10_via2_area_ratio(self) -> None:
        """A single Via1 connects one hundred Via2 cuts to the gate.

        The lower cut remains far below its ratio limit while the Via2
        array straddles the exact ratio of 20.
        """
        self.check_antenna_via_area(2, "ANT.16_i_ANT.10")

    def test_ant11_via3_area_ratio(self) -> None:
        """Single lower vias isolate the 100-cut Via3 area ratio."""
        self.check_antenna_via_area(3, "ANT.16_i_ANT.11")

    def test_ant12_via4_area_ratio(self) -> None:
        """Single lower vias isolate the 100-cut Via4 area ratio."""
        self.check_antenna_via_area(4, "ANT.16_i_ANT.12")

    def check_antenna_via_area(self, level: int, output: str) -> None:
        for height, expected in (
            (1.045, set()),
            (1.04, set()),
            (1.035, {output}),
        ):
            with self.subTest(level=level, height=height):
                name = f"antenna_via{level}_{height}"
                gds = self.directory / f"{name}.gds"
                f.antenna_vias(gds, level, height)
                report = runner.check(
                    pdk_resources.rule_configuration(),
                    gds,
                    "fixture",
                    self.directory / name,
                    pdk_resources.resources(),
                )
                marked = {r.name for d in report.decks for r in d.rules if r.violations}
                self.assertEqual(marked, expected)

    def test_gf180_antenna_equality(self) -> None:
        """Each thin-gate ratio meets its maximum at it and breaks above.

        The ANT.2 to ANT.6 fixtures at exactly 400 and the ANT.9 to
        ANT.12 ones at exactly 20 pass, which the pinned helpers
        reported (gf180-antenna-equality); one 5 nm step beyond reports.
        """
        for level in range(1, 6):
            output = f"ANT.16_i_ANT.{level + 1}"
            end = 101.8 if level == 5 else 201.8
            for end_at, expected in ((end, set()), (end + 0.005, {output})):
                with self.subTest(output=output, end=end_at):
                    gds = self.directory / f"equality_metal{level}_{end_at}.gds"
                    if level == 1:
                        f.antenna_metal1(gds, end_at)
                    else:
                        f.antenna_upper_metal(gds, level, end_at)
                    self.assertEqual(self.marked(gds), expected)
        for level in range(1, 5):
            output = f"ANT.16_i_ANT.{level + 8}"
            for height, expected in ((1.04, set()), (1.035, {output})):
                with self.subTest(output=output, height=height):
                    gds = self.directory / f"equality_via{level}_{height}.gds"
                    f.antenna_vias(gds, level, height)
                    self.assertEqual(self.marked(gds), expected)

    def test_gf180_antenna_well_credit(self) -> None:
        """Each gate stage credits its N tap's COMP, not the tap's Nwell.

        A 0.24 um2 tap on a 9 um2 Nwell shares each gate's node. ANT.16's
        ratio, with the tap's COMP credited at MF=2, is straddled by 5 nm
        of each metal's length and by one cut of each via's array, 241
        cuts or 242. The pinned helpers credited the Nwell and passed both
        (gf180-antenna-well-credit).
        """
        for level in range(1, 6):
            for cut in (False, True):
                if cut and level == 5:
                    continue  # Variant D has no Via5.
                output = f"ANT.16_i_ANT.{level + 8 if cut else level + 1}"
                with self.subTest(output=output):
                    self.check_cell(cells.antenna_well_gate(level, cut, True), {output})
                    self.check_cell(cells.antenna_well_gate(level, cut, False))

    def test_gf180_antenna_well_credit_schottky(self) -> None:
        """A Schottky diode's anode, COMP under neither implant, is credited.

        Its contacted 1.86 um2 anode and the 0.24 um2 tap share the gate's
        Metal1 node, and 5 nm of the Metal1 straddles ANT.2's ratio with
        both credited at MF=2. The pinned helpers credited the Nwell and
        passed both (gf180-antenna-well-credit); a credit of NCOMP and
        PCOMP alone would report both.
        """
        self.check_cell(
            cells.antenna_well_gate(1, False, True, schottky=True), {"ANT.16_i_ANT.2"}
        )
        self.check_cell(cells.antenna_well_gate(1, False, False, schottky=True))

    def test_gf180_antenna_well_credit_mim(self) -> None:
        """FuseTop's node credits contacted COMP at MF=15, not its Nwell.

        The tap, and with it a P junction, reach FuseTop's Metal5
        through a Via4 off the plate.
        """
        for junction in (False, True):
            with self.subTest(junction=junction):
                self.check_cell(
                    cells.antenna_well_mim(True, junction),
                    {"ANT.16_iii_ANT.14_M5_MIMB"},
                )
                self.check_cell(cells.antenna_well_mim(False, junction))

    def test_gf180_antenna_well_credit_thick_gate(self) -> None:
        """MF=15 straddles the Metal1 limit on a thick gate and its tap."""
        self.check_cell(
            cells.antenna_well_gate(1, False, True, thick=True), {"ANT.16_ii_ANT.2"}
        )
        self.check_cell(cells.antenna_well_gate(1, False, False, thick=True))

    def test_gf180_antenna_well_credit_junction(self) -> None:
        """MF=2 credits a contacted P junction as well as the N tap."""
        self.check_cell(
            cells.antenna_well_gate(1, False, True, junction=True), {"ANT.16_i_ANT.2"}
        )
        self.check_cell(cells.antenna_well_gate(1, False, False, junction=True))

    def test_gf180_antenna_well_credit_resistor_tap(self) -> None:
        """A RES_MK tap's COMP is credited, though it joins no Nwell.

        The pinned deck credited neither the tap nor a well, and so
        reported the meeting antenna too.
        """
        self.check_cell(
            cells.antenna_well_gate(1, False, True, resistive_tap=True),
            {"ANT.16_i_ANT.2"},
        )
        self.check_cell(cells.antenna_well_gate(1, False, False, resistive_tap=True))

    def test_gf180_antenna_well_credit_hierarchy(self) -> None:
        """A parent's Metal1 reaches a child's gate, which is marked once.

        The deck marks the polygons of a failing node's gate, antenna and
        COMP, merged: here the gate, and the Metal1 over the tap.
        """
        report = self.check_cell(cells.antenna_hierarchy(True), {"ANT.16_i_ANT.2"})
        bounds = sorted(
            (
                place.bounds_nm.x0,
                place.bounds_nm.y0,
                place.bounds_nm.x1,
                place.bounds_nm.y1,
            )
            for deck in report.decks
            for rule in deck.rules
            if rule.name == "ANT.16_i_ANT.2"
            for violation in rule.violations
            for place in violation.places
            if place.HasField("bounds_nm")
        )
        self.assertEqual(bounds, [(900, 2400, 1500, 379580), (1000, 0, 1300, 1800)])
        self.check_cell(cells.antenna_hierarchy(False))

    def test_ant16_res_marked_comp_credit(self) -> None:
        """Resistor-marked COMP counts, with or without a connected Nwell.

        The pinned deck's N-diode subset credited it too.
        """
        self.check_cell(cells.antenna_res_marked_comp(False, 900))
        self.check_cell(cells.antenna_res_marked_comp(False, 1000), {"ANT.16_i_ANT.2"})
        self.check_cell(cells.antenna_res_marked_comp(True, 1000))

    def test_gf180_antenna_mimb_stack(self) -> None:
        """A Via3 under FuseTop joins Metal3 to the bottom plate alone.

        MIMTM.10 reports the Via3. On five metals FuseTop lies above
        Metal4, so the bottom plate's 9.4 mm Metal4 is no part of its
        node; the pinned deck joined FuseTop to the Via3 and reported
        that Metal4 against it (gf180-antenna-mimb-stack).
        """
        self.check_cell(cells.antenna_mim_via3(), {"MIMTM.10"})

    def test_gf180_antenna_mimb_plate_short(self) -> None:
        """A Via4 on FuseTop joins the top plate to Metal5, not to Metal4.

        Through the pinned deck's plate short a junction on the bottom
        plate hid the top plate's ratio ("diode"), two top plates pooled
        their area ("pool"), the junction hid a gate on the top plate's
        Metal5 ("gate"), and a gate on the bottom plate took the top
        plate's Metal5 and was reported ("bottom_gate"), as was the top
        plate for the bottom plate's Via4 ("bottom_vias")
        (gf180-antenna-mimb-plate-short). A 5 nm step straddles each limit.
        """
        for kind, output in (
            ("diode", "ANT.16_iii_ANT.14_M5_MIMB"),
            ("pool", "ANT.16_iii_ANT.14_M5_MIMB"),
            ("gate", "ANT.16_i_ANT.6"),
        ):
            with self.subTest(kind=kind):
                self.check_cell(cells.antenna_plate_short(kind, True), {output})
                self.check_cell(cells.antenna_plate_short(kind, False))
        with self.subTest(kind="bottom_gate"):
            self.check_cell(cells.antenna_plate_short("bottom_gate", False))
        with self.subTest(kind="bottom_vias"):
            self.check_cell(cells.antenna_bottom_plate_vias())

    def test_gf180_antenna_mimb_plate_short_wrong_plate(self) -> None:
        """One plate's Metal5 is reported on that plate alone.

        Two top plates share a bottom plate. The pinned deck pooled their
        FuseTop area, which passed the first plate's 8399 um Metal5, and
        at 8401 um it marked the second plate with the first.
        """
        for broken in (False, True):
            with self.subTest(broken=broken):
                report = self.check_cell(
                    cells.antenna_plate_short("wrong_plate", broken),
                    {"ANT.16_iii_ANT.14_M5_MIMB"},
                )
                ends = [
                    place.bounds_nm.x1
                    for deck in report.decks
                    for rule in deck.rules
                    if rule.name == "ANT.16_iii_ANT.14_M5_MIMB"
                    for violation in rule.violations
                    for place in violation.places
                    if place.HasField("bounds_nm")
                ]
                # The first plate's FuseTop ends at x = 5 um, the second
                # begins at 10 um.
                self.assertTrue(ends)
                self.assertLessEqual(max(ends), 5000)

    def check_cell(
        self, cell: gdstk.Cell, expected: Iterable[str] = ()
    ) -> report_pb2.Report:
        """Run the rule decks on a cell and expect exactly these outputs."""
        self.serial += 1
        gds = self.directory / f"{cell.name}_{self.serial}.gds"
        cells.write(gds, cell)
        report = self.run_decks(gds)
        marked = {r.name for d in report.decks for r in d.rules if r.violations}
        self.assertEqual(marked, set(expected))
        return report

    def marked(self, gds: Path) -> set[str]:
        report = self.run_decks(gds)
        return {r.name for d in report.decks for r in d.rules if r.violations}

    def run_decks(self, gds: Path) -> report_pb2.Report:
        return runner.check(
            pdk_resources.rule_configuration(),
            gds,
            "fixture",
            self.directory / gds.stem,
            pdk_resources.resources(),
        )

    def check_geometry(self, kind: str, output: str) -> None:
        for bad in (True, False):
            with self.subTest(kind=kind, bad=bad):
                name = f"geometry_{kind}_{bad}"
                gds = self.directory / f"{name}.gds"
                f.geometry(gds, kind, bad)
                report = runner.check(
                    pdk_resources.rule_configuration(),
                    gds,
                    "fixture",
                    self.directory / name,
                    pdk_resources.resources(),
                )
                marked = {r.name for d in report.decks for r in d.rules if r.violations}
                self.assertEqual(marked, {output} if bad else set())

    def check_metal(self, kind: str, suffix: str) -> None:
        for bad in (True, False):
            with self.subTest(kind=kind, bad=bad):
                name = f"{kind}_{bad}"
                gds = self.directory / f"{name}.gds"
                f.metal(gds, kind, bad)
                report = runner.check(
                    pdk_resources.rule_configuration(),
                    gds,
                    "fixture",
                    self.directory / name,
                    pdk_resources.resources(),
                )
                deck = next(
                    d for d in report.decks if d.configuration.id == "klayout_drc"
                )
                marked = {r.name: r for r in deck.rules if r.violations}
                expected = (
                    {f"M{level}.{suffix}" for level in f.METALS} if bad else set()
                )
                self.assertEqual(set(marked), expected)
                for level in f.METALS:
                    rule = marked.get(f"M{level}.{suffix}")
                    if rule is None:
                        continue
                    self.assertTrue(rule.violations)
                    for violation in rule.violations:
                        self.assertTrue(violation.places)
                        for place in violation.places:
                            self.assertEqual(place.cell, "fixture")
                            self.assertGreaterEqual(place.bounds_nm.x0, level * 100_000)
                            self.assertLess(place.bounds_nm.x1, (level + 1) * 100_000)

    def test_mn1(self) -> None:
        """One grid step around each width limit checks M1's distinct figure.

        Long strips avoid the separate area rule; four isolated levels test
        the source's shared width routine and its level-specific constants.
        """
        self.check_metal("width", "1")

    def test_mn2a(self) -> None:
        """Squares and a U notch exercise two-polygon and same-polygon space.

        Edge gaps straddle the exact figure by one grid step; diagonal
        squares distinguish Euclidean corner distance from projection.
        """
        self.check_metal("space", "2a")
        self.check_metal("corner_space", "2a")
        self.check_metal("notch_space", "2a")

    def test_mn2a_transformed_children(self) -> None:
        """Two transformed instances meet or break M1 spacing across cells.

        One child is rotated 180 degrees. This exercises KLayout's
        cross-instance spacing, which a flat pair does not establish.
        """
        for bad in (True, False):
            with self.subTest(bad=bad):
                name = f"metal_hierarchy_{bad}"
                gds = self.directory / f"{name}.gds"
                f.metal_hierarchy(gds, bad)
                report = runner.check(
                    pdk_resources.rule_configuration(),
                    gds,
                    "fixture",
                    self.directory / name,
                    pdk_resources.resources(),
                )
                marked = {r.name for d in report.decks for r in d.rules if r.violations}
                self.assertEqual(marked, {"M1.2a"} if bad else set())

    def test_mn2b(self) -> None:
        """A 12 um square selects the deck's eroded wide-metal region.

        A separate square at 295/300 nm tests its strict wide spacing;
        both gaps exceed the ordinary metal spacing figure.
        """
        self.check_metal("wide_space", "2b")

    def test_mn3(self) -> None:
        """A square at 0.1444 um2 meets the area limit in every level.

        Shortening one side by one grid step makes only area fail while
        both dimensions remain wider than the metal width limits.
        """
        self.check_metal("area", "3")

    def check_contact(self, kind: str, output: str) -> None:
        for bad in (True, False):
            with self.subTest(kind=kind, bad=bad):
                name = f"{kind}_{bad}"
                gds = self.directory / f"{name}.gds"
                f.contact(gds, kind, bad)
                report = runner.check(
                    pdk_resources.rule_configuration(),
                    gds,
                    "fixture",
                    self.directory / name,
                    pdk_resources.resources(),
                )
                marked = {r.name for d in report.decks for r in d.rules if r.violations}
                self.assertEqual(marked, {output} if bad else set())

    def test_co1(self) -> None:
        """A surrounded contact at 215/220 nm isolates the exact size check."""
        self.check_contact("size", "CO.1")

    def test_co2a(self) -> None:
        """Edge and diagonal pairs distinguish spacing from projection.

        The edge pair straddles 250 nm by one grid step; the diagonal pair
        straddles it by the nearest representable 5 nm coordinate step.
        """
        self.check_contact("space", "CO.2a")
        self.check_contact("corner_space", "CO.2a")

    def test_co2b(self) -> None:
        """A surrounded 4x4 array selects the stricter 275/280 nm gap."""
        self.check_contact("array", "CO.2b")

    def test_co3(self) -> None:
        """A poly contact at 65/70 nm checks poly enclosure without COMP."""
        self.check_contact("poly_overlap", "CO.3")

    def test_co4(self) -> None:
        """An active contact at 65/70 nm checks COMP enclosure without poly."""
        self.check_contact("comp_overlap", "CO.4")

    def test_co6(self) -> None:
        """A contact at 0/5 nm M1 overlap tests the positive enclosure."""
        self.check_contact("metal_overlap", "CO.6")

    def test_co6i_end_of_line(self) -> None:
        """A 335 nm M1 line has 55/60 nm EOL overlap at a contact.

        Its adjacent sides have 50 and 65 nm overlap, avoiding CO.6b.
        """
        self.check_contact("metal_eol", "CO.6a")

    def test_co6ii_adjacent_edge(self) -> None:
        """A 400 nm M1 line has 35 nm one-side, 55/60 nm EOL overlap.

        Broad line width keeps the narrow-line EOL selector inactive.
        """
        self.check_contact("metal_adjacent", "CO.6b")

    def check_forbidden_contact(self, kind: str, output: str) -> None:
        for bad in (True, False):
            with self.subTest(kind=kind, bad=bad):
                name = f"forbidden_contact_{kind}_{bad}"
                gds = self.directory / f"{name}.gds"
                f.forbidden_contact(gds, kind, bad)
                report = runner.check(
                    pdk_resources.rule_configuration(),
                    gds,
                    "fixture",
                    self.directory / name,
                    pdk_resources.resources(),
                )
                marked = {r.name for d in report.decks for r in d.rules if r.violations}
                self.assertEqual(marked, {output} if bad else set())

    def test_co10(self) -> None:
        """A legal contact on an N gate reports; one on its COMP does not.

        Both contacts have broad M1 and COMP enclosure, and the gate has
        legal Poly2 ends, width and implant coverage.
        """
        self.check_forbidden_contact("gate", "CO.10")

    def test_co11(self) -> None:
        """A contact on bare field fails; the same contact on poly passes."""
        self.check_forbidden_contact("field", "CO.11")

    def test_co7(self) -> None:
        """An active contact is 145/150 nm from a legal N gate.

        The cut remains outside Poly2, so gate-contact prohibition and
        contact enclosure checks cannot mask this spacing boundary.
        """
        self.check_forbidden_contact("gate_space", "CO.7")

    def test_co8_poly_contact_to_comp(self) -> None:
        """A contact on gate-connected field Poly2 straddles 170 nm.

        The wide Poly2 pad crosses active and narrows only outside it,
        avoiding a field-spacing or gate-bend fault. Its narrow upper
        line also satisfies the package's contact-pad guideline.
        """
        for bad in (True, False):
            with self.subTest(bad=bad):
                name = f"poly_contact_to_comp_{bad}"
                gds = self.directory / f"{name}.gds"
                f.poly_contact_to_comp(gds, bad)
                report = runner.check(
                    pdk_resources.rule_configuration(),
                    gds,
                    "fixture",
                    self.directory / name,
                    pdk_resources.resources(),
                )
                marked = {r.name for d in report.decks for r in d.rules if r.violations}
                self.assertEqual(marked, {"CO.8"} if bad else set())

    def test_co9(self) -> None:
        """A contact straddles an NCOMP/PCOMP butt by 110 nm each way.

        Both implants overlap it by more than CO.5's 100 nm figure;
        moving it wholly onto NCOMP is the legal control.
        """
        self.check_forbidden_contact("butted_edge", "CO.9")

    def test_co5a(self) -> None:
        """On butted active, Nplus encloses a cut by 95/100 nm at the butt.

        COMP and the outer implant edges have broad enclosure, while
        the cut remains wholly on the NCOMP side of the butt.
        """
        self.check_forbidden_contact("nplus_overlap", "CO.5a")

    def test_co5b(self) -> None:
        """Pplus encloses a cut by 95/100 nm at the butt.

        The contact remains wholly on PCOMP and meets CO.4.
        """
        self.check_forbidden_contact("pplus_overlap", "CO.5b")

    def test_co5_implant_and_comp_enclosures(self) -> None:
        """CO.5 holds implant overlap, leaving the COMP edge to CO.4.

        The 100 nm implant overlap is legal at 70 and 95 nm COMP
        enclosure; 65 nm breaks CO.4 alone. The older deck also
        required 100 nm COMP enclosure and rejected the legal cases.
        """
        for kind in ("nplus_overlap", "pplus_overlap"):
            for enclosure in (0.065, 0.070, 0.095):
                with self.subTest(kind=kind, enclosure=enclosure):
                    name = f"{kind}_{enclosure}"
                    gds = self.directory / f"{name}.gds"
                    f.forbidden_contact(gds, kind, False, comp_enclosure=enclosure)
                    report = runner.check(
                        pdk_resources.rule_configuration(),
                        gds,
                        "fixture",
                        self.directory / name,
                        pdk_resources.resources(),
                    )
                    marked = {
                        r.name for d in report.decks for r in d.rules if r.violations
                    }
                    self.assertEqual(marked, {"CO.4"} if enclosure < 0.070 else set())

    def check_top_metal(self, kind: str, output: str) -> None:
        for bad in (True, False):
            with self.subTest(kind=kind, bad=bad):
                name = f"top_{kind}_{bad}"
                gds = self.directory / f"{name}.gds"
                f.top_metal(gds, kind, bad)
                report = runner.check(
                    pdk_resources.rule_configuration(),
                    gds,
                    "fixture",
                    self.directory / name,
                    pdk_resources.resources(),
                )
                marked = {r.name for d in report.decks for r in d.rules if r.violations}
                self.assertEqual(marked, {output} if bad else set())

    def test_mt1(self) -> None:
        """A long strip at 435/440 nm isolates the 11K top width rule."""
        self.check_top_metal("width", "MT.1")

    def test_mt2a(self) -> None:
        """Two 1 um squares at 455/460 nm isolate ordinary top spacing."""
        self.check_top_metal("space", "MT.2a")

    def test_mt2b(self) -> None:
        """A 12 um square at 595/600 nm exercises the coded wide case.

        Both gaps satisfy the ordinary 460 nm spacing. The stubbed wide
        shape excluded by the source is a separately recorded partial case.
        """
        self.check_top_metal("wide_space", "MT.2b")

    def test_mt4(self) -> None:
        """A 0.75 um square is exactly 0.5625 um2, one step shorter fails."""
        self.check_top_metal("area", "MT.4")

    def check_via(
        self, kind: str, suffix: str, coupled_suffix: str | None = None
    ) -> None:
        for bad in (True, False):
            with self.subTest(kind=kind, bad=bad):
                name = f"via_{kind}_{bad}"
                gds = self.directory / f"{name}.gds"
                f.via(gds, kind, bad)
                report = runner.check(
                    pdk_resources.rule_configuration(),
                    gds,
                    "fixture",
                    self.directory / name,
                    pdk_resources.resources(),
                )
                deck = next(
                    d for d in report.decks if d.configuration.id == "klayout_drc"
                )
                marked = {r.name: r for r in deck.rules if r.violations}
                levels = (1, 2, 3) if kind == "upper_eol" else tuple(f.VIAS)
                expected = (
                    {
                        f"V{level}.{'3a' if level == 1 else '3b'}"
                        if suffix == "3"
                        else f"V{level}.{suffix}"
                        for level in levels
                    }
                    if bad
                    else set()
                )
                if bad and coupled_suffix:
                    expected.update(f"V{level}.{coupled_suffix}" for level in levels)
                self.assertEqual(set(marked), expected)
                for rule in marked.values():
                    level = int(rule.name[1])
                    for violation in rule.violations:
                        for place in violation.places:
                            self.assertEqual(place.cell, "fixture")
                            self.assertGreaterEqual(place.bounds_nm.x0, level * 100_000)
                            self.assertLess(place.bounds_nm.x1, (level + 1) * 100_000)

    def test_vn1(self) -> None:
        """All four via sizes use the same 255/260 nm edge-length boundary."""
        self.check_via("size", "1")

    def test_vn2a(self) -> None:
        """Edge and diagonal pairs distinguish Euclidean via spacing.

        An edge gap straddles 260 nm by one grid step; 180/185 nm
        diagonal offsets straddle its Euclidean limit.
        """
        self.check_via("space", "2a")
        self.check_via("corner_space", "2a")

    def test_vn2b(self) -> None:
        """A 4x4 array at 355/360 nm selects the array-only rule.

        Every gap exceeds the ordinary 260 nm figure; broad metal pads
        keep enclosure checks out of the result.
        """
        self.check_via("array", "2b")

    def test_vn3(self) -> None:
        """Lower-metal zero/10 nm overlap differs between V1 and V2–V4.

        Broad pads prevent the EOL and adjacent-edge exceptions from
        firing, isolating each level's base enclosure output.
        """
        self.check_via("lower_overlap", "3")

    def test_vn4(self) -> None:
        """Upper-metal overlap at 5/10 nm isolates each base Vn.4a output."""
        self.check_via("upper_overlap", "4a")

    def test_vn3i_end_of_line(self) -> None:
        """A 335/340 nm lower line has 55/60 nm EOL overlap.

        Below 340 nm, the 260 nm via necessarily leaves one adjacent
        side under 40 nm; the deck also reports Vn.3d. The meeting case
        has 40 nm sides and exactly 60 nm EOL overlap.
        """
        self.check_via("lower_eol", "3c", coupled_suffix="3d")

    def test_vn3ii_adjacent_edge(self) -> None:
        """A lower pad has 35 nm one-side, 55/60 nm adjacent EOL overlap.

        Its 400 nm width stays above the narrow-line EOL selector.
        """
        self.check_via("lower_adjacent", "3d")

    def test_vn4i_end_of_line(self) -> None:
        """Via1-3 upper lines have 55/60 nm EOL overlap.

        At 335 nm width the adjacent-edge output is unavoidable; 340 nm
        meets both. Via4's MetalTop cannot be <340 nm in variant D.
        """
        self.check_via("upper_eol", "4b", coupled_suffix="4c")

    def test_vn4ii_adjacent_edge(self) -> None:
        """Upper metals have 35 nm one-side, 55/60 nm EOL overlap.

        Lines are broad enough to avoid the narrow-line selector; the
        Via4 MetalTop line also meets its own 440 nm minimum width.
        """
        self.check_via("upper_adjacent", "4c")

    def check_dummy(
        self, kind: str, output: set[str], inside_output: set[str] | None = None
    ) -> None:
        for relation in ("inside", "breaking", "meeting"):
            with self.subTest(kind=kind, relation=relation):
                name = f"dummy_{kind}_{relation}"
                gds = self.directory / f"{name}.gds"
                f.dummy(gds, kind, relation)
                report = runner.check(
                    pdk_resources.rule_configuration(),
                    gds,
                    "fixture",
                    self.directory / name,
                    pdk_resources.resources(),
                )
                marked = {r.name for d in report.decks for r in d.rules if r.violations}
                expected = output if relation == "breaking" else set()
                if relation == "inside" and inside_output is not None:
                    expected = inside_output
                self.assertEqual(marked, expected)

    def test_dcf11a_containment_gap(self) -> None:
        """NDMY containment escapes DCF.11a's separation expression.

        The same 1 um dummy at 3.495/3.500 um from NDMY proves the
        category is live and distinguishes the strict spacing boundary.
        """
        self.check_dummy("ndmy", {"DCF.11a"})

    def test_dpf14_containment_gap(self) -> None:
        """IND_MK containment escapes DPF.14 despite its 3 um spacing.

        DCF.13 reports the dummy COMP overlap inside IND_MK.
        The nearby control activates DPF.14 and DCF.12 because a dummy
        poly over dummy COMP is required by the deck's DPF.1 context.
        """
        self.check_dummy("ind", {"DPF.14", "DCF.12"}, {"DCF.13"})

    def test_dm3_containment_gap(self) -> None:
        """Circuit M1 containing dummy M1 escapes DM1.3's separation.

        The same layers at 1.995/2.000 um prove the category is live.
        """
        self.check_dummy("metal", {"DM1.3"})

    def test_dm8_containment_gap(self) -> None:
        """PMNDMY containing dummy M1 escapes DM1.8's separation.

        The same layers at 5.995/6.000 um prove the category is live.
        """
        self.check_dummy("pmndmy", {"DM1.8"})

    def check_dummy_exclude(
        self, kind: str, output: str, meeting_output: str | None = None
    ) -> None:
        for bad in (True, False):
            with self.subTest(kind=kind, bad=bad):
                name = f"dummy_exclude_{kind}_{bad}"
                gds = self.directory / f"{name}.gds"
                f.dummy_exclude(gds, kind, bad)
                report = runner.check(
                    pdk_resources.rule_configuration(),
                    gds,
                    "fixture",
                    self.directory / name,
                    pdk_resources.resources(),
                )
                marked = {r.name for d in report.decks for r in d.rules if r.violations}
                expected = (
                    {output} if bad else ({meeting_output} if meeting_output else set())
                )
                self.assertEqual(marked, expected)

    def test_de2(self) -> None:
        """NDMY strips at 795/800 nm isolate the exclusion width figure."""
        self.check_dummy_exclude("width", "DE.2")

    def test_de3(self) -> None:
        """NDMY at 14999.5/15000/15000.5 um2 brackets the maximum.

        The exact maximum passes. A 75 by 200.005 um mark, over the
        maximum with one side under 80 um, reports: the deck reads (c)'s
        maximum over (d)'s condition on the sides, which contradicts it
        (gf180-manual-de3).
        """
        for width, height, expected in (
            (100, 149.995, set()),
            (100, 150, set()),
            (100, 150.005, {"DE.3"}),
            (75, 200.005, {"DE.3"}),
        ):
            with self.subTest(width=width, height=height):
                gds = self.directory / f"dummy_exclude_area_{width}_{height}.gds"
                f.dummy_exclude(
                    gds, "area", False, area_width=width, area_height=height
                )
                self.assertEqual(self.marked(gds), expected)

    def test_gf180_de3_equality(self) -> None:
        """An NDMY of exactly 15000 um2 meets DE.3's maximum.

        A 100 by 150 um mark and a 75 by 200 um one pass, which the
        pinned deck reported (gf180-de3-equality); one 5 nm step longer,
        each reports.
        """
        for width, height in ((100, 150), (75, 200)):
            for step, expected in ((0, set()), (0.005, {"DE.3"})):
                with self.subTest(width=width, height=height + step):
                    gds = self.directory / f"de3_equality_{width}_{height + step}.gds"
                    f.dummy_exclude(
                        gds, "area", False, area_width=width, area_height=height + step
                    )
                    self.assertEqual(self.marked(gds), expected)

    def test_de3_corner_touching(self) -> None:
        """Two NDMY rectangles meeting at a corner alone merge for DE.3.

        At 100 by 75 um each (15000 um2 combined), DE.3 passes; one 5 nm
        step taller on the second (15000.5 um2), DE.3 reports; separated
        by 5 nm at 15500 um2 combined, they stay two shapes and DE.3
        passes. The corner pinch itself reports DE.2 and DE.4.
        """
        for label, height, gap, expected in (
            ("exact", 75, 0, {"DE.2", "DE.4"}),
            ("over", 75.005, 0, {"DE.2", "DE.3", "DE.4"}),
            ("apart", 80, 0.005, {"DE.4"}),
        ):
            with self.subTest(case=label):
                gds = self.directory / f"de3_corner_{label}.gds"
                f.dummy_exclude(
                    gds,
                    "area_corner",
                    False,
                    area_height=height,
                    corner_gap=gap,
                )
                self.assertEqual(self.marked(gds), expected)

    def test_de4(self) -> None:
        """Two 1 um NDMY squares straddle 20 um spacing by one step."""
        self.check_dummy_exclude("space", "DE.4")

    def test_de4_notch(self) -> None:
        """A U of NDMY with a 19.995/20 um mouth is one polygon's notch.

        Three rectangles merge into it, and one boundary draws it turned
        a quarter; DE.4's space check measures the mouth of each.
        """
        self.check_dummy_exclude("notch", "DE.4")
        self.check_dummy_exclude("notch_outline", "DE.4")

    def check_mim(
        self, kind: str, output: str, coupled_output: str | None = None
    ) -> None:
        for bad in (True, False):
            with self.subTest(kind=kind, bad=bad):
                name = f"mim_{kind}_{bad}"
                gds = self.directory / f"{name}.gds"
                f.mim(gds, kind, bad)
                report = runner.check(
                    pdk_resources.rule_configuration(),
                    gds,
                    "fixture",
                    self.directory / name,
                    pdk_resources.resources(),
                )
                marked = {r.name for d in report.decks for r in d.rules if r.violations}
                expected = (
                    ({output, coupled_output} if coupled_output else {output})
                    if bad
                    else set()
                )
                self.assertEqual(marked, expected)

    def test_mimtm6(self) -> None:
        """Two 25 um2 FuseTop plates straddle 600 nm Euclidean space.

        One broad Metal4 bottom plate keeps each MIM enclosure legal.
        """
        self.check_mim("space", "MIMTM.6")

    def test_mimtm5(self) -> None:
        """A bottom-plate Via4 at 395/400 nm from FuseTop checks spacing.

        The cut has broad Metal4 and MetalTop enclosure and stays outside
        the top plate in both variants.
        """
        self.check_mim("top_to_bottom_via", "MIMTM.5")

    def test_mimtm2(self) -> None:
        """A Via4 in the virtual bottom plate has 395/400 nm M4 overlap.

        It sits 400 nm outside FuseTop, satisfying the separate top-to-via
        spacing check while remaining in the 1.06 um virtual plate.
        """
        self.check_mim("bottom_via_overlap", "MIMTM.2")

    def test_mimtm1(self) -> None:
        """Routing Metal4 is 1195/1200 nm from the MIM bottom plate.

        Both M4 pieces are farther apart than the ordinary M4 spacing
        figure; the bottom plate's virtual region selects this rule.
        """
        self.check_mim("bottom_to_routing", "MIMTM.1")

    def test_mimtm3(self) -> None:
        """Metal4 extends 595/600 nm past FuseTop on one side."""
        self.check_mim("bottom_overlap", "MIMTM.3")

    def test_mimtm4(self) -> None:
        """A Via4 inside FuseTop has 395/400 nm top-plate enclosure."""
        self.check_mim("top_via_overlap", "MIMTM.4")

    def test_mimtm7(self) -> None:
        """CAP_MK missing one 5 nm FuseTop edge tests zero enclosure."""
        self.check_mim("mark", "MIMTM.7")

    def test_mimtm8a(self) -> None:
        """A 5 um square meets 25 um2; shrinking one edge breaks it."""
        self.check_mim("min_area", "MIMTM.8a")

    def test_mimtm8b(self) -> None:
        """A 100 um square meets 10000 um2; 100.005 um breaks it.

        The valid Metal4 bottom plate necessarily activates MIMTM.11 at
        the breaking size, since that output repeats the same area limit.
        """
        self.check_mim("max_area", "MIMTM.8b", coupled_output="MIMTM.11")

    def test_mimtm9(self) -> None:
        """Two Via4 cuts inside FuseTop straddle 500 nm spacing.

        Broad Metal4 and MetalTop pads satisfy ordinary via enclosures.
        """
        self.check_mim("via_space", "MIMTM.9")

    def test_mimtm10_coded_footprint(self) -> None:
        """Via3 under FuseTop exercises the PDK's coded MIMTM.10 part.

        A broad lower Metal3 pad satisfies ordinary via enclosure; the
        meeting fixture has the same valid MIM without the forbidden cut.
        """
        self.check_mim("lower_via_under_top", "MIMTM.10")

    def test_mimtm11(self) -> None:
        """Two valid caps share M4 at exactly 10000/10001 um2 total.

        Each FuseTop is under the individual 10000 um2 maximum, so only
        the shared-plate limit distinguishes the two fixtures.
        """
        self.check_mim("shared_bottom_area", "MIMTM.11")

    def check_poly_resistor(self, kind: str, output: str, plus: bool) -> None:
        for bad in (True, False):
            with self.subTest(kind=kind, bad=bad):
                name = f"{'plus' if plus else 'low'}_resistor_{kind}_{bad}"
                gds = self.directory / f"{name}.gds"
                if plus:
                    f.plus_resistor(gds, kind, bad)
                else:
                    f.low_resistor(gds, kind, bad)
                report = runner.check(
                    pdk_resources.rule_configuration(),
                    gds,
                    "fixture",
                    self.directory / name,
                    pdk_resources.resources(),
                )
                marked = {r.name for d in report.decks for r in d.rules if r.violations}
                self.assertEqual(marked, {output} if bad else set())

    def check_low_resistor(self, kind: str, output: str) -> None:
        self.check_poly_resistor(kind, output, plus=False)

    def check_plus_resistor(self, kind: str, output: str) -> None:
        self.check_poly_resistor(kind, output, plus=True)

    def test_lres1(self) -> None:
        """The Nplus resistor strip straddles 800 nm width by one grid step."""
        self.check_low_resistor("width", "LRES.1")

    def test_lres2(self) -> None:
        """Two resistor strips within one SAB have 395/400 nm spacing.

        One common SAB keeps its own spacing check from obscuring the
        resistor-specific spacing output.
        """
        self.check_low_resistor("space", "LRES.2")

    def test_lres3(self) -> None:
        """A PCOMP tap is 595/600 nm from the Nplus resistor body."""
        self.check_low_resistor("to_comp", "LRES.3")

    def test_lres4(self) -> None:
        """Unrelated field Poly2 is 595/600 nm from the resistor.

        SAB extends only 280 nm beyond the resistor, leaving its own
        field-poly spacing beyond 300 nm in both variants.
        """
        self.check_low_resistor("to_poly", "LRES.4")

    def test_lres5(self) -> None:
        """Nplus has 295/300 nm overlap on one side of the resistor."""
        self.check_low_resistor("implant_overlap", "LRES.5")

    def test_lres6_coded_width(self) -> None:
        """SAB extends 275/280 nm beyond resistor width, the coded part."""
        self.check_low_resistor("sab_overlap", "LRES.6")

    def test_lres7(self) -> None:
        """A legal Poly2 contact is 215/220 nm from the resistor SAB."""
        self.check_low_resistor("contact_space", "LRES.7")

    def test_lres9a_coded_alignment(self) -> None:
        """A RES_MK edge shifted 5 nm inside Poly2 triggers the coded part.

        The meeting marker coincides with the SAB-defined body edge;
        absent marking is a separate uncoded case in the ledger.
        """
        self.check_low_resistor("mark_alignment", "LRES.9a")

    def test_pres1(self) -> None:
        """Pplus resistor width at 795/800 nm tests its exact limit."""
        self.check_plus_resistor("width", "PRES.1")

    def test_pres2(self) -> None:
        """Two Pplus resistor strips straddle 400 nm within one SAB."""
        self.check_plus_resistor("space", "PRES.2")

    def test_pres3(self) -> None:
        """A legal NCOMP is 595/600 nm from the Pplus resistor.

        Its own substrate tap is distant enough not to affect the gap.
        """
        self.check_plus_resistor("to_comp", "PRES.3")

    def test_pres4(self) -> None:
        """Unrelated field Poly2 has 595/600 nm Pplus resistor space."""
        self.check_plus_resistor("to_poly", "PRES.4")

    def test_pres5(self) -> None:
        """Pplus implant has 295/300 nm overlap on one resistor edge."""
        self.check_plus_resistor("implant_overlap", "PRES.5")

    def test_pres6_coded_width(self) -> None:
        """SAB has 275/280 nm Pplus resistor width overlap."""
        self.check_plus_resistor("sab_overlap", "PRES.6")

    def test_gf180_zero_distance(self) -> None:
        """A SAB flush with a resistor's Poly2 edge breaks its width overlap.

        SB.9 drops zero-distance errors (gf180-zero-distance); PRES.6 and
        HRES.9 report a SAB flush with one long edge of the Pplus and the
        high resistor's Poly2, and with both, and SB.10 the edge's Poly2
        extension beyond the SAB, zero.
        """
        for kind in ("sab_flush", "sab_flush_both"):
            for name, draw, output in (
                ("pres", f.plus_resistor, "PRES.6"),
                ("hres", f.high_resistor, "HRES.9"),
            ):
                with self.subTest(kind=kind, resistor=name):
                    gds = self.directory / f"zero_distance_{name}_{kind}.gds"
                    draw(gds, kind, False)
                    self.assertEqual(self.marked(gds), {output, "SB.10"})

    def test_pres7(self) -> None:
        """A legal Poly2 contact is 215/220 nm from Pplus resistor SAB."""
        self.check_plus_resistor("contact_space", "PRES.7")

    def test_pres9a_coded_alignment(self) -> None:
        """RES_MK shifted 5 nm catches the coded Pplus marker alignment."""
        self.check_plus_resistor("mark_alignment", "PRES.9a")

    def test_lres9b_pres9b_hres12b(self) -> None:
        """RES_MK area and side lengths bracket the large-mark selector.

        Area below and at 15000 um2 must not activate the 20 um gap;
        15000.5 um2 does. One side below, at and above 80 um shows that
        the deck selects a single long edge, as the ledger describes.
        The three routines use the same unqualified RES_MK expression.
        """
        outputs = {"LRES.9b", "PRES.9b", "HRES.12b"}
        for width, height, gap, expected in (
            (100, 149.995, 19.995, set()),
            (100, 150, 19.995, set()),
            (100, 150.005, 19.995, outputs),
            (100, 150.005, 20, set()),
            (79.995, 190, 19.995, outputs),
            (80, 190, 19.995, outputs),
            (80.005, 190, 19.995, outputs),
        ):
            with self.subTest(width=width, height=height, gap=gap):
                name = f"large_res_mark_{width}_{height}_{gap}"
                gds = self.directory / f"{name}.gds"
                f.large_res_mark(gds, width, height, gap)
                report = runner.check(
                    pdk_resources.rule_configuration(),
                    gds,
                    "fixture",
                    self.directory / name,
                    pdk_resources.resources(),
                )
                marked = {r.name for d in report.decks for r in d.rules if r.violations}
                self.assertEqual(marked, expected)

    def check_high_resistor(self, kind: str, output: str) -> None:
        for bad in (True, False):
            with self.subTest(kind=kind, bad=bad):
                name = f"high_resistor_{kind}_{bad}"
                gds = self.directory / f"{name}.gds"
                f.high_resistor(gds, kind, bad)
                report = runner.check(
                    pdk_resources.rule_configuration(),
                    gds,
                    "fixture",
                    self.directory / name,
                    pdk_resources.resources(),
                )
                marked = {r.name for d in report.decks for r in d.rules if r.violations}
                self.assertEqual(marked, {output} if bad else set())

    def test_hres2(self) -> None:
        """A high resistor Poly2 strip straddles 1 um width by one step."""
        self.check_high_resistor("width", "HRES.2")

    def check_high_resistor_pair(self, kind: str, output: str) -> None:
        for bad in (True, False):
            with self.subTest(kind=kind, bad=bad):
                name = f"high_resistor_pair_{kind}_{bad}"
                gds = self.directory / f"{name}.gds"
                f.high_resistor_pair(gds, kind, bad)
                report = runner.check(
                    pdk_resources.rule_configuration(),
                    gds,
                    "fixture",
                    self.directory / name,
                    pdk_resources.resources(),
                )
                marked = {r.name for d in report.decks for r in d.rules if r.violations}
                self.assertEqual(marked, {output} if bad else set())

    def test_hres1(self) -> None:
        """Two RESISTOR markers at 395/400 nm select marker spacing.

        Their Poly2 and SAB shapes are farther apart than their own
        spacing figures, so this isolates the RESISTOR-layer check.
        """
        self.check_high_resistor_pair("marker_space", "HRES.1")

    def test_hres3(self) -> None:
        """Two Poly2 strips at 395/400 nm share one RESISTOR marker.

        The common marker and SAB avoid their mutual-spacing outputs.
        """
        self.check_high_resistor_pair("poly_space", "HRES.3")

    def test_hres4(self) -> None:
        """RESISTOR marker encloses one Poly2 side by 395/400 nm."""
        self.check_high_resistor("resistor_overlap", "HRES.4")

    def test_hres5(self) -> None:
        """Unrelated field Poly2 is 295/300 nm from RESISTOR marker."""
        self.check_high_resistor("to_poly", "HRES.5")

    def test_hres6(self) -> None:
        """A legal NCOMP is 295/300 nm from RESISTOR marker."""
        self.check_high_resistor("to_comp", "HRES.6")

    def test_hres7(self) -> None:
        """Pplus head implant has 195/200 nm contact enclosure."""
        self.check_high_resistor("pplus_contact_overlap", "HRES.7")

    def test_hres8(self) -> None:
        """A legal Poly2 contact is 215/220 nm from high-resistor SAB."""
        self.check_high_resistor("contact_space", "HRES.8")

    def test_hres9_coded_width(self) -> None:
        """SAB's high-resistor width overlap straddles 280 nm."""
        self.check_high_resistor("sab_overlap", "HRES.9")

    def test_hres10(self) -> None:
        """Pplus head overlaps SAB by exactly 100/105 nm.

        RES_MK follows the Pplus edge, so alignment remains valid.
        """
        self.check_high_resistor("pplus_sab_overlap", "HRES.10")

    def test_hres12a_coded_alignment(self) -> None:
        """RES_MK moved 5 nm off the Pplus-defined body edge fires."""
        self.check_high_resistor("mark_alignment", "HRES.12a")

    def check_transistor(
        self,
        kind: str,
        output: str,
        p_channel: bool = False,
        medium_voltage: bool = False,
        coupled_output: str | None = None,
    ) -> None:
        for bad in (True, False):
            with self.subTest(
                kind=kind, bad=bad, p_channel=p_channel, medium_voltage=medium_voltage
            ):
                name = f"transistor_{kind}_{p_channel}_{medium_voltage}_{bad}"
                gds = self.directory / f"{name}.gds"
                f.transistor(gds, kind, bad, p_channel, medium_voltage)
                report = runner.check(
                    pdk_resources.rule_configuration(),
                    gds,
                    "fixture",
                    self.directory / name,
                    pdk_resources.resources(),
                )
                marked = {r.name for d in report.decks for r in d.rules if r.violations}
                expected = (
                    ({output, coupled_output} if coupled_output else {output})
                    if bad
                    else set()
                )
                self.assertEqual(marked, expected)

    def test_pl2(self) -> None:
        """N-gate length straddles LV 280 and 6 V 700 nm limits.

        A broad active channel and legal poly ends isolate gate width.
        """
        self.check_transistor("gate_length", "PL.2_LV")
        self.check_transistor("gate_length", "PL.2_MV", medium_voltage=True)

    def test_pl4_coded_endcap(self) -> None:
        """A gate's lower Poly2 end has 215/220 nm active extension.

        Both LV and Dualgate gates have legal channel length; the source
        checks this end cap while its other manual cases remain partial.
        """
        self.check_transistor("poly_endcap", "PL.4_LV")
        self.check_transistor("poly_endcap", "PL.4_MV", medium_voltage=True)

    def test_pl4_marker_boundary_gap(self) -> None:
        """Remote OTP/YMTP interactions hide 215 nm ordinary end caps.

        LV/MV 220 nm controls pass; removing only the marker restores the
        native finding below the limit. The own deck fills neither loss.
        """
        for marker in (None, (173, 5), (86, 17)):
            for medium_voltage in (False, True):
                self.check_transistor_marker_boundary(
                    "poly_endcap", marker, medium_voltage
                )

    def test_df6_marker_boundary_gap(self) -> None:
        """Remote OTP/YMTP/SRAM interactions hide 395 nm MV S/D margins.

        Exact 400 nm controls pass, and marker-free undersized controls
        restore DF.6_MV. The own deck misses these conventional margins.
        """
        for marker in (None, (173, 5), (86, 17), (108, 5)):
            self.check_transistor_marker_boundary("comp_gate_extension", marker, True)

    def check_transistor_marker_boundary(
        self, kind: str, marker: tuple[int, int] | None, medium_voltage: bool
    ) -> None:
        for bad in (True, False):
            with self.subTest(kind=kind, marker=marker, mv=medium_voltage, bad=bad):
                name = f"transistor_boundary_{kind}_{marker}_{medium_voltage}_{bad}"
                gds = self.directory / f"{name}.gds"
                f.transistor_marker_boundary(
                    gds, kind, bad, marker=marker, medium_voltage=medium_voltage
                )
                report = runner.check(
                    pdk_resources.rule_configuration(),
                    gds,
                    "fixture",
                    self.directory / name,
                    pdk_resources.resources(),
                )
                rule = "PL.4" if kind == "poly_endcap" else "DF.6"
                voltage = "MV" if medium_voltage else "LV"
                expected = {f"{rule}_{voltage}"} if bad and marker is None else set()
                for deck in report.decks:
                    self.assertEqual(
                        {r.name for r in deck.rules if r.violations},
                        expected if deck.configuration.id == "klayout_drc" else set(),
                        deck.configuration.id,
                    )

    def test_pl5a_pl5b_field_spacing(self) -> None:
        """A 95/100 nm field-poly gap tests both identically coded outputs.

        The upstream source uses the same separation expression for the
        related and unrelated labels, so both must accompany this fixture.
        """
        for bad in (True, False):
            with self.subTest(bad=bad):
                name = f"field_poly_comp_{bad}"
                gds = self.directory / f"{name}.gds"
                f.field_poly_comp(gds, bad)
                report = runner.check(
                    pdk_resources.rule_configuration(),
                    gds,
                    "fixture",
                    self.directory / name,
                    pdk_resources.resources(),
                )
                marked = {r.name for d in report.decks for r in d.rules if r.violations}
                self.assertEqual(marked, {"PL.5a_LV", "PL.5b_LV"} if bad else set())

    def test_pl5a_pl5b_marker_boundary_gap(self) -> None:
        """OTP/YMTP interactions hide ordinary-region LV/MV COMP gaps.

        The 95/295 nm gaps lie far outside the marker. Removing only the
        marker restores both native findings; exact 100/300 nm controls
        pass. MV YMTP touches an edge rather than overlapping, avoiding
        its separate interconnect prohibition. The own deck fills none.
        """
        for marker in (None, (173, 5), (86, 17)):
            for medium_voltage in (False, True):
                for bad in (True, False):
                    with self.subTest(marker=marker, mv=medium_voltage, bad=bad):
                        name = f"field_poly_boundary_{marker}_{medium_voltage}_{bad}"
                        gds = self.directory / f"{name}.gds"
                        f.field_poly_marker_boundary(
                            gds, bad, marker=marker, medium_voltage=medium_voltage
                        )
                        report = runner.check(
                            pdk_resources.rule_configuration(),
                            gds,
                            "fixture",
                            self.directory / name,
                            pdk_resources.resources(),
                        )
                        marked = {
                            r.name
                            for d in report.decks
                            for r in d.rules
                            if r.violations
                        }
                        voltage = "MV" if medium_voltage else "LV"
                        expected = (
                            {f"PL.5a_{voltage}", f"PL.5b_{voltage}"}
                            if bad and marker is None
                            else set()
                        )
                        self.assertEqual(marked, expected)

    def test_pl6_gate_bend(self) -> None:
        """A 90 degree L gate is forbidden; a straight gate meets PL.6.

        Both extend past the active boundary and have legal width. The
        bend's legal end cap also draws the own deck's duplicate DF.6.
        """
        for bad in (True, False):
            with self.subTest(bad=bad):
                name = f"poly_bend_{bad}"
                gds = self.directory / f"{name}.gds"
                f.poly_bend(gds, bad)
                report = runner.check(
                    pdk_resources.rule_configuration(),
                    gds,
                    "fixture",
                    self.directory / name,
                    pdk_resources.resources(),
                )
                marked = {r.name for d in report.decks for r in d.rules if r.violations}
                self.assertEqual(marked, {"PL.6", "DF.6_LV"} if bad else set())

    def test_np5a(self) -> None:
        """Nplus overlaps the N-channel gate by 225/230 nm at one edge."""
        self.check_transistor("implant_gate_overlap", "NP.5a")

    def test_pp5a(self) -> None:
        """Pplus overlaps a well-formed P-channel gate by 225/230 nm."""
        self.check_transistor("implant_gate_overlap", "PP.5a", p_channel=True)

    def test_df6_coded_gate_extension(self) -> None:
        """NCOMP extends 235/240 nm LV and 395/400 nm at Dualgate.

        Poly2 gate length and implant overlap stay legal on both sides;
        the test covers the source's ordinary gate-extension geometry.
        """
        self.check_transistor("comp_gate_extension", "DF.6_LV")
        self.check_transistor("comp_gate_extension", "DF.6_MV", medium_voltage=True)

    def test_df2a_channel_width(self) -> None:
        """Gate channel width straddles 220/300 nm at LV and Dualgate.

        DF.1a necessarily reports the same narrow COMP: its whole-active
        width figure equals the channel figure in both voltage classes.
        """
        self.check_transistor("channel_width", "DF.2a_LV", coupled_output="DF.1a_LV")
        self.check_transistor(
            "channel_width", "DF.2a_MV", medium_voltage=True, coupled_output="DF.1a_MV"
        )

    def test_np5b(self) -> None:
        """Nplus extends 155/160 nm past ordinary NCOMP on one side.

        The gate is far from that edge, keeping NP.5a satisfied.
        """
        self.check_transistor("implant_comp_extension", "NP.5b")

    def test_pp5b(self) -> None:
        """Pplus extends 155/160 nm past PCOMP inside Nwell.

        PP.5dii uses the same 160 nm enclosure on this Nwell-side edge,
        so the deck necessarily reports both outputs in the breaking case.
        """
        self.check_transistor(
            "implant_comp_extension",
            "PP.5b",
            p_channel=True,
            coupled_output="PP.5dii",
        )

    def check_unsalicided_poly_implant(self, implant: int, output: str) -> None:
        for bad in (True, False):
            with self.subTest(implant=implant, bad=bad):
                name = f"unsalicided_poly_implant_{implant}_{bad}"
                gds = self.directory / f"{name}.gds"
                f.unsalicided_poly_implant(gds, implant, bad)
                report = runner.check(
                    pdk_resources.rule_configuration(),
                    gds,
                    "fixture",
                    self.directory / name,
                    pdk_resources.resources(),
                )
                marked = {r.name for d in report.decks for r in d.rules if r.violations}
                self.assertEqual(marked, {output} if bad else set())

    def test_np9(self) -> None:
        """Nplus overlap of unsalicided Poly2 straddles 180 nm.

        No RES_MK is present, keeping resistor-specific checks out.
        """
        self.check_unsalicided_poly_implant(f.NPLUS, "NP.9")

    def test_np10_pp10_unsalicided_comp(self) -> None:
        """Nplus and Pplus enclosure of SAB-covered active straddle 180 nm.

        The opposite sides have generous implant overlap, while SAB
        surrounds active by 300 nm so its own relation passes.
        """
        for implant, output in ((f.NPLUS, "NP.10"), (f.PPLUS, "PP.10")):
            for bad in (True, False):
                with self.subTest(implant=implant, bad=bad):
                    name = f"unsalicided_comp_implant_{implant}_{bad}"
                    gds = self.directory / f"{name}.gds"
                    f.unsalicided_comp_implant(gds, implant, bad)
                    report = runner.check(
                        pdk_resources.rule_configuration(),
                        gds,
                        "fixture",
                        self.directory / name,
                        pdk_resources.resources(),
                    )
                    marked = {
                        r.name for d in report.decks for r in d.rules if r.violations
                    }
                    self.assertEqual(marked, {output} if bad else set())

    def test_np10_pp10_uncovered_comp_edge(self) -> None:
        """DF.12 rejects COMP outside both implants when NP/PP.10 cannot."""
        for implant, output in ((f.NPLUS, "NP.10"), (f.PPLUS, "PP.10")):
            with self.subTest(implant=implant):
                name = f"unsalicided_comp_outside_{implant}"
                gds = self.directory / f"{name}.gds"
                f.unsalicided_comp_implant(gds, implant, False, outside=True)
                report = runner.check(
                    pdk_resources.rule_configuration(),
                    gds,
                    "fixture",
                    self.directory / name,
                    pdk_resources.resources(),
                )
                pdk = next(
                    deck
                    for deck in report.decks
                    if deck.configuration.id == "klayout_drc"
                )
                marked = {item.name for item in pdk.rules if item.violations}
                self.assertIn("DF.12", marked)
                self.assertNotIn(output, marked)

    def test_np10_pp10_opposite_implant_covers_edge(self) -> None:
        """A COMP strip under the opposite implant is not uncovered."""
        for implant, output in ((f.NPLUS, "NP.10"), (f.PPLUS, "PP.10")):
            with self.subTest(implant=implant):
                name = f"unsalicided_comp_opposite_{implant}"
                gds = self.directory / f"{name}.gds"
                f.unsalicided_comp_implant(gds, implant, False, opposite=True)
                report = runner.check(
                    pdk_resources.rule_configuration(),
                    gds,
                    "fixture",
                    self.directory / name,
                    pdk_resources.resources(),
                )
                marked = {r.name for d in report.decks for r in d.rules if r.violations}
                self.assertNotIn("DF.12", marked)
                self.assertNotIn(output, marked)

    def test_np3a_pp3a_opposite_active(self) -> None:
        """A free implant edge straddles 160 nm to opposite active.

        One case places PCOMP in Nwell; the other places NCOMP outside
        Nwell. The PCOMP case also selects NP.3ci because the deck's
        Nwell-sized selector includes the entire well interior.
        """
        for pcomp, output in ((True, "NP.3a"), (False, "PP.3a")):
            for bad in (True, False):
                with self.subTest(pcomp=pcomp, bad=bad):
                    name = f"implant_opposite_{pcomp}_{bad}"
                    gds = self.directory / f"{name}.gds"
                    f.implant_to_opposite_active(gds, pcomp, bad)
                    report = runner.check(
                        pdk_resources.rule_configuration(),
                        gds,
                        "fixture",
                        self.directory / name,
                        pdk_resources.resources(),
                    )
                    marked = {
                        r.name for d in report.decks for r in d.rules if r.violations
                    }
                    expected = (
                        ({output, "NP.3ci"} if pcomp else {output}) if bad else set()
                    )
                    self.assertEqual(marked, expected)

    def test_np3cii_pp3ci_split_contexts(self) -> None:
        """80 and 160 nm gaps check three Nwell-dependent selectors.

        The separate cases have no gate or DNWELL; only their Nwell
        context changes the selected output name.
        """
        for kind, output in (
            ("nplus_to_outside_pcomp", "NP.3cii"),
            ("pplus_to_nwell_ncomp", "PP.3ci"),
            ("pplus_to_well_edge_ncomp", "PP.3cii"),
        ):
            for bad in (True, False):
                with self.subTest(kind=kind, bad=bad):
                    name = f"implant_well_active_{kind}_{bad}"
                    gds = self.directory / f"{name}.gds"
                    f.implant_near_well_active(gds, kind, bad)
                    report = runner.check(
                        pdk_resources.rule_configuration(),
                        gds,
                        "fixture",
                        self.directory / name,
                        pdk_resources.resources(),
                    )
                    marked = {
                        r.name for d in report.decks for r in d.rules if r.violations
                    }
                    self.assertEqual(marked, {output} if bad else set())

    def test_np5d_pp5di_implant_extension(self) -> None:
        """Implant edges straddle 160 or 20 nm in three well contexts.

        The active is fully covered on other sides. Nwell proximity
        selects NP.5di; a deep well selects NP.5dii; its absence selects
        PP.5di for a substrate active body.
        """
        for kind, output in (
            ("nplus_near_well_edge", "NP.5di"),
            ("nplus_inside_well", "NP.5dii"),
            ("pplus_far_from_well", "PP.5di"),
        ):
            for bad in (True, False):
                with self.subTest(kind=kind, bad=bad):
                    name = f"implant_comp_well_{kind}_{bad}"
                    gds = self.directory / f"{name}.gds"
                    f.implant_comp_extension_well(gds, kind, bad)
                    report = runner.check(
                        pdk_resources.rule_configuration(),
                        gds,
                        "fixture",
                        self.directory / name,
                        pdk_resources.resources(),
                    )
                    marked = {
                        r.name for d in report.decks for r in d.rules if r.violations
                    }
                    self.assertEqual(marked, {output} if bad else set())

    def check_unsalicided_poly_to_implant(self, implant: int, output: str) -> None:
        for bad in (True, False):
            with self.subTest(implant=implant, bad=bad):
                name = f"unsalicided_poly_to_implant_{implant}_{bad}"
                gds = self.directory / f"{name}.gds"
                f.unsalicided_poly_to_implant(gds, implant, bad)
                report = runner.check(
                    pdk_resources.rule_configuration(),
                    gds,
                    "fixture",
                    self.directory / name,
                    pdk_resources.resources(),
                )
                marked = {r.name for d in report.decks for r in d.rules if r.violations}
                self.assertEqual(marked, {output, "SB.15a"} if bad else set())

    def test_np7_sb15a(self) -> None:
        """Unrelated Nplus is 175/180 nm from unsalicided Poly2.

        NP.7 and SB.15a use this same separation; both necessarily
        report the breaking gap, while neither reports equality.
        """
        self.check_unsalicided_poly_to_implant(f.NPLUS, "NP.7")

    def test_pp7_sb15a(self) -> None:
        """Unrelated Pplus repeats the 175/180 nm unsalicided gap.

        PP.7 and SB.15a are the two outputs for this Pplus relation.
        """
        self.check_unsalicided_poly_to_implant(f.PPLUS, "PP.7")

    def check_basic(self, kind: str, output: str, medium_voltage: bool = False) -> None:
        for bad in (True, False):
            with self.subTest(kind=kind, bad=bad, medium_voltage=medium_voltage):
                name = f"basic_{kind}_{medium_voltage}_{bad}"
                gds = self.directory / f"{name}.gds"
                f.basic_layer(gds, kind, bad, medium_voltage)
                report = runner.check(
                    pdk_resources.rule_configuration(),
                    gds,
                    "fixture",
                    self.directory / name,
                    pdk_resources.resources(),
                )
                marked = {r.name for d in report.decks for r in d.rules if r.violations}
                self.assertEqual(marked, {output} if bad else set())

    def test_nw1a(self) -> None:
        """LV and Dualgate Nwell strips at 855/860 nm test both selectors."""
        self.check_basic("nwell_width", "NW.1a_LV")
        self.check_basic("nwell_width", "NW.1a_MV", medium_voltage=True)

    def test_nw2b(self) -> None:
        """Uncontacted Nwells straddle 1.4/1.7 um at LV and Dualgate.

        Each well is 2 um wide, so the connectivity-dependent spacing
        output is the only expected violation.
        """
        self.check_basic("nwell_different_potential_space", "NW.2b_LV")
        self.check_basic(
            "nwell_different_potential_space", "NW.2b_MV", medium_voltage=True
        )

    def test_nw1b_coded_marker(self) -> None:
        """RES_MK crosses a 1.995/2 um Nwell in LV and Dualgate context.

        The crossing marker selects the source's resistor derivation;
        other Nwell resistor marking geometries remain partial.
        """
        self.check_basic("nwell_resistor_width", "NW.1b_LV")
        self.check_basic("nwell_resistor_width", "NW.1b_MV", medium_voltage=True)

    def test_nw2a_coded_same_net(self) -> None:
        """Contacted Nwell taps share an M1 net at 595/600 and 735/740 nm.

        The metal bar ties the wells in KLayout's layer-to-net extraction,
        selecting the same-potential output instead of NW.2b.
        """
        self.check_basic("nwell_same_potential_space", "NW.2a_LV")
        self.check_basic("nwell_same_potential_space", "NW.2a_MV", medium_voltage=True)

    def test_df1a(self) -> None:
        """Long COMP strips isolate LV 215/220 and MV 295/300 nm widths."""
        self.check_basic("comp_width", "DF.1a_LV")
        self.check_basic("comp_width", "DF.1a_MV", medium_voltage=True)

    def test_df2b(self) -> None:
        """A 100.005 um square exceeds the 100 um width limit.

        The source erodes by 50 um on all sides, so a long narrow strip
        cannot exercise this maximum-width check.
        """
        self.check_basic("comp_max_width", "DF.2b")

    def test_df3a(self) -> None:
        """Edge and diagonal COMP squares test LV and MV spacing.

        A broad Dualgate contains both MV squares; Nplus and a substrate
        tap supply the ordinary active context.
        """
        self.check_basic("comp_space", "DF.3a_LV")
        self.check_basic("comp_space", "DF.3a_MV", medium_voltage=True)
        self.check_basic("comp_corner_space", "DF.3a_LV")
        self.check_basic("comp_corner_space", "DF.3a_MV", medium_voltage=True)

    def test_df9(self) -> None:
        """A 450 nm square meets 0.2025 um2; a 445 nm side fails.

        Both shapes exceed the ordinary active width minimum.
        """
        self.check_basic("comp_area", "DF.9")

    def test_df10(self) -> None:
        """A 500 by 520 nm hole meets the field-area figure exactly.

        Shortening the hole by one grid step tests a true internal field
        island while the enclosing COMP ring remains wide and covered.
        """
        self.check_basic("comp_hole_area", "DF.10")

    def test_df12(self) -> None:
        """A bare COMP square is forbidden; Nplus coverage makes it legal.

        The legal case has the ordinary nearby substrate tap.
        """
        self.check_basic("comp_uncovered", "DF.12")

    def test_df11_coded_butt_width(self) -> None:
        """NCOMP/PCOMP butted active straddles 300 nm width.

        Both implants cover their COMP halves, and the area and ordinary
        220 nm active width limits are already satisfied.
        """
        self.check_basic("comp_butt_width", "DF.11")

    def test_df11_jogged_butt_edges(self) -> None:
        """The upstream check now measures shared edges on wide COMP.

        Keep the former own-deck 295/300 nm fixtures, two disjoint
        butts, rotations and a mirrored child with the PDK deck alone.
        """
        for draw in (cells.butted_edge, cells.disjoint_butted_edges):
            for length in (0.295, 0.300):
                for rotation in (0, 90):
                    with self.subTest(
                        draw=draw.__name__, length=length, rotation=rotation
                    ):
                        name = f"{draw.__name__}_{length}_{rotation}"
                        gds = self.directory / f"{name}.gds"
                        cells.write(gds, draw(length), rotation, True)
                        report = runner.check(
                            pdk_resources.rule_configuration(),
                            gds,
                            "fixture",
                            self.directory / name,
                            pdk_resources.resources(),
                        )
                        marked = {
                            (deck.configuration.id, rule.name)
                            for deck in report.decks
                            for rule in deck.rules
                            if rule.violations
                        }
                        self.assertEqual(
                            marked,
                            {("klayout_drc", "DF.11")} if length < 0.300 else set(),
                        )

    def test_df16(self) -> None:
        """An NCOMP outside Nwell straddles the 430 nm LV spacing.

        The Ptap is kept far away, and Nplus covers active beyond its
        own extension limit.
        """
        self.check_basic("nwell_to_ncomp", "DF.16_LV")

    def test_df17(self) -> None:
        """A PCOMP outside Nwell straddles the 120 nm LV spacing."""
        self.check_basic("nwell_to_pcomp", "DF.17_LV")

    def test_df14(self) -> None:
        """NCOMP and substrate tap straddle the 20/15 um LV/MV reach.

        Separate covered active squares avoid local spacing and area
        faults; the large Dualgate selects the MV source block. The four
        LU.3 entries cite these same outputs as their sole coded part;
        their y-dependent limits are outside this deck.
        """
        self.check_basic("substrate_tap_distance", "DF.14_LV")
        self.check_basic("substrate_tap_distance", "DF.14_MV", medium_voltage=True)

    def test_df13(self) -> None:
        """Well tap and Pactive straddle the 20/15 um LV/MV reach.

        A single broad Nwell keeps each active body within the well while
        the 5 nm distance change tests its iterative tap growth. The four
        LU.4 entries cite these outputs as their sole coded part; their
        y-dependent limits are outside this deck.
        """
        self.check_basic("nwell_tap_distance", "DF.13_LV")
        self.check_basic("nwell_tap_distance", "DF.13_MV", medium_voltage=True)

    def test_df4c_nwell_pcomp_overlap(self) -> None:
        """PCOMP in Nwell straddles the 430/600 nm LV/MV enclosure.

        A nearby Nwell tap satisfies the independent tap reach check.
        """
        self.check_basic("nwell_pcomp_overlap", "DF.4c_LV")
        self.check_basic("nwell_pcomp_overlap", "DF.4c_MV", medium_voltage=True)

    def test_df4d_coded_nwell_ncomp_overlap(self) -> None:
        """NCOMP in Nwell straddles the coded 120/160 nm enclosure.

        The marked special-device exclusions are outside this fixture's
        scope; this checks both ordinary voltage selectors.
        """
        self.check_basic("nwell_ncomp_overlap", "DF.4d_LV")
        self.check_basic("nwell_ncomp_overlap", "DF.4d_MV", medium_voltage=True)

    def test_pl1(self) -> None:
        """Long field-poly strips test 175/180 nm LV and 195/200 nm MV.

        Dualgate contains the MV strip by more than DV.8's 400 nm figure.
        """
        self.check_basic("poly_width", "PL.1_LV")
        self.check_basic("poly_width", "PL.1_MV", medium_voltage=True)

    def test_pl3a(self) -> None:
        """Edge and corner pairs test Euclidean field-poly spacing.

        Edge gaps are 235/240 nm; diagonal offsets straddle the same
        figure at the closest 5 nm coordinates.
        """
        self.check_basic("poly_space", "PL.3a")
        self.check_basic("poly_corner_space", "PL.3a")

    def test_np1(self) -> None:
        """An implant strip at 395/400 nm isolates minimum Nplus width."""
        self.check_basic("nplus_width", "NP.1")

    def test_np2(self) -> None:
        """Nplus squares straddle 400 nm at edges and diagonal corners."""
        self.check_basic("nplus_space", "NP.2")
        self.check_basic("nplus_corner_space", "NP.2")

    def test_np8a(self) -> None:
        """A 500 by 700 nm Nplus box meets 0.35 um2; 695 nm fails."""
        self.check_basic("nplus_area", "NP.8a")

    def test_np8b(self) -> None:
        """A 500 by 700 nm Nplus hole meets the enclosed-area figure.

        One grid step less makes only the hole area fail; the surrounding
        implant ring meets width and total area requirements.
        """
        self.check_basic("nplus_hole_area", "NP.8b")

    def test_pp1(self) -> None:
        """An implant strip at 395/400 nm isolates minimum Pplus width."""
        self.check_basic("pplus_width", "PP.1")

    def test_pp2(self) -> None:
        """Pplus squares straddle 400 nm at edges and diagonal corners."""
        self.check_basic("pplus_space", "PP.2")
        self.check_basic("pplus_corner_space", "PP.2")

    def test_pp8a(self) -> None:
        """A 500 by 700 nm Pplus box meets 0.35 um2; 695 nm fails."""
        self.check_basic("pplus_area", "PP.8a")

    def test_pp8b(self) -> None:
        """A 500 by 700 nm Pplus hole tests the enclosed-area boundary.

        The broad ring makes its own implant width and area legal.
        """
        self.check_basic("pplus_hole_area", "PP.8b")

    def check_sab(
        self, kind: str, output: str, coupled_output: str | None = None
    ) -> None:
        for bad in (True, False):
            with self.subTest(kind=kind, bad=bad):
                name = f"sab_{kind}_{bad}"
                gds = self.directory / f"{name}.gds"
                f.sab(gds, kind, bad)
                report = runner.check(
                    pdk_resources.rule_configuration(),
                    gds,
                    "fixture",
                    self.directory / name,
                    pdk_resources.resources(),
                )
                deck = next(
                    d for d in report.decks if d.configuration.id == "klayout_drc"
                )
                marked = {r.name for r in deck.rules if r.violations}
                expected = (
                    ({output, coupled_output} if coupled_output else {output})
                    if bad
                    else set()
                )
                self.assertEqual(marked, expected)
                if not bad:
                    self.assertEqual(
                        report.violations,
                        0,
                        [
                            (d.configuration.id, r.name)
                            for d in report.decks
                            for r in d.rules
                            if r.violations
                        ],
                    )

    def test_sb1(self) -> None:
        """A 6 um strip at 415/420 nm isolates SAB width from area."""
        self.check_sab("width", "SB.1")

    def test_sb2(self) -> None:
        """Edge and diagonal square pairs straddle 420 nm Euclidean space."""
        self.check_sab("space", "SB.2")
        self.check_sab("corner_space", "SB.2")

    def test_sb13(self) -> None:
        """A 1 by 2 um rectangle meets exactly 2 um2, one step fails."""
        self.check_sab("area", "SB.13")

    def test_sb3(self) -> None:
        """A separate NCOMP at 215/220 nm tests unrelated active space.

        Nplus covers COMP and a Ptap lies nearby, keeping active checks
        satisfied while SAB has its required width and area.
        """
        self.check_sab("to_comp", "SB.3")

    def test_sb4(self) -> None:
        """A legal contact at 145/150 nm tests SAB-to-contact spacing.

        The broad active and metal surround keep its own contact rules
        legal; active overlaps SAB so SB.3 does not see unrelated COMP.
        """
        self.check_sab("to_contact", "SB.4")

    def test_sb5a(self) -> None:
        """Field Poly2 at 295/300 nm isolates unrelated field spacing."""
        self.check_sab("to_field_poly", "SB.5a")

    def test_sb5b(self) -> None:
        """A gate on related COMP at 275/280 nm checks SB.5b alone.

        Its Poly2 ends and Nplus coverage are legal, while COMP overlaps
        SAB so the unrelated COMP space check does not mask this case.
        """
        self.check_sab("to_comp_poly", "SB.5b")

    def test_sb6(self) -> None:
        """SAB encloses related COMP by 215/220 nm on one edge.

        Broad remaining surrounds and a legal implanted active isolate
        the directional SAB extension check.
        """
        self.check_sab("comp_sab_extension", "SB.6")

    def test_sb7(self) -> None:
        """Related COMP extends 215/220 nm beyond SAB at one edge."""
        self.check_sab("comp_extension", "SB.7")

    def test_sb8(self) -> None:
        """A contact within SAB violates the salicide prohibition.

        SB.4 also explicitly reports overlapping contacts; moving the
        cut to exactly 150 nm outside SAB clears both outputs.
        """
        self.check_sab("contact_inside", "SB.8", coupled_output="SB.4")

    def test_sb10(self) -> None:
        """Poly2 extends 215/220 nm beyond related SAB on one side."""
        self.check_sab("poly_extension", "SB.10")

    def test_sb9_coded_overlap(self) -> None:
        """SAB extends 215/220 nm beyond unsalicided Poly2 width.

        Poly2 extends a full micrometer beyond the SAB body at each
        end, satisfying the separate SB.10 end-cap relation.
        """
        self.check_sab("poly_overlap", "SB.9")

    def check_dualgate(
        self, kind: str, breaking: Iterable[str], meeting: Iterable[str] = ()
    ) -> None:
        for bad, expected in ((True, set(breaking)), (False, set(meeting))):
            with self.subTest(kind=kind, bad=bad):
                gds = self.directory / f"dualgate_{kind}_{bad}.gds"
                f.dualgate(gds, kind, bad)
                self.assertEqual(self.marked(gds), expected)

    def test_dv3(self) -> None:
        """Unrelated NCOMP outside Dualgate straddles 240 nm space."""
        self.check_dualgate("comp_space", {"DV.3"})

    def test_dv6(self) -> None:
        """Dualgate encloses NCOMP by 235/240 nm on one edge."""
        self.check_dualgate("comp_enclosure", {"DV.6"})

    def test_dv7_comp_crossing(self) -> None:
        """NCOMP crossing Dualgate reports DV.6's partial-overlap term and DV.7."""
        self.check_dualgate("comp_crossing", {"DV.6", "DV.7"})

    def test_dv6_dv7_substrate_tap_exemption(self) -> None:
        """PCOMP outside Nwell is exempt from DV.6 and DV.7."""
        self.check_dualgate("substrate_tap_crossing", set(), set())

    def test_dv8(self) -> None:
        """Dualgate encloses field Poly2 by 395/400 nm on one edge."""
        self.check_dualgate("poly_enclosure", {"DV.8"})

    def test_pl9_poly_bridge(self) -> None:
        """Field Poly2 overlapping Dualgate's edge reports PL.9 with DV.8.

        Even a 5 nm overlap triggers both rules, while edge-touching outside
        Dualgate (zero area overlap) and 5 nm clear both pass: DV.8 uses
        not_outside and PL.9 uses and, neither of which selects edge-touching
        Poly2, and no rule spaces outside Poly2 from Dualgate.
        """
        for relation, expected in (
            ("crossing", {"DV.8", "PL.9"}),
            ("overlap_5nm", {"DV.8", "PL.9"}),
            ("touching", set()),
            ("outside", set()),
            ("split", set()),
        ):
            with self.subTest(relation=relation):
                gds = self.directory / f"dualgate_poly_bridge_{relation}.gds"
                f.dualgate_poly_bridge(gds, relation)
                self.assertEqual(self.marked(gds), expected)

    def test_dv9_shared_nwell(self) -> None:
        """One Nwell with both a 3.3 V and a 6 V PMOS gate reports DV.9 alone."""
        self.check_dualgate("shared_nwell", {"DV.9"})

    def test_pl5_by_dualgate_selector(self) -> None:
        """PL.5 selects its LV/MV column by Poly2's Dualgate overlap, not COMP's.

        With Poly2 inside Dualgate and COMP at DV.3's 240 nm outside it,
        300 nm cannot meet DV.8's 400 nm enclosure, so 300 nm reports DV.8
        alone and 295 nm adds PL.5a_MV and PL.5b_MV. With Poly2 outside
        Dualgate beside 6 V COMP, 100 nm cannot meet DV.6's 240 nm enclosure
        without touching Poly2, so 100 nm reports DV.6 alone and 95 nm adds
        PL.5a_LV and PL.5b_LV; 295 nm clears both DV.6 and PL.5_MV.
        """
        cases = (
            (True, 0.295, {"DV.8", "PL.5a_MV", "PL.5b_MV"}),
            (True, 0.300, {"DV.8"}),
            (True, 0.640, set()),
            (False, 0.095, {"DV.6", "PL.5a_LV", "PL.5b_LV"}),
            (False, 0.100, {"DV.6"}),
            (False, 0.295, set()),
        )
        for poly_in_dualgate, gap, expected in cases:
            with self.subTest(poly_in_dualgate=poly_in_dualgate, gap=gap):
                gds = self.directory / f"pl5_dualgate_{poly_in_dualgate}_{gap}.gds"
                f.field_poly_comp_dualgate(
                    gds, poly_in_dualgate=poly_in_dualgate, gap=gap
                )
                self.assertEqual(self.marked(gds), expected)

    def test_nw2_mixed_dualgate(self) -> None:
        """Nwell spacing between a Dualgate well and an outside well.

        The deck computes spacing error polygons enlarged by 1 nm on all
        Nwells at both LV and MV figures, then keeps MV findings overlapping
        Dualgate and LV findings not interacting with Dualgate. When Dualgate
        stops at the well's facing edge (0 nm) or extends beyond it (+200 nm),
        the 1 nm enlargement overlaps Dualgate, so the MV figure (0.74 um
        same-net, 1.70 um different-net) governs and NW.2*_LV is dropped.
        When Dualgate stops 5 nm inside the well's facing edge (-5 nm), the
        error polygon never meets Dualgate and the LV figure (0.60 / 1.40 um)
        governs instead.
        """
        cases = (
            # Same potential: LV=0.60, MV=0.74
            (True, -0.005, 0.595, {"NW.2a_LV"}),
            (True, -0.005, 0.600, set()),
            (True, -0.005, 0.735, set()),
            (True, 0.0, 0.595, {"NW.2a_MV"}),
            (True, 0.0, 0.600, {"NW.2a_MV"}),
            (True, 0.0, 0.735, {"NW.2a_MV"}),
            (True, 0.0, 0.740, set()),
            (True, 0.2, 0.595, {"NW.2a_MV"}),
            (True, 0.2, 0.600, {"NW.2a_MV"}),
            (True, 0.2, 0.735, {"NW.2a_MV"}),
            (True, 0.2, 0.740, set()),
            # Different potential: LV=1.40, MV=1.70
            (False, -0.005, 1.395, {"NW.2b_LV"}),
            (False, -0.005, 1.400, set()),
            (False, -0.005, 1.695, set()),
            (False, 0.0, 1.395, {"NW.2b_MV"}),
            (False, 0.0, 1.400, {"NW.2b_MV"}),
            (False, 0.0, 1.695, {"NW.2b_MV"}),
            (False, 0.0, 1.700, set()),
            (False, 0.2, 1.395, {"NW.2b_MV"}),
            (False, 0.2, 1.400, {"NW.2b_MV"}),
            (False, 0.2, 1.695, {"NW.2b_MV"}),
            (False, 0.2, 1.700, set()),
        )
        for same_net, band_extension, gap, expected in cases:
            with self.subTest(
                same_net=same_net, band_extension=band_extension, gap=gap
            ):
                gds = (
                    self.directory / f"nw2_mixed_{same_net}_{band_extension}_{gap}.gds"
                )
                f.nwell_mixed_dualgate(
                    gds, same_net=same_net, gap=gap, band_extension=band_extension
                )
                self.assertEqual(self.marked(gds), expected)

    def test_df16_df17_cross_column(self) -> None:
        """DF.16 and DF.17 measure only within one Dualgate column."""
        cases = (
            # DF.16 MV same-column control: 0.595/0.600
            (False, "both", 0.595, {"DF.16_MV"}),
            (False, "both", 0.600, set()),
            # DF.16 cross-column (6 V Nwell to 3.3 V NCOMP, and reverse)
            (False, "nwell", 0.425, set()),
            (False, "nwell", 0.430, set()),
            (False, "nwell", 0.595, set()),
            (False, "nwell", 0.600, set()),
            (False, "comp", 0.425, set()),
            (False, "comp", 0.430, set()),
            (False, "comp", 0.595, set()),
            (False, "comp", 0.600, set()),
            # DF.17 MV same-column control: 0.155/0.160
            (True, "both", 0.155, {"DF.17_MV"}),
            (True, "both", 0.160, set()),
            # DF.17 cross-column (6 V Nwell to 3.3 V PCOMP, and reverse)
            (True, "nwell", 0.115, set()),
            (True, "nwell", 0.120, set()),
            (True, "nwell", 0.155, set()),
            (True, "nwell", 0.160, set()),
            (True, "nwell_flush", 0.115, {"DV.3"}),
            (True, "nwell_flush", 0.160, {"DV.3"}),
            (True, "comp", 0.115, set()),
            (True, "comp", 0.120, set()),
            (True, "comp", 0.155, set()),
            (True, "comp", 0.160, set()),
        )
        for pcomp, dualgate_on, gap, expected in cases:
            with self.subTest(pcomp=pcomp, dualgate_on=dualgate_on, gap=gap):
                gds = self.directory / f"df16_df17_{pcomp}_{dualgate_on}_{gap}.gds"
                f.nwell_comp_dualgate(
                    gds, pcomp=pcomp, dualgate_on=dualgate_on, gap=gap
                )
                self.assertEqual(self.marked(gds), expected)


if __name__ == "__main__":
    sharded_unittest.main(by_test=True)
