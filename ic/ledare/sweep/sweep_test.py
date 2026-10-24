"""Tests for sweeps: variants, merging parameters, and the table."""

from __future__ import annotations

import unittest
from collections.abc import Mapping, Sequence

from google.protobuf import text_format

from ic.ledare import parameters, parameters_pb2
from ic.ledare.layout import verification_pb2
from ic.ledare.spec import spec_report_pb2
from ic.ledare.sweep import sweep, sweep_pb2


def _sweep(text: str) -> sweep_pb2.Sweep:
    return text_format.Parse(text, sweep_pb2.Sweep())


class VariantsTest(unittest.TestCase):
    def test_without_axes_the_variants_are_the_sweep(self) -> None:
        variants = sweep.variants(
            _sweep(
                'variants { name: "a" parameters: "fingers: 2" } variants { name: "b" }'
            ),
            parameters_pb2.MosfetSize,
        )
        self.assertEqual(
            [(v.name, v.parameters) for v in variants], [("a", "fingers: 2"), ("b", "")]
        )

    def test_axes_combine_with_each_variant(self) -> None:
        variants = sweep.variants(
            _sweep(
                """
                variants { name: "base" }
                variants { name: "big" parameters: "w { um: 8 }" }
                axes {
                  values { name: "t1" parameters: "fingers: 1" }
                  values { name: "t2" parameters: "fingers: 2" }
                }
                axes { values { name: "r1" parameters: "multiplier: 3" } }
                """
            ),
            parameters_pb2.MosfetSize,
        )
        self.assertEqual(
            [(v.name, " ".join(v.parameters.split())) for v in variants],
            [
                ("base_t1_r1", "fingers: 1 multiplier: 3"),
                ("base_t2_r1", "fingers: 2 multiplier: 3"),
                ("big_t1_r1", "w { um: 8.0 } fingers: 1 multiplier: 3"),
                ("big_t2_r1", "w { um: 8.0 } fingers: 2 multiplier: 3"),
            ],
        )

    def test_a_later_axis_replaces_a_repeated_field(self) -> None:
        # As a variant's parameters replace the base's, each axis's replace
        # the ones before it: a repeated field takes the last axis's values
        # rather than accumulating.
        (variant,) = sweep.variants(
            _sweep(
                """
                axes { values { name: "a" parameters: 'tests: "x" tests: "y"' } }
                axes { values { name: "b" parameters: 'tests: "z"' } }
                """
            ),
            sweep_pb2.Sweep,
        )
        params = text_format.Parse(variant.parameters, sweep_pb2.Sweep())
        self.assertEqual(list(params.tests), ["z"])

    def test_axes_alone_vary_the_block_parameters(self) -> None:
        variants = sweep.variants(
            _sweep('axes { values { name: "a" } values { name: "b" } }'),
            parameters_pb2.MosfetSize,
        )
        self.assertEqual([v.name for v in variants], ["a", "b"])

    def test_names_are_unique_directory_names(self) -> None:
        for text, message in (
            ('variants { name: "a" } variants { name: "a" }', "not unique: a"),
            ('variants { name: "a/b" }', "can't name a directory"),
            ("variants { }", "can't name a directory"),
            ("", "no variants"),
        ):
            with (
                self.subTest(text=text),
                self.assertRaisesRegex(sweep.SweepError, message),
            ):
                sweep.variants(_sweep(text), parameters_pb2.MosfetSize)


