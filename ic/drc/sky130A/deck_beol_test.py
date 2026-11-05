"""Breaking and meeting fixtures for the configured SKY130 KLayout BEOL deck."""

from __future__ import annotations

import datetime
import tempfile
import unittest
from collections.abc import Callable
from pathlib import Path

import gdstk

from ic.drc import runner
from ic.drc.resources import Resources, rule_configuration
from ic.drc.sky130A import fixtures as base
from ic.drc.sky130A import fixtures_deck_beol as f


class DeckBeolTest(unittest.TestCase):
    def setUp(self) -> None:
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.directory = Path(temporary.name)
        self.serial = 0

    def check(self, cell: gdstk.Cell, outputs: str | tuple[str, ...] = "") -> None:
        self.serial += 1
        gds = self.directory / f"{self.serial}.gds"
        base.write(gds, cell, 90, True)
        try:
            report = runner.check(
                rule_configuration("sky130A"),
                gds,
                "fixture",
                self.directory / f"run_{self.serial}",
                Resources.for_pdk("sky130A"),
            )
        except runner.ToolError as error:
            logs = sorted((self.directory / f"run_{self.serial}").rglob("*.log"))
            self.fail(
                f"{error}\n"
                + "\n".join("\n".join(p.read_text().splitlines()[-40:]) for p in logs)
            )
        failures = {
            deck.configuration.id: {rule.name for rule in deck.rules if rule.violations}
            for deck in report.decks
        }
        wanted = {outputs} if isinstance(outputs, str) else set(outputs)
        wanted.discard("")
        self.assertEqual(failures.pop("klayout_drc"), wanted, failures)
        self.assertEqual(failures.pop("own"), set(), failures)
        self.assertFalse(any(failures.values()), failures)

    def pair(
        self,
        fixture: Callable[[float], gdstk.Cell],
        below: float,
        figure: float,
        output: str | tuple[str, ...],
    ) -> None:
        self.check(fixture(below), output)
        self.check(fixture(figure))

    def check_group(self, cases: list[tuple[gdstk.Cell, str]]) -> None:
        """Map each KLayout marker to a far-separated fixture in one GDS."""
        self.serial += 1
        gds = self.directory / f"{self.serial}.gds"
        library = gdstk.Library(unit=1e-6, precision=1e-9)
        top = library.new_cell("fixture")
        for index, (cell, _) in enumerate(cases):
            offset = 20 + 100 * index
            for polygon in cell.polygons:
                top.add(
                    gdstk.Polygon(
                        [(float(x) + offset, float(y)) for x, y in polygon.points],
                        layer=polygon.layer,
                        datatype=polygon.datatype,
                    )
                )
        library.write_gds(str(gds), timestamp=datetime.datetime(2000, 1, 1))
        report = runner.check(
            rule_configuration("sky130A"),
            gds,
            "fixture",
            self.directory / f"run_{self.serial}",
            Resources.for_pdk("sky130A"),
        )
        expected = {
            (index, output) for index, (_, output) in enumerate(cases) if output
        }
        observed: set[tuple[int, str]] = set()
        for deck in report.decks:
            if deck.configuration.id != "klayout_drc":
                self.assertFalse(
                    any(rule.violations for rule in deck.rules),
                    deck.configuration.id,
                )
                continue
            for rule in deck.rules:
                for violation in rule.violations:
                    self.assertTrue(violation.places, rule.name)
                    for place in violation.places:
                        self.assertTrue(place.HasField("bounds_nm"), place.value)
                        center_nm = (place.bounds_nm.x0 + place.bounds_nm.x1) / 2
                        index = round((center_nm / 1000 - 20) / 100)
                        self.assertIn(
                            index, range(len(cases)), (rule.name, place.value)
                        )
                        observed.add((index, rule.name))
        self.assertEqual(observed, expected)

    def spacing_cases(
        self,
        layer: str,
        figure: float,
        corner_break: float,
        corner_meet: float,
        output: str,
    ) -> None:
        """Batch straight, notched and diagonal pairs on one mask layer."""
        self.check_group(
            [
                (f.spacing(layer, figure - 0.005), output),
                (f.spacing(layer, figure), ""),
                (f.notch(layer, figure - 0.005), output),
                (f.notch(layer, figure), ""),
                (f.corner_spacing(layer, corner_break), output),
                (f.corner_spacing(layer, corner_meet), ""),
            ]
        )

    def corner_cases(
        self,
        fixture: Callable[[float, float, bool, bool], gdstk.Cell],
        minimum: float,
        figure: float,
        output: str,
    ) -> None:
        """Every corner allows either adjacent side to reach the figure."""
        for far_x in (False, True):
            for far_y in (False, True):
                with self.subTest(far_x=far_x, far_y=far_y):
                    self.check(fixture(figure, minimum, far_x, far_y))
                    self.check(fixture(minimum, figure, far_x, far_y))
                    self.check(
                        fixture(figure - 0.005, figure - 0.005, far_x, far_y),
                        output,
                    )

    def test_x1b_beol(self) -> None:
        """Every present BEOL mask fires 1 nm off grid and meets 5 nm."""
        for layer, output in (
            ("li", "li_OFFGRID"),
            ("mcon", "ct_OFFGRID"),
            ("m1", "m1_OFFGRID"),
            ("via", "via_OFFGRID"),
            ("m2", "m2_OFFGRID"),
            ("via2", "via2_OFFGRID"),
            ("m3", "m3_OFFGRID"),
            ("via3", "via3_OFFGRID"),
            ("m4", "m4_OFFGRID"),
        ):
            with self.subTest(layer=layer):
                self.check(f.offgrid(layer, 0.001), output)
                self.check(f.offgrid(layer, 0.005))

    def test_li_1(self) -> None:
        """A two-um isolated strip tests the 170 nm LI width without area noise."""
        self.pair(lambda value: f.width("li", value), 0.165, 0.170, "li.1")

    def test_li_3(self) -> None:
        """Separate strips, a U notch and diagonal corners test LI distance."""
        self.spacing_cases("li", 0.170, 0.120, 0.125, "li.3")

    def test_li_5(self) -> None:
        """All corners pass with one 80 nm LI side and fail with both short."""
        self.corner_cases(
            lambda first, second, fx, fy: f.li_corner(
                first, second, far_x=fx, far_y=fy
            ),
            0,
            0.080,
            "li.5",
        )

    def test_li_6(self) -> None:
        """A 170 nm strip of length 330 nm is exactly 0.0561 um2."""
        self.pair(lambda value: f.area("li", 0.170, value), 0.325, 0.330, "li.6")

    def test_ct_1_and_3(self) -> None:
        """Mcon's side bounds and L shape share the non-ring square rule."""
        self.check(f.cut_size("mcon", 0.165), "ct.1_a")
        self.check(f.cut_size("mcon", 0.170))
        self.check(f.cut_size("mcon", 0.170, 0.175), "ct.1_b")
        self.check(f.cut_nonrectangle("mcon"), ("ct.1", "ct.1_a"))

    def test_ct_2(self) -> None:
        """Two supported mcons straddle the 190 nm Euclidean gap."""
        self.pair(lambda value: f.cut_spacing("mcon", value), 0.185, 0.190, "ct.2")

    def test_ct_4(self) -> None:
        """A cut extending 5 nm beyond LI fails; a touching edge meets zero."""
        self.pair(lambda value: f.enclosure("mcon", "li", value), -0.005, 0, "ct.4")

    def test_m1_1(self) -> None:
        """Long M1 strips isolate its 140 nm width limit from area."""
        self.pair(lambda value: f.width("m1", value), 0.135, 0.140, "m1.1")

    def test_m1_2(self) -> None:
        """M1 islands, a U notch and diagonal corners test 140 nm space."""
        self.spacing_cases("m1", 0.140, 0.095, 0.100, "m1.2")

    def test_m1_3a_and_3b_coded_part(self) -> None:
        """A 3.005 um plate selects huge-edge spacing at 275/280 nm."""
        self.pair(lambda value: f.huge("m1", value), 0.275, 0.280, "m1.3ab")

    def test_m1_4(self) -> None:
        """One M1 side straddles 30 nm; crossing tests missing cover."""
        self.pair(
            lambda value: f.enclosure("mcon", "m1", value),
            0.025,
            0.030,
            "791_m1.4",
        )
        self.check(f.enclosure("mcon", "m1", -0.005), "m1.4")

    def test_m1_5(self) -> None:
        """Each M1 corner accepts one 60 nm side and rejects two short sides."""
        self.corner_cases(
            lambda first, second, fx, fy: f.enclosure(
                "mcon", "m1", first, corner=True, adjacent=second, far_x=fx, far_y=fy
            ),
            0.030,
            0.060,
            "m1.5",
        )

    def test_m1_6(self) -> None:
        """A 200 by 415 nm rectangle meets the 0.083 um2 area figure."""
        self.pair(lambda value: f.area("m1", 0.2, value), 0.410, 0.415, "m1.6")

    def test_m1_7(self) -> None:
        """A large metal ring has a 0.14 um2 hole at the boundary."""
        self.pair(lambda value: f.hole("m1", 0.35, value), 0.395, 0.400, "m1.7")

    def test_m2_1(self) -> None:
        """Long M2 strips isolate its 140 nm width limit from area."""
        self.pair(lambda value: f.width("m2", value), 0.135, 0.140, "m2.1")

    def test_m2_2(self) -> None:
        """M2 islands, a U notch and diagonal corners test 140 nm space."""
        self.spacing_cases("m2", 0.140, 0.095, 0.100, "m2.2")

    def test_m2_3a_and_3b_coded_part(self) -> None:
        """A 3.005 um M2 plate selects 275/280 nm huge-edge spacing."""
        self.pair(lambda value: f.huge("m2", value), 0.275, 0.280, "m2.3ab")

    def test_m2_4(self) -> None:
        """One M2 edge straddles 55 nm; crossing tests missing cover."""
        self.pair(lambda value: f.enclosure("via", "m2", value), 0.050, 0.055, "m2.4")
        self.check(f.enclosure("via", "m2", -0.005), "m2.4_a")

    def test_m2_5(self) -> None:
        """Each M2 corner accepts one 85 nm side and rejects two short sides."""
        self.corner_cases(
            lambda first, second, fx, fy: f.enclosure(
                "via", "m2", first, corner=True, adjacent=second, far_x=fx, far_y=fy
            ),
            0.055,
            0.085,
            "m2.5",
        )

    def test_m2_6(self) -> None:
        """A 260 nm square meets the exact 0.0676 um2 area figure."""
        self.pair(lambda value: f.area("m2", 0.260, value), 0.255, 0.260, "m2.6")

    def test_m2_7(self) -> None:
        """A large M2 ring isolates the 0.14 um2 hole comparison."""
        self.pair(lambda value: f.hole("m2", 0.35, value), 0.395, 0.400, "m2.7")

    def test_m3_1(self) -> None:
        """Long M3 strips isolate its 300 nm width limit from area."""
        self.pair(lambda value: f.width("m3", value), 0.295, 0.300, "m3.1")

    def test_m3_2(self) -> None:
        """M3 islands, a U notch and diagonal corners test 300 nm space."""
        self.spacing_cases("m3", 0.300, 0.210, 0.215, "m3.2")

    def test_m3_3c_and_3d_coded_part(self) -> None:
        """A 3.005 um M3 plate selects 395/400 nm huge-edge spacing."""
        self.pair(lambda value: f.huge("m3", value), 0.395, 0.400, "m3.3cd")

    def test_m3_4(self) -> None:
        """One M3 edge straddles 65 nm; crossing tests missing cover."""
        self.pair(lambda value: f.enclosure("via2", "m3", value), 0.060, 0.065, "m3.4")
        self.check(f.enclosure("via2", "m3", -0.005), "m3.4_a")

    def test_m3_6(self) -> None:
        """A 400 by 600 nm M3 rectangle meets 0.240 um2 exactly."""
        self.pair(lambda value: f.area("m3", 0.4, value), 0.595, 0.600, "m3.6")

    def test_m4_1(self) -> None:
        """Long M4 strips isolate its 300 nm width limit from area."""
        self.pair(lambda value: f.width("m4", value), 0.295, 0.300, "m4.1")

    def test_m4_2(self) -> None:
        """M4 islands, a U notch and diagonal corners test 300 nm space."""
        self.spacing_cases("m4", 0.300, 0.210, 0.215, "m4.2")

    def test_m4_3(self) -> None:
        """One M4 edge straddles 65 nm; crossing tests missing cover."""
        self.pair(lambda value: f.enclosure("via3", "m4", value), 0.060, 0.065, "m4.3")
        self.check(f.enclosure("via3", "m4", -0.005), "m4.3_a")

    def test_m4_4a(self) -> None:
        """A 400 by 600 nm M4 rectangle meets 0.240 um2 exactly."""
        self.pair(lambda value: f.area("m4", 0.4, value), 0.595, 0.600, "m4.4a")

    def test_m4_5a_and_5b_coded_part(self) -> None:
        """A 3.005 um M4 plate selects 395/400 nm huge-edge spacing."""
        self.pair(lambda value: f.huge("m4", value), 0.395, 0.400, "m4.5ab")

    def test_via_1a_and_3(self) -> None:
        """150 nm cuts test both side bounds and non-rectangular rejection."""
        self.check(f.cut_size("via", 0.145), "via.1a_a")
        self.check(f.cut_size("via", 0.150))
        self.check(f.cut_size("via", 0.150, 0.155), "via.1a_b")
        self.check(f.cut_nonrectangle("via"), ("via.1a", "via.1a_a"))

    def test_via_2(self) -> None:
        """Two fully supported vias straddle the 170 nm spacing figure."""
        self.pair(lambda value: f.cut_spacing("via", value), 0.165, 0.170, "via.2")

    def test_via_4a(self) -> None:
        """One M1 side straddles 55 nm; crossing tests missing cover."""
        self.pair(lambda value: f.enclosure("via", "m1", value), 0.050, 0.055, "via.4a")
        self.check(f.enclosure("via", "m1", -0.005), "via.4a_a")

    def test_via_5a(self) -> None:
        """Each M1 corner accepts one 85 nm side and rejects two short sides."""
        self.corner_cases(
            lambda first, second, fx, fy: f.enclosure(
                "via", "m1", first, corner=True, adjacent=second, far_x=fx, far_y=fy
            ),
            0.055,
            0.085,
            "via.5a",
        )

    def test_via2_1a_and_3(self) -> None:
        """200 nm via2 tests both side bounds and non-rectangular cuts."""
        self.check(f.cut_size("via2", 0.195), "via2.1a_a")
        self.check(f.cut_size("via2", 0.200))
        self.check(f.cut_size("via2", 0.200, 0.205), "via2.1a_b")
        self.check(f.cut_nonrectangle("via2"), ("via2.1a", "via2.1a_a"))

    def test_via2_2(self) -> None:
        """Two fully supported via2 cuts straddle the 200 nm gap."""
        self.pair(lambda value: f.cut_spacing("via2", value), 0.195, 0.200, "via2.2")

    def test_via2_4(self) -> None:
        """One M2 side straddles 40 nm; crossing tests missing cover."""
        self.pair(
            lambda value: f.enclosure("via2", "m2", value), 0.035, 0.040, "via2.4"
        )
        self.check(f.enclosure("via2", "m2", -0.005), "via2.4_a")

    def test_via2_5(self) -> None:
        """Each M2 corner accepts one 85 nm side and rejects two short sides."""
        self.corner_cases(
            lambda first, second, fx, fy: f.enclosure(
                "via2", "m2", first, corner=True, adjacent=second, far_x=fx, far_y=fy
            ),
            0.040,
            0.085,
            "via2.5",
        )

    def test_via3_1_and_3(self) -> None:
        """200 nm via3 tests both side bounds and non-rectangular cuts."""
        self.check(f.cut_size("via3", 0.195), "via3.1_a")
        self.check(f.cut_size("via3", 0.200))
        self.check(f.cut_size("via3", 0.200, 0.205), "via3.1_b")
        self.check(f.cut_nonrectangle("via3"), ("via3.1", "via3.1_a"))

    def test_x2_via3_via4_angles(self) -> None:
        """The configured rectangle and corner outputs reject a 5 nm slant."""
        for cut, outputs in (
            ("via3", ("via3.1", "via3.1_a", "via3_angle")),
            ("via4", ("via4.1", "via4.1_a", "via4_angle")),
        ):
            with self.subTest(cut=cut):
                self.check(f.cut_angle(cut, slanted=True), outputs)
                self.check(f.cut_angle(cut, slanted=False))
                # The all-obtuse octagon misses both x.2 outputs inside mt.
                module_outputs = (
                    ("moduleCut.1", "via4.1_a") if cut == "via4" else "moduleCut.1"
                )
                self.check(f.module_cut_octagon(cut), module_outputs)

    def test_via3_2(self) -> None:
        """Two supported via3 cuts straddle the 200 nm gap."""
        self.pair(lambda value: f.cut_spacing("via3", value), 0.195, 0.200, "via3.2")

    def test_via3_4(self) -> None:
        """One M3 side straddles 60 nm; crossing tests missing cover."""
        self.pair(
            lambda value: f.enclosure("via3", "m3", value), 0.055, 0.060, "via3.4"
        )
        self.check(f.enclosure("via3", "m3", -0.005), "via3.4_a")

    def test_via3_5(self) -> None:
        """Each M3 corner accepts one 90 nm side and rejects two short sides."""
        self.corner_cases(
            lambda first, second, fx, fy: f.enclosure(
                "via3", "m3", first, corner=True, adjacent=second, far_x=fx, far_y=fy
            ),
            0.060,
            0.090,
            "via3.5",
        )

    def test_capm_1(self) -> None:
        """A supported 995 nm plate fails; the 1 um plate meets width."""
        self.pair(lambda value: f.width("capm", value), 0.995, 1.000, "capm.1")

    def test_capm_2a(self) -> None:
        """Two bare plate masks isolate the 840 nm plate spacing."""
        self.pair(lambda value: f.spacing("capm", value), 0.835, 0.840, "capm.2a")

    def test_capm_2b(self) -> None:
        """Bottom plates and separate M3 each straddle 1.2 um."""
        self.pair(
            lambda value: f.capm_bottom_plate(value, other_plate=True),
            1.195,
            1.200,
            "capm.2b",
        )
        self.pair(
            lambda value: f.capm_bottom_plate(value, other_plate=False),
            1.195,
            1.200,
            "capm.2b_a",
        )

    def test_capm_3_coded_part(self) -> None:
        """A bottom plate straddles the KLayout 140 nm enclosing edge."""
        self.pair(lambda value: f.capm_m3_enclosure(value), 0.135, 0.140, "capm.3")

    def test_capm_4_coded_part(self) -> None:
        """An inside via3 straddles 140 nm plate enclosure."""
        self.pair(
            lambda value: f.capm_via3(value, inside=True),
            0.135,
            0.140,
            "capm.4",
        )

    def test_capm_5(self) -> None:
        """A separate via3 straddles 140 nm from the MiM top plate."""
        self.pair(
            lambda value: f.capm_via3(value, inside=False),
            0.135,
            0.140,
            "capm.5",
        )

    def test_capm_11(self) -> None:
        """Unrelated M3 straddles 500 nm; bottom-plate spacing also applies.

        The second M3 cannot be 500 nm from capm without also being within
        the stricter 1.2 um bottom-plate clearance. Both exact outputs are
        pinned, followed by an all-deck passing control beyond 1.2 um.
        """
        self.check(f.capm_m3(0.495), ("capm.11", "capm.2b_a"))
        self.check(f.capm_m3(0.500), "capm.2b_a")
        self.check(f.capm_m3(1.340))


if __name__ == "__main__":
    unittest.main()
