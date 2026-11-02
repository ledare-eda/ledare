"""Each missing rule has isolated breaking and all-deck passing fixtures."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

import gdstk

from ic.drc import report_pb2, runner
from ic.drc.resources import Resources, configuration
from ic.drc.sky130A import fixtures as f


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
    ) -> report_pb2.Report:
        self.serial += 1
        gds = self.directory / f"{self.serial}.gds"
        f.write(gds, cell, rotation, mirror, precision)
        report = runner.check(
            configuration("sky130A"),
            gds,
            "fixture",
            self.directory / str(self.serial),
            Resources.for_pdk("sky130A"),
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
        expected = {rule} if isinstance(rule, str) else set(rule)
        expected.discard("")
        self.assertEqual(set(own), expected, str(failures) + str(own))
        if pdk_error:
            self.assertTrue(any(failures.values()), str(failures))
        else:
            self.assertFalse(any(failures.values()), str(failures))
        return report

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
        self.check(f.contact(0.105, active=True), pdk_error=True)

    def test_licon9_two_sided(self) -> None:
        """Magic's finding on one side must not hide another PSDM pair.

        Breaking and meeting left gaps share a contact with the covered
        right gap; transforms check that exclusion depends on the place.
        """
        for rotation in (0, 90):
            for space, rule in ((0.105, "licon.9"), (0.110, "")):
                report = self.check(
                    f.contact_two_sided(space), rule, rotation, True, pdk_error=True
                )
                magic = next(
                    d for d in report.decks if d.configuration.id == "magic_drc"
                )
                self.assertTrue(
                    any(
                        "licon.9" in r.description and r.violations for r in magic.rules
                    )
                )
                own = next(d for d in report.decks if d.configuration.id == "own")
                places = [p for r in own.rules for v in r.violations for p in v.places]
                self.assertEqual(len(places), int(bool(rule)))
                if rule and rotation == 0:
                    self.assertLessEqual(places[0].bounds_nm.x1, 0)

    def test_licon2c(self) -> None:
        """Check 505/510 nm, both orientations and the short-end exception.

        Fixed rectangular slots have just two edge classes; these cases
        exercise their classification and the spacing boundary.
        """
        for rotation in (0, 90):
            self.check(f.slots(0.505), "licon.2c", rotation, True)
            self.check(f.slots(0.510), rotation=rotation)
        self.check(f.slots(0.350, ends=True))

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
        self.check(f.resistors(0.395, mixed=True), pdk_error=True)
        self.check(f.resistors(0.205), pdk_error=True)
        self.check(f.resistors(0.475, ordinary=True), pdk_error=True)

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
        self.check(f.huge(metal, reach - 0.005, both=True), pdk_error=True)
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

    def test_npsd8(self) -> None:
        """Check both tap dopings, with the wrong implant inside the tap.

        Outside and inside N-well select the missed and PDK-covered cases;
        overlap on diff checks the other engine's complementary scope.
        """
        self.check(f.implant_overlap(False), "n/psd.8", 90, True)
        self.check(f.implant_overlap(False, overlap=False))
        self.check(f.implant_overlap(True), pdk_error=True)
        self.check(f.diff_implant_overlap(), pdk_error=True)
        self.check(f.implant_overlap(True, overlap=False))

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
        self.check(f.rpm_covered(), pdk_error=True)
        self.check(f.rpm(0), "rpm.6")
        self.check(f.rpm(-0.005), "rpm.6")

    def test_rpm6_two_sided(self) -> None:
        """Magic's active-side error must not hide the opposite NSDM pair.

        A single RPM has 195/200 nm gaps opposite the covered active;
        transforms check the exclusion without changing its geometry.
        """
        for rotation in (0, 90):
            for space, rule in ((0.195, "rpm.6"), (0.200, "")):
                report = self.check(
                    f.rpm_two_sided(space), rule, rotation, True, pdk_error=True
                )
                magic = next(
                    d for d in report.decks if d.configuration.id == "magic_drc"
                )
                self.assertTrue(
                    any("rpm.6" in r.description and r.violations for r in magic.rules)
                )
                own = next(d for d in report.decks if d.configuration.id == "own")
                places = [p for r in own.rules for v in r.violations for p in v.places]
                self.assertEqual(len(places), int(bool(rule)))
                if rule and rotation == 0:
                    self.assertLessEqual(places[0].bounds_nm.x1, 0)


if __name__ == "__main__":
    unittest.main()