class MergedTest(unittest.TestCase):
    def setUp(self) -> None:
        self.base = parameters.parse(
            "w { um: 2 } l { um: 0.5 } multiplier: 4", parameters_pb2.MosfetSize
        )

    def test_replaces_only_the_fields_it_sets(self) -> None:
        params = sweep.merged(self.base, "w { um: 4 }", "test")
        assert isinstance(params, parameters_pb2.MosfetSize)
        self.assertEqual(params.w.um, 4)
        self.assertEqual(params.l.um, 0.5)
        self.assertEqual(params.multiplier, 4)
        # The base is unchanged.
        assert isinstance(self.base, parameters_pb2.MosfetSize)
        self.assertEqual(self.base.w.um, 2)

    def test_later_changes_win(self) -> None:
        params = sweep.merged(self.base, "multiplier: 6\nmultiplier: 8", "test")
        assert isinstance(params, parameters_pb2.MosfetSize)
        self.assertEqual(params.multiplier, 8)

    def test_a_repeated_field_is_replaced(self) -> None:
        base = parameters.parse('tests: "a" tests: "b"', sweep_pb2.Sweep)
        params = sweep.merged(base, 'tests: "c"', "test")
        assert isinstance(params, sweep_pb2.Sweep)
        self.assertEqual(list(params.tests), ["c"])

    def test_errors_name_the_variant(self) -> None:
        with self.assertRaisesRegex(parameters.ParameterError, "variant x"):
            sweep.merged(self.base, "width: 3", "variant x")


