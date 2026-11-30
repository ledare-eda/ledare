# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Each missing rule has isolated breaking and all-deck passing fixtures."""

from __future__ import annotations

import math
import tempfile
import unittest
from pathlib import Path

import gdstk

from third_party.drc import report_pb2, runner
from third_party.drc.resources import Resources, configuration
from third_party.drc.sky130A import fixtures as f
from third_party.drc.sky130A import fixtures_magic_assumptions as assumptions
from third_party.python import sharded_unittest


class OwnTest(unittest.TestCase):
    def setUp(self) -> None:
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.directory = Path(temporary.name)
        self.serial = 0

    def check(
        self,
        cell: gdstk.Cell,
        rule: str | tuple[str, ...] = "",
        rotation: int = 0,
        mirror: bool = False,
        pdk_error: bool = False,
        precision: float = 1e-9,
        extra_guidelines: tuple[str, ...] = (),
    ) -> report_pb2.Report:
        self.serial += 1
        gds = self.directory / f"{self.serial}.gds"
        f.write(gds, cell, rotation, mirror, precision)
        try:
            report = runner.check(
                configuration("sky130A"),
                gds,
                "fixture",
                self.directory / str(self.serial),
                Resources.for_pdk("sky130A"),
            )
        except runner.ToolError as error:
            logs = sorted((self.directory / str(self.serial)).rglob("*.log"))
            self.fail(
                f"{error}\n"
                + "\n".join("\n".join(p.read_text().splitlines()[-40:]) for p in logs)
            )
        failures = {
            d.configuration.id: {
                r.name or r.description: len(r.violations)
                for r in d.rules
                if r.violations
            }
            for d in report.decks
        }
        own = failures.pop("own")
        # These fixtures predate the terminal and low-Vt-well checks;
        # their separate modules test those outputs with complete devices.
        own.pop("res_high.slot", None)
        own.pop("lvtn.10", None)
        expected = {rule} if isinstance(rule, str) else set(rule)
        expected.discard("")
        guidelines = failures.pop("guidelines")
        expected_guidelines = set(extra_guidelines)
        if "m2.3c" in expected:
            expected_guidelines.add("m2.3c")
            expected.remove("m2.3c")
        self.assertEqual(set(guidelines), expected_guidelines, str(failures))
        self.assertEqual(set(own), expected, str(failures) + str(own))
        if pdk_error:
            self.assertTrue(any(failures.values()), str(failures))
        else:
            self.assertFalse(any(failures.values()), str(failures))
        return report

    def test_field_poly_reports_once(self) -> None:
        """Standalone field POLY's parallel gap to DIFF reports poly.4 alone.

        At 60 nm it is under both poly.4's 0.075 um and PFDSE's 0.065 um;
        PFDSE keeps the corner that poly.4 leaves out, 55 and 25 nm off.
        """
        self.check(assumptions.field_poly_gap(0.060), "poly.4", 90, True)
        self.check(
            assumptions.field_poly_gap(0.055, above=0.025),
            "assumptions.PFDSE",
            90,
            True,
        )

    def test_poly_tap_gap_reports_once(self) -> None:
        """POLY touching TAP reports one rule.

        A resistor's POLY reports poly.9, field and periphery gate POLY
        poly.5, and a core gate's PFTSE, each alone. A gate's tip 5 nm
        over a P+ tap outside N-well reports poly.12 alone.
        """
        for cell, rule in (
            (assumptions.field_poly_gap(0.000, to_tap=True, resistor=True), "poly.9"),
            (assumptions.field_poly_gap(0.000, to_tap=True), "poly.5"),
            (assumptions.attached_field_poly_gap(0.000, to_tap=True), "poly.5"),
            (
                assumptions.attached_field_poly_gap(0.000, to_tap=True, core=True),
                "assumptions.PFTSE",
            ),
            (assumptions.attached_field_poly_gap(-0.005, to_tap=True), "poly.12"),
        ):
            with self.subTest(cell=cell.name, rule=rule):
                self.check(cell, rule, 90, True)

    def test_gate_field_poly_reports_once(self) -> None:
        """A gate's parallel gap to other DIFF reports poly.4 alone.

        At 60 nm it is under both poly.4's 0.075 um and PFDSE's 0.065 um;
        PFDSE keeps the corner that poly.4 leaves out, 55 and 25 nm off.
        """
        self.check(assumptions.attached_field_poly_gap(0.060), "poly.4", 90, True)
        self.check(
            assumptions.attached_field_poly_gap(0.055, above=0.025),
            "assumptions.PFDSE",
            90,
            True,
        )

    def test_licon9(self) -> None:
        """Check distance/overlap outputs, RPM and Magic's covered context.

        Grid boundaries and corners distinguish strict Euclidean spacing;
        child transforms test the same mask operations in every direction.
        """
        for rotation in (0, 90, 180, 270):
            with self.subTest(rotation=rotation):
                self.check(f.contact(0.105), "licon.9", rotation, True)
                self.check(f.contact(0.110), rotation=rotation)
        self.check(f.corner_contact(0.075), "licon.9")
        self.check(f.corner_contact(0.080))
        self.check(f.contact(-0.005), "licon.9")
        self.check(f.contact(0), "licon.9")
        self.check(f.npc(0.095))
        self.check(f.contact(0.105, active=True), "licon.9")

    def test_magic_well_active_distances(self) -> None:
        """Each Magic-only boundary is broken by one grid step and met.

        Separate drawn N+/P+ active tests the dopant selection, while
        a mirrored child checks that the distances have no direction.
        The breaking shapes are cases the former Magic deck caught.
        """
        for rule, limit in (
            ("difftap.9", 0.340),
            ("difftap.10", 0.180),
            ("difftap.11", 0.130),
        ):
            with self.subTest(rule=rule):
                self.check(
                    f.well_active_distance(rule, limit - 0.005),
                    rule,
                    90,
                    True,
                )
                self.check(f.well_active_distance(rule, limit))

    def test_magic_poly3(self) -> None:
        """The resistor body width, rather than its contacts, is sized.

        A 5 nm crossing of 0.330 um reproduces Magic's width case; a
        rotated boundary control rules out an orientation-dependent read.
        """
        self.check(f.resistor_body_width(0.325), "poly.3")
        self.check(f.resistor_body_width(0.330), rotation=90)
        attached = f.resistor_body_width(0.350)
        f.box(attached, "poly", (0.100, 2, 0.250, 3))
        self.check(attached)

    def test_magic_capm7(self) -> None:
        """A joined L and a rectangle distinguish shape from bbox size.

        Magic caught the L; a mirrored child confirms merged geometry
        is judged after placement, with plate enclosure otherwise legal.
        """
        self.check(f.capacitor_shape(False), "capm.7", 90, True)
        self.check(f.capacitor_shape(True))

    def test_magic_nwell4(self) -> None:
        """An empty N-well is caught; one licon on tap suffices.

        The third case tests the published UHVI exemption, and a
        mirrored child checks that contact detection follows geometry.
        """
        self.check(f.well_contacted(False), "nwell.4", 90, True)
        self.check(f.well_contacted(True))
        self.check(f.well_contacted(False, uhvi=True))

    def test_magic_licon14(self) -> None:
        """Diff and tap each test 185/190 nm, then PDK overlap.

        The 5 nm step checks strict spacing. KLayout licon.17 owns
        overlap, which also makes an 85 nm drawn DIFF/POLY channel.
        """
        for tap in (False, True):
            with self.subTest(tap=tap):
                self.check(f.poly_licon_active(0.185, tap), "licon.14")
                self.check(f.poly_licon_active(0.190, tap))
        report = self.check(
            f.poly_licon_active(-0.005),
            ("npc.4", "difftap.2"),
            pdk_error=True,
        )
        klayout = next(
            deck for deck in report.decks if deck.configuration.id == "klayout_drc"
        )
        self.assertIn(
            "licon.17", {rule.name for rule in klayout.rules if rule.violations}
        )

    def test_licon9_two_sided(self) -> None:
        """Both PSDM pairs on opposite sides are checked independently.

        Breaking and meeting left gaps share a contact with the covered
        right gap; transforms check that exclusion depends on the place.
        """
        for rotation in (0, 90):
            for space in (0.105, 0.110):
                report = self.check(
                    f.contact_two_sided(space), "licon.9", rotation, True
                )
                own = next(d for d in report.decks if d.configuration.id == "own")
                places = [p for r in own.rules for v in r.violations for p in v.places]
                self.assertEqual(len(places), 2 if space < 0.110 else 1)
                if space < 0.110 and rotation == 0:
                    self.assertTrue(any(p.bounds_nm.x1 <= 0 for p in places))

    def test_licon2c(self) -> None:
        """Check 505/510 nm, both orientations and the short-end exception.

        Fixed rectangular slots have just two edge classes; these cases
        exercise their classification and the spacing boundary.
        """
        for rotation in (0, 90):
            self.check(f.slots(0.505), "licon.2c", rotation, True)
            self.check(f.slots(0.510), rotation=rotation)
        self.check(f.slots(0.350, ends=True))

    def test_licon2b(self) -> None:
        """Short ends use 350 nm, distinct from the other 510 nm pairs.

        Both orientations, one grid step below and at the figure check
        edge classification and the strict spacing boundary.
        """
        for rotation in (0, 90):
            self.check(f.slots(0.345, ends=True), "licon.2b", rotation, True)
            self.check(f.slots(0.350, ends=True), rotation=rotation)

    def test_licon2d(self) -> None:
        """A slot and square cut share a head at 505 or 510 nm.

        Rotation checks both slot orientations without changing the
        surrounding poly, implant, RPM and NPC context.
        """
        for rotation in (0, 90):
            self.check(f.slot_square(0.505), "licon.2d", rotation, True)
            self.check(f.slot_square(0.510), rotation=rotation)

    def test_x1b(self) -> None:
        """Uncovered marker and pin purposes keep their original vertices.

        An off-grid drawing already belongs to the PDK; one and five
        nanometres distinguish the own threshold after child rotation.
        The seal-ring control fails if its exemption is removed.
        """
        for layer, purpose in ((81, 4), (68, 16)):
            self.check(f.offgrid_purpose(layer, purpose, 0.001), "x.1b", 90)
            self.check(f.offgrid_purpose(layer, purpose, 0.005))
        self.check(f.offgrid_purpose(68, 20, 0.001), pdk_error=True)
        self.check(f.offgrid_purpose(68, 16, 0.001, seal_ring=True))

    def test_x3(self) -> None:
        """Well edges at 73 degrees fail although its corners are legal.

        A 45 degree control and rotated child distinguish edge direction
        from the PDK's polygon corner check.
        """
        self.check(f.sloped_mask(64, 20, False), "x.3", 90, True)
        self.check(f.sloped_mask(64, 20, True))

    def test_x3a(self) -> None:
        """Implant and resistor ID edges expose both corner-check gaps.

        The 45 degree controls pass; rotation checks the other signs of
        the slope, while all vertices stay on the grid.
        """
        for layer, purpose in ((93, 44), (66, 13)):
            self.check(f.sloped_mask(layer, purpose, False), "x.3a", 90, True)
            self.check(f.sloped_mask(layer, purpose, True))

    def test_npc5(self) -> None:
        """95/100 nm and end merges, including their 455/460 nm boundary.

        The legal NPC end merge still breaks poly.9 between its strips;
        455/460 nm distinguish the strict cut-off by one grid step in
        both orientations. A wider gap isolates npc.5 alone.
        """
        for rotation in (0, 90):
            self.check(f.npc(0.100), "npc.5", rotation, True)
            self.check(f.npc(0.095), rotation=rotation)

        self.check(f.npc_end_merge(0.4), "poly.9")
        self.check(f.npc_end_merge(0.48), "npc.5")
        for rotation in (0, 90):
            self.check(f.npc_end_merge(0.455), "poly.9", rotation, True)
            self.check(f.npc_end_merge(0.460), ("npc.5", "poly.9"), rotation, True)

    def test_poly9(self) -> None:
        """Check 475/480 nm, transforms and already checked spacing ranges.

        Generic, precision and mixed pairs cover every resistor pairing;
        the lower ranges and ordinary poly test the PDK exclusions.
        """
        for rotation in (0, 90):
            self.check(f.resistors(0.475), "poly.9", rotation, True)
            self.check(f.resistors(0.480), rotation=rotation)
        for generic, mixed in ((True, False), (False, True)):
            self.check(f.resistors(0.475, generic=generic, mixed=mixed), "poly.9")
            self.check(f.resistors(0.480, generic=generic, mixed=mixed))
        self.check(f.resistors(0.395, mixed=True), "poly.9")
        self.check(f.resistors(0.205), "poly.9", pdk_error=True)
        self.check(f.resistors(0.475, ordinary=True), "poly.9")

    def test_capm10(self) -> None:
        """Check all seven layers crossing, inside, covering or touching.

        These are the intersection edge construction's distinct topologies;
        a transformed child checks hierarchy without new geometric cases.
        """
        for under in ("well", "diff", "tap", "poly", "li", "m1", "m2"):
            for relation in ("cross", "inside", "cover", "touch"):
                with self.subTest(under=under, relation=relation):
                    self.check(
                        f.capacitor(under=under, relation=relation),
                        "capm.10" if relation in ("cross", "inside") else "",
                        rotation=90,
                        mirror=True,
                    )

    def test_capm6(self) -> None:
        """Check ratio 20 and one grid step longer, with child transforms.

        A rectangular plate's bounding box determines its ratio completely;
        swapping its axes checks orientation independence.
        """
        for rotation in (0, 90):
            self.check(f.capacitor(40.005), "capm.6", rotation, True)
            self.check(f.capacitor(40), rotation=rotation)

    def test_capm3(self) -> None:
        """A disjoint plate escapes the PDK's interacting-plate check.

        A complete plate must pass all decks; transforms make the
        omission independent of the child orientation.
        """
        self.check(f.capacitor_without_bottom_plate(True), "capm.3", 90, True)
        self.check(f.capacitor_without_bottom_plate(False))

    def test_x10(self) -> None:
        """Check a resistor identifier crossing a slot and a 5 nm gap.

        The rest of the resistor remains the same, isolating the
        identification-mask overlap from terminal geometry.
        """
        self.check(f.resistor_id_contact(True), "x.10", 90, True)
        self.check(f.resistor_id_contact(False))

    def test_x5(self) -> None:
        """Pins crossing drawing edges by 5 nm fail on four conductor masks.

        Enclosed pins meet the rule; metal, poly and local interconnect
        check the shared layer and pin-purpose lookup with child transforms.
        """
        for kind in ("li", "poly", "m1", "m3"):
            self.check(f.pin_enclosure(kind, True), "x.5", 90, True)
            self.check(f.pin_enclosure(kind, False))

    def test_licon1b(self) -> None:
        """Check 185/190/195 nm widths, including a short resistor cut.

        Both undersize and oversize cuts matter because this is an exact
        width. The short cut proves context, rather than length, selects
        slots; both dimension rules must report its two defects.
        """
        self.check(f.slot_size(width=0.185), "licon.1b", 90, True)
        self.check(f.slot_size(width=0.195), "licon.1b")
        self.check(f.slot_size(width=0.190))
        self.check(f.slot_size(width=0.185, length=0.500), ("licon.1b", "licon.1c"))

    def test_licon1c(self) -> None:
        """Check 500/1995/2000/2005 nm lengths in both orientations.

        The exact length needs both sides of its boundary; a transformed
        child checks resistor recognition after rotation. The 500 nm
        cut fails if slot selection uses a minimum-length threshold;
        a square contact sharing the head must stay a square.
        """
        self.check(f.slot_size(length=1.995), "licon.1c", 90, True)
        self.check(f.slot_size(length=2.005), "licon.1c")
        self.check(f.slot_size(length=2.000))
        self.check(f.slot_size(length=0.500), "licon.1c", 90, True)
        self.check(f.slot_square(0.510))

    def test_licon4(self) -> None:
        """Wholly absent upper and lower conductors are Magic's gaps.

        The contact and support geometry otherwise stays fixed; the
        passing fixture exercises both halves of the required overlap.
        """
        for missing in ("li", "poly"):
            self.check(f.licon_support(missing), "licon.4", 90, True)
        self.check(f.licon_support())

    def test_li4(self) -> None:
        """A cut partly outside LI fails; complete LI and absent LI split."""
        self.check(f.partial_li_contact(partial=True), "li.4", 90, True)
        self.check(f.partial_li_contact(partial=False))
        self.check(f.partial_li_contact(partial=True, core=True))
        self.check(f.licon_support("li"), "licon.4")

    def test_x2a(self) -> None:
        """Merged L shapes on both active masks fail in the analog area."""
        for kind in ("diff", "tap"):
            with self.subTest(kind=kind):
                self.check(f.analog_active(kind, bent=True), "x.2a", 90, True)
                self.check(f.analog_active(kind, bent=False))
        self.check(f.analog_active("diff", bent=True, marker="none"))
        self.check(f.analog_active("diff", bent=True, marker="edge"), "x.2a")
        self.check(
            f.analog_active("diff", bent=True, butted=True),
            ("x.2a", "difftap.6", "licon.16", "n/psd.5a", "n/psd.7"),
        )

    def test_x11(self) -> None:
        """Only the fuse marker for this flow is measured against met4."""
        self.check(f.fuse_on_m4(outside=True), "x.11", 90, True)
        self.check(f.fuse_on_m4(outside=False, metal=False), "x.11")
        self.check(f.fuse_on_m4(outside=False))

    def test_licon19(self) -> None:
        """A poly-tail contact on an HVT varactor is prohibited."""
        self.check(f.hvt_varactor_contact(overlap=True), "licon.19")
        self.check(f.hvt_varactor_contact(overlap=False))

    def test_licon16(self) -> None:
        """A tap and an abutting source each need a licon of their own.

        Removing one contact at a time isolates both predicates; the
        fully contacted control tests the abutting same-well topology.
        Uncontacted UHVI tap and source test both exemption branches.
        """
        self.check(f.lone_tap(False), "licon.16", 90, True)
        self.check(f.lone_tap(True))
        self.check(f.contacted_source(True, False), "licon.16")
        self.check(f.contacted_source(True, True))
        self.check(f.lone_tap(False, uhvi=True))
        self.check(f.contacted_source(True, False, uhvi=True))

    def test_licon18(self) -> None:
        """Absent NPC outside the core is missed, but core licon.6 owns it.

        A fully covered contact passes, and the core case ensures the
        own deck does not duplicate KLayout's report.
        """
        self.check(f.npc_poly_contact(None), "licon.18", 90, True)
        self.check(f.npc_poly_contact(0.100))
        self.check(f.npc_poly_contact(None, core=True), pdk_error=True)

    def test_licon15(self) -> None:
        """Check the 95/100 nm margin and the 45 nm core handoff.

        Outside the core the figure stands alone. Inside it, 40 nm
        belongs to KLayout and 50 nm remains the own deck's gap.
        """
        self.check(f.npc_poly_contact(0.095), "licon.15", 90, True)
        self.check(f.npc_poly_contact(0.100))
        self.check(f.npc_poly_contact(0.050, core=True), "licon.15")
        self.check(f.npc_poly_contact(0.040, core=True), pdk_error=True)

    def test_npc4(self) -> None:
        """Check an NPC edge 85/90 nm from the drawn gate and overlap.

        The diffusion/poly intersection isolates the gate from poly
        wiring; a transformed child exercises the Euclidean edge test.
        """
        self.check(f.npc_gate(0.085), "npc.4", 90, True)
        self.check(f.npc_gate(0.090))
        self.check(f.npc_gate(-0.005), "npc.4")

    def test_poly12(self) -> None:
        """Test poly on an outside-well P+ tap and every exemption.

        The tap keeps its implant and contact in both cases; the poly
        moves from overlap to a legal distance in a transformed child.
        Both named cells and UHVI still overlap, testing their filters.
        """
        self.check(f.poly_tap(True), "poly.12", 90, True)
        self.check(f.poly_tap(False))
        self.check(f.poly_tap(True, "s8fgvr_n_fg2"))
        self.check(f.poly_tap(True, "s8rf_npn_1x1_2p0_HV"))
        self.check(f.poly_tap(True, uhvi=True))

    def test_poly12_named_child(self) -> None:
        """Exclude each rotated named child, but retain the parent's hit.

        One violation proves that neither the child nor its parent is
        incorrectly included or excluded by the cell-name filter.
        """
        for name in ("s8fgvr_n_fg2", "s8rf_npn_1x1_2p0_HV"):
            with self.subTest(name=name):
                report = self.check(f.poly_tap_named_child(name), "poly.12")
                own = next(d for d in report.decks if d.configuration.id == "own")
                rule = next(r for r in own.rules if r.name == "poly.12")
                self.assertEqual(len(rule.violations), 1)

    def test_rule_specific_sources_are_independent(self) -> None:
        """Each filter exempts only its rule, in named tops and siblings.

        Every top has all three defects. The mixed parent also retains an
        ordinary child beside rotated, reflected exempt children. Reading
        another top or sharing a source's selection changes these counts.
        """
        expected = {
            "ordinary": (1, 1, 2),
            "prefix_s8fgvr_n_fg2": (0, 1, 2),
            "advSeal_6um_probe": (1, 0, 2),
            "scs8probe_decap_only": (1, 1, 0),
            "mixed_parent": (3, 3, 6),
        }
        children = []
        for name in list(expected)[:-1]:
            child = f.poly_tap(True, name)
            for y, part in (
                (20, f.implant_margin("diff", False, None)),
                (70, f.fet_model_bin(100.005, kind="nfet")),
            ):
                part.flatten()
                child.add(*(p.copy().translate(0, y) for p in part.polygons))
            children.append(child)
        parent = gdstk.Cell("mixed_parent")
        for index, child in enumerate(children):
            parent.add(
                gdstk.Reference(
                    child,
                    (300 * index, 0),
                    rotation=math.pi / 2,
                    x_reflection=True,
                )
            )
        gds = self.directory / "independent_sources.gds"
        gdstk.Library().add(*children, parent).write_gds(str(gds))
        resources = Resources.for_pdk("sky130A")
        deck = next(
            d.klayout_drc for d in configuration("sky130A").decks if d.id == "own"
        )
        for name, counts in expected.items():
            with self.subTest(top=name):
                rules = runner._klayout(
                    resources, deck, gds, name, self.directory / name
                )
                found = {r.name: len(r.violations) for r in rules}
                self.assertEqual(
                    tuple(found[rule] for rule in ("poly.12", "n/psd.9", "poly.X.1")),
                    counts,
                )

    def huge_cases(self, metal: str, rule: str) -> None:
        reach = 0.28 if metal in ("m1", "m2") else 0.4
        for rotation in (0, 90, 180, 270):
            self.check(f.huge(metal, reach - 0.005), rule, rotation, True)
            self.check(f.huge(metal, reach), rotation=rotation)
        self.check(f.huge(metal, reach - 0.005, width=2.995))
        self.check(f.huge(metal, reach - 0.005, width=3), rule)
        self.check(f.huge(metal, reach - 0.005, width=2.995), precision=5e-9)
        self.check(f.huge(metal, reach - 0.005, width=3), rule, precision=5e-9)
        self.check(f.huge(metal, reach - 0.005, width=3.005), rule)
        self.check(f.huge(metal, reach - 0.005, stub=1))
        self.check(f.huge(metal, reach - 0.005, notch=True), rule)
        diagonal = 0.195 if reach == 0.28 else 0.28
        self.check(f.huge(metal, diagonal, diagonal=True), rule)
        self.check(f.huge(metal, diagonal + 0.005, diagonal=True))
        self.check(f.huge(metal, reach - 0.005, both=True), rule)
        diagonal_gap = 0.195 if reach == 0.28 else 0.28
        stub = 0.14 if reach == 0.28 else 0.2
        self.check(f.diagonalize(f.huge(metal, diagonal_gap, stub=stub)), rule)
        self.check(f.diagonalize(f.huge(metal, diagonal_gap + 0.005, stub=stub)))

    def test_m1_3a(self) -> None:
        """Check boundaries, corners, notch, transforms, threshold and PDK scope.

        The shared cases exercise huge extraction, halo clipping, Euclidean
        spacing and both exclusions; M1 fixes their 280/140 nm figures.
        """
        self.huge_cases("m1", "m1.3a")

    def test_m2_3a(self) -> None:
        """Check M2's layer independently with M1's complete geometry cases.

        The common implementation leaves layer and figures as the only
        separate choices; both are exercised here.
        """
        self.huge_cases("m2", "m2.3a")

    def test_m3_3c(self) -> None:
        """Check M3 at 400/300 nm with corners, notch and huge thresholds.

        The shared cases cover the algorithm; this layer also exercises
        its wider figure and ordinary-spacing exclusion.
        """
        self.huge_cases("m3", "m3.3c")

    def test_m4_5a(self) -> None:
        """Check M4's separate rule and layer at the 400 nm boundary.

        The shared cases cover the algorithm and both thresholds; this
        test keeps M4's input and output selection independently checked.
        """
        self.huge_cases("m4", "m4.5a")

    def test_npsd7(self) -> None:
        """Check 125/130 nm, both active types, dopings and well contexts.

        These cover both symmetric checks; a shared diff/tap edge exercises
        the merge that removes the abutting-edge exception.
        """
        for active in ("diff", "tap"):
            for well in (False, True):
                with self.subTest(active=active, well=well):
                    self.check(
                        f.implant_space(0.125, active, well), "n/psd.7", 90, True
                    )
                    self.check(f.implant_space(0.130, active, well))

        self.check(f.abutting_active())

    def test_npsd5a(self) -> None:
        """Each diffusion doping uses its drawn implant at 120/125 nm.

        The opposite implant of a support tap is distant; rotations
        check the four sides of the enclosure predicate.
        """
        for well in (False, True):
            self.check(f.implant_margin("diff", well, 0.120), "n/psd.5a", 90)
            self.check(f.implant_margin("diff", well, 0.125))

    def test_npsd5b(self) -> None:
        """Each tap doping uses its drawn implant at 120/125 nm.

        Both wells and a transformed child distinguish tap from the
        diffusion rule while contacts remain well inside the tap.
        """
        for well in (False, True):
            self.check(f.implant_margin("tap", well, 0.120), "n/psd.5b", 90)
            self.check(f.implant_margin("tap", well, 0.125))

    def test_npsd9(self) -> None:
        """Missing implants on P+ diffusion and either tap are detected.

        Fully implanted controls pass in both well contexts. An
        unimplanted active inside areaid.zr tests the stated exemption.
        """
        for active, well in (("diff", True), ("tap", True)):
            with self.subTest(active=active, well=well):
                self.check(f.implant_margin(active, well, None), "n/psd.9", 90)
                self.check(f.implant_margin(active, well, 0.125))
        self.check(f.implant_margin("tap", False, None), "n/psd.9")
        self.check(f.implant_margin("diff", False, None), "n/psd.9")
        self.check(f.implant_margin("diff", True, None, zero_resistance=True))

    def test_npsd9_named_exemptions(self) -> None:
        """Published cell prefixes and gated NPN exempt their active."""
        for name in (
            "advSeal_6um_probe",
            "cuPillarAdvSeal_6um_probe",
            "s8rf_npn_1x1_2p0_HV",
        ):
            with self.subTest(name=name):
                self.check(f.exempt_implant_cell(name, missing=True))
                self.check(f.exempt_implant_cell(name, missing=False))
        self.check(
            f.exempt_implant_cell("s8rf_npn_1x1_2p0_HV", missing=True, active="tap")
        )
        self.check(
            f.exempt_implant_cell("prefixadvSeal_6um_probe", missing=True),
            "n/psd.9",
        )

    def test_difftap4(self) -> None:
        """A one-sided same-doped butt tests 285/290 nm, unlike Magic.

        The P+ UHVI context excludes the unrelated N-well rule.
        """
        self.check(
            f.same_doped_butt(tap_width=0.285),
            ("difftap.4", "licon.5b"),
            90,
            True,
        )
        self.check(f.same_doped_butt(tap_width=0.290), "licon.5b")

    def test_difftap5(self) -> None:
        """A sandwiched same-doped tap tests 395/400 nm, unlike Magic.

        Two diffusions select this rule over the one-sided 290 nm rule.
        """
        self.check(
            f.same_doped_butt(tap_width=0.395, second=True),
            ("difftap.5", "licon.5b"),
        )
        self.check(f.same_doped_butt(tap_width=0.400, second=True), "licon.5b")

    def test_difftap6(self) -> None:
        """A same-doped 5 nm overhang fails; flush ends pass.

        The former Magic deck checked the opposite-doped version. A 125 nm
        overhang is also difftap.7 geometry, but reports only once.
        """
        for offset in (0.005, 0.125):
            self.check(f.same_doped_butt(offset=offset), "difftap.6", 90, True)
        self.check(f.same_doped_butt())

    def test_npsd6_subsumed(self) -> None:
        """A 5 nm shortage at either butt doping violates zero extension.

        Opposite-doped and UHVI same-doped cases exercise both source
        predicates. The same-doped short also leaves its tap without
        the required implant, a separate n/psd.9 violation.
        """
        self.check(f.butt_implants(True), ("n/psd.6", "n/psd.9"))
        self.check(f.butt_implants(False))
        self.check(f.butt_implants(False, half=True), ("n/psd.6", "n/psd.9"))
        self.check(f.butt_implants(False, n_margin=0.120), "n/psd.5a")
        self.check(f.butt_implants(True, inside_well=True), ("n/psd.6", "n/psd.9"))
        self.check(f.butt_implants(False, inside_well=True))
        self.check(f.same_doped_butt(short=True), ("n/psd.6", "n/psd.9"))
        self.check(f.same_doped_butt())

    def test_npsd5a_uhvi(self) -> None:
        """UHVI permits P+ diffusion outside nwell but still needs PSDM.

        The 120/125 nm left margins isolate enclosure from the butt.
        """
        self.check(f.same_doped_butt(psdm_left_margin=0.120), "n/psd.5a")
        self.check(f.same_doped_butt(psdm_left_margin=0.125))

    def test_m23c(self) -> None:
        """Check the strict 145 nm boundary on two qualifying nets.

        A path to tap, areaid.sc, and loss of the A ratio each suppress
        the rule; the model's lower-via reading is thus exercised.
        """
        for gap in (0.140, 0.145):
            with self.subTest(gap=gap):
                self.check(
                    f.floating_m2_gap(gap),
                    "m2.3c",
                    90,
                    True,
                    extra_guidelines=("x.18_via",),
                )
            self.check(f.floating_m2_gap(0.150), extra_guidelines=("x.18_via",))
        self.check(
            f.floating_m2_gap(0.140, active_path="tap"), extra_guidelines=("x.18_via",)
        )
        self.check(
            f.floating_m2_gap(0.140, active_path="diff"), extra_guidelines=("x.18_via",)
        )
        self.check(f.floating_m2_gap(0.140, core=True), extra_guidelines=("x.18_via",))
        self.check(f.floating_m2_gap(0.140, no_lower_via=True))
        self.check(f.floating_m2_gap(0.140, small_b=True))

    def test_polyx1_pdk_minima(self) -> None:
        """The low-Vt pFET's 345/350 nm gate length follows poly.1b."""
        self.check(f.fet_model_bin(0.345), "poly.1b")
        self.check(f.fet_model_bin(0.350))

    def test_polyx1_hv_minima(self) -> None:
        """Both 5 V gate dopings fail at 495 nm and meet at 500 nm."""
        self.check(f.fet_model_bin(0.495, kind="nfet_hv"), "poly.13")
        self.check(f.fet_model_bin(0.500, kind="nfet_hv"))
        self.check(f.fet_model_bin(0.495, kind="pfet_hv"), "poly.13")
        self.check(f.fet_model_bin(0.500, kind="pfet_hv"))

    def test_polyx1_length_top_edge(self) -> None:
        """100 um L is excluded; 99.995 um L is inside the bin.

        Long taps keep latchup checks satisfied on the wide device;
        this isolates the binned-model reading from PDK minima.
        """
        self.check(f.fet_model_bin(100.005, kind="nfet"), "poly.X.1", 90, True)
        self.check(f.fet_model_bin(100.000, kind="nfet"), "poly.X.1")
        self.check(f.fet_model_bin(99.995, kind="nfet"))
        self.check(f.fet_model_bin(100.005, kind="nfet", core=True))
        self.check(f.fet_model_bin(100.005, kind="nfet", pruned=True))
        self.check(
            f.fet_model_bin(100.005, kind="nfet", cell_name="scs8probe_decap_only")
        )

    def test_polyx1_width_top_edge(self) -> None:
        """100 um W is excluded; 99.995 um W is inside the bin."""
        self.check(
            f.fet_model_bin(0.5, width=100.005, kind="nfet"), "poly.X.1", 90, True
        )
        self.check(f.fet_model_bin(0.5, width=100.000, kind="nfet"), "poly.X.1")
        self.check(f.fet_model_bin(0.5, width=99.995, kind="nfet"))

    def test_polyx1_shared_bin_edges(self) -> None:
        """At 20 um L and 7 um W, the adjacent upper bins exist."""
        self.check(f.fet_model_bin(19.995, width=6.995, kind="nfet"))
        self.check(f.fet_model_bin(20.000, width=7.000, kind="nfet"))

    def test_npsd8(self) -> None:
        """Check both tap dopings, with the wrong implant inside the tap.

        Outside and inside N-well select the missed and PDK-covered cases;
        overlap on diff checks the other engine's complementary scope.
        """
        self.check(f.implant_overlap(False), "n/psd.8", 90, True)
        self.check(f.implant_overlap(False, overlap=False))
        self.check(f.implant_overlap(True), "n/psd.8")
        self.check(f.diff_implant_overlap(), pdk_error=True)
        self.check(f.implant_overlap(True, overlap=False))

    def test_npsd10a(self) -> None:
        """NSDM area at 0.265 um2 and one 5 nm height below it.

        A single drawn polygon isolates the area predicate from active
        and implant-enclosure rules.
        """
        self.check(f.implant_area("nsdm", 0.525), "n/psd.10a", 90, True)
        self.check(f.implant_area("nsdm", 0.530))

    def test_npsd10b(self) -> None:
        """PSDM area at 0.255 um2 and one 5 nm height below it.

        The same geometry as NSDM exercises the separate mask and figure.
        """
        self.check(f.implant_area("psdm", 0.505), "n/psd.10b", 90, True)
        self.check(f.implant_area("psdm", 0.510))

    def test_npsd11(self) -> None:
        """Check both implant masks with a 0.265 um2 hole boundary.

        The surrounding polygon is wide and above its own minimum area,
        so only the hole geometry can fail.
        """
        for kind in ("nsdm", "psdm"):
            self.check(f.implant_hole(kind, 0.525), "n/psd.11", 90, True)
            self.check(f.implant_hole(kind, 0.530))

    def test_difftap8(self) -> None:
        """A P+ diffusion entirely outside nwell escapes Magic's typing.

        The enclosed control keeps the same diffusion and implant;
        a transformed child checks the well context after placement.
        The outside-well UHVI control exercises the published exemption.
        """
        self.check(f.p_diff_well(False), "difftap.8", 90, True)
        self.check(f.p_diff_well(True))
        self.check(f.p_diff_well(False, uhvi=True))

    def test_rpm6(self) -> None:
        """Check 195/200 nm, touching, overlap, 45 degrees and PDK coverage.

        These exercise both outputs and the active-based exclusion; child
        transforms check orientation without changing the masks.
        """
        for rotation in (0, 90):
            self.check(f.rpm(0.195), "rpm.6", rotation, True)
            self.check(f.rpm(0.200), rotation=rotation)
        self.check(f.diamond_rpm(0.195), "rpm.6")
        self.check(f.diamond_rpm(0.200))
        self.check(f.rpm_covered(), "rpm.6")
        self.check(f.rpm(0), "rpm.6")
        self.check(f.rpm(-0.005), "rpm.6")

    def test_rpm1b(self) -> None:
        """Own outputs cover both limits; 355 nm exceeds the maximum.

        A 350 nm strip meets both limits, while 345 nm reproduces
        the former Magic minimum case with one own marker.
        """
        self.check(f.precision_resistor(width=0.355), "rpm.1b", 90, True)
        self.check(f.precision_resistor())
        self.check(f.precision_resistor(width=0.345), "rpm.1b")

    def test_rpm1g(self) -> None:
        """Two contacts on one joined LI head fail; one per head passes.

        The second cut is beyond licon.2d spacing, isolating terminal
        counting from slot spacing and dimension rules.
        """
        self.check(f.precision_resistor(extra_contact=True), "rpm.1g", 90)
        self.check(f.precision_resistor())

    def test_rpm3(self) -> None:
        """Drawn RPM at 195/200 nm checks the strict enclosure margin.

        The body and other two masks remain valid, so the marker cannot
        be attributed to a derived Magic resistor halo.
        """
        self.check(f.precision_resistor(rpm_margin=0.195), "rpm.3", 90)
        self.check(f.precision_resistor(rpm_margin=0.200))

    def test_rpm4(self) -> None:
        """Drawn PSDM at 105/110 nm checks its independent body margin.

        A transformed child tests both directions without changing RPM
        or NPC, which remain at their own legal boundaries.
        """
        self.check(f.precision_resistor(psdm_margin=0.105), "rpm.4", 90)
        self.check(f.precision_resistor(psdm_margin=0.110))

    def test_rpm5(self) -> None:
        """Drawn NPC at 90/95 nm checks its independent body margin.

        Slot contacts and their enclosures stay valid in both cases;
        only the body margin changes.
        """
        self.check(f.precision_resistor(npc_margin=0.090), "rpm.5", 90)
        self.check(f.precision_resistor(npc_margin=0.095))

    def test_rpm6_two_sided(self) -> None:
        """Both NSDM pairs on opposite sides are checked independently.

        A single RPM has 195/200 nm gaps opposite the covered active;
        transforms check the exclusion without changing its geometry.
        """
        for rotation in (0, 90):
            for space in (0.195, 0.200):
                report = self.check(f.rpm_two_sided(space), "rpm.6", rotation, True)
                own = next(d for d in report.decks if d.configuration.id == "own")
                places = [p for r in own.rules for v in r.violations for p in v.places]
                self.assertEqual(len(places), 2 if space < 0.200 else 1)
                if space < 0.200 and rotation == 0:
                    self.assertTrue(any(p.bounds_nm.x1 <= 0 for p in places))


if __name__ == "__main__":
    sharded_unittest.main(by_test=True)