class TableTest(unittest.TestCase):
    def test_quantity(self) -> None:
        for value, unit, text in (
            (1.34e-9, "s", "1.34ns"),
            (0.0236, "V", "23.6mV"),
            (3.3, "V", "3.3V"),
            (0.0, "V", "0V"),
            (1.0, "", "1"),
            (float("inf"), "s", "inf"),
            # A prefix of a unit with a power is raised to it.
            (4.3015e-10, "m^2", "430µm^2"),
            (3.5362e-9, "m^2", "3536µm^2"),
            (1.2e-6, "m^2", "1.2mm^2"),
            # The power is the first symbol's, which the prefix belongs to.
            (1e-4, "A/V^2", "100µA/V^2"),
            (1e-16, "V^2/Hz", "100nV^2/Hz"),
        ):
            self.assertEqual(sweep.quantity(value, unit), text)

    def test_table_shows_worst_values_and_failures(self) -> None:
        def spec(value: float, passed: bool) -> spec_report_pb2.SpecReport:
            worst = spec_report_pb2.Measurement(
                test="test_speed", label="delay", value=value, unit="s"
            )
            return spec_report_pb2.SpecReport(
                expectations=[
                    spec_report_pb2.ExpectationSummary(
                        test="test_speed",
                        label="delay",
                        passed=passed,
                        failures=0 if passed else 3,
                        worst=worst,
                    )
                ]
            )

        report = sweep_pb2.SweepReport(
            variants=[
                sweep_pb2.VariantReport(
                    name="fast",
                    schematic=spec(1e-9, True),
                    width_um=4,
                    height_um=15,
                    drc=sweep_pb2.VariantReport().drc,
                    lvs={"netlists_match": True, "properties_match": True},
                    extracted=spec(2e-9, False),
                    symmetry={
                        "symmetric": True,
                        "compared": 10,
                        "mismatches": [{"quantity": "capacitance between a and b"}],
                    },
                    # Two rules that the groups fall short of: one of the
                    # cell's own groups, and one of a placed block's group
                    # that its own cell meets. One that the block's own cell
                    # falls short of too is the block's, not the variant's.
                    matching={
                        "groups": [
                            {
                                "name": "M1/M2",
                                "rules": [
                                    {"rule": "distance", "passed": True},
                                    {"rule": "dummies", "passed": False},
                                ],
                            },
                            {
                                "name": "X1:M1/M2",
                                "rules": [
                                    {"rule": "dummies", "inner": True},
                                    {"rule": "same metal", "passed": False},
                                ],
                            },
                            {"name": "R1/R2", "unchecked": "resistors"},
                        ]
                    },
                ),
                # A block without pairs, whose matched group falls short of
                # a rule.
                sweep_pb2.VariantReport(
                    name="grouped",
                    schematic=spec(1e-9, True),
                    width_um=4,
                    height_um=15,
                    drc=sweep_pb2.VariantReport().drc,
                    lvs={"netlists_match": True, "properties_match": True},
                    extracted=spec(1e-9, True),
                    symmetry={
                        "groups": [
                            {
                                "group": "M1/M2",
                                "level": "moderate",
                                "rules": [
                                    {
                                        "rule": "same drops",
                                        "compared": 2,
                                        "shortfalls": [{"net": "vss"}],
                                    }
                                ],
                            }
                        ]
                    },
                ),
                sweep_pb2.VariantReport(
                    name="broken", error="Traceback\nValueError: no"
                ),
            ]
        )
        report.variants[0].drc.violations = 2
        lines = sweep.table(report).splitlines()
        self.assertEqual(
            lines[0].split(),
            ["variant", "size", "µm", "DRC", "LVS", "sym", "match", "delay"],
        )
        self.assertEqual(
            lines[1].split(),
            ["fast", "4.0x15.0", "2", "ok", "1", "off", "2", "1ns", "/", "2ns!3"],
        )
        self.assertEqual(
            lines[2].split(),
            ["grouped", "4.0x15.0", "0", "ok", "1", "short", "-", "1ns", "/", "1ns"],
        )
        self.assertEqual(lines[3].split()[:2], ["broken", "error:"])
        self.assertIn("ValueError: no", lines[3])

    def test_matching_column(self) -> None:
        """`ok` if the groups fall short of no rule; `-` if no group's rules
        are measured."""

        def column(matching: verification_pb2.MatchingReport) -> str:
            variant = sweep_pb2.VariantReport(name="v", matching=matching)
            variant.drc.violations = 0
            report = sweep_pb2.SweepReport(variants=[variant])
            return sweep.table(report).splitlines()[1].split()[5]

        ok = {"name": "M1/M2", "rules": [{"rule": "distance", "passed": True}]}
        unchecked = {"name": "C1/C2", "unchecked": "capacitors"}
        self.assertEqual(column(verification_pb2.MatchingReport(groups=[ok])), "ok")
        self.assertEqual(
            column(verification_pb2.MatchingReport(groups=[unchecked])), "-"
        )
        self.assertEqual(column(verification_pb2.MatchingReport()), "-")
        self.assertEqual(
            column(verification_pb2.MatchingReport(error="fingers")), "error"
        )

    def test_symmetry_counts_rules_compared(self) -> None:
        """`sym` counts the rules that the groups fall short of, not their
        comparisons or the groups, and those left unchecked; it says `-`
        if nothing was compared, as for a group of capacitors."""

        def symmetry(
            groups: Sequence[Mapping[str, object]],
            symmetric: bool = False,
            mismatches: int = 0,
        ) -> str:
            report = verification_pb2.SymmetryReport(
                symmetric=symmetric,
                mismatches=[{"quantity": "q"}] * mismatches,
                groups=groups,
            )
            return sweep._symmetry(report)

        drops_short = {
            "rule": "same drops",
            "compared": 4,
            "shortfalls": [{"net": "vss"}, {"net": "ibias"}],
        }
        coupling_short = {
            "rule": "same coupling",
            "compared": 2,
            "shortfalls": [{"net": "ibias"}],
        }
        met = {"rule": "same drops", "compared": 2}
        unchecked = {"rule": "same drops", "not_checked": "no operating point"}
        nothing = {"rule": "same coupling", "compared": 0}
        capacitors = {"group": "C1/C2", "not_checked": "not compared yet"}
        self.assertEqual(symmetry([capacitors]), "-")
        self.assertEqual(symmetry([{"group": "M1/M2", "rules": [nothing]}]), "-")
        self.assertEqual(symmetry([capacitors], symmetric=True), "ok")
        self.assertEqual(symmetry([{"group": "M1/M2", "rules": [met]}]), "ok")
        self.assertEqual(
            symmetry(
                [
                    {"group": "M0/M1/M2", "rules": [drops_short, coupling_short]},
                    {"group": "M1/M2", "rules": [met, nothing]},
                ]
            ),
            "2 short",
        )
        self.assertEqual(
            symmetry([{"group": "M1/M2", "rules": [unchecked]}]), "1 unchecked"
        )
        self.assertEqual(
            symmetry(
                [{"group": "M1/M2", "rules": [unchecked, coupling_short]}],
                symmetric=True,
                mismatches=3,
            ),
            "3 off, 1 short, 1 unchecked",
        )


if __name__ == "__main__":
    unittest.main()
