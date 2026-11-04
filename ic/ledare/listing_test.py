"""Tests of reading what a block lists for its checks (listing.py)."""

from __future__ import annotations

import unittest

from ic.ledare.listing import (
    Entry,
    TransientFigure,
    declined,
    known,
    known_children,
    overridden,
    transient_figures,
    unchecked,
)


class KnownTest(unittest.TestCase):
    def test_reads_entries_by_check_and_item(self) -> None:
        """An entry's bound is a number where the check holds a figure, and
        None where it holds none; a reason keeps every `|`; a check that
        the test reads and that lists nothing is there, empty."""
        self.assertEqual(
            known(
                [
                    "electromigration|vdd: m3|1.3|why",
                    "matching|M1/M2: dummies||a reason, with | in it",
                ],
                ("electromigration", "matching", "symmetry"),
            ),
            {
                "electromigration": {"vdd: m3": Entry("why", 1.3)},
                "matching": {"M1/M2: dummies": Entry("a reason, with | in it")},
                "symmetry": {},
            },
        )
        self.assertEqual(
            known(["electromigration|s: m1|2|an int"], ("electromigration",))[
                "electromigration"
            ]["s: m1"].at_most,
            2.0,
        )

    def test_refuses_what_no_rule_writes(self) -> None:
        """An entry twice, a line without its fields, and a check that the
        test doesn't read, which a rule that wrote another test's lines
        would give it."""
        checks = ("electromigration",)
        with self.assertRaisesRegex(
            ValueError, "lists electromigration's vdd: m3 twice"
        ):
            known(
                ["electromigration|vdd: m3|1.3|why", "electromigration|vdd: m3|1.5|x"],
                checks,
            )
        with self.assertRaisesRegex(ValueError, "isn't <check>"):
            known(["vdd: m3|1.3|why"], checks)
        with self.assertRaisesRegex(ValueError, "names 'drc', which this test doesn't"):
            known(["drc|m1.1||why"], checks)


class KnownChildrenTest(unittest.TestCase):
    def test_reads_entries_by_target(self) -> None:
        self.assertEqual(
            known_children(
                [
                    "//t:inverter|electromigration|vdd: m1|1.5|why, with | in it",
                    "//t:inverter|electromigration|vss: via1|2|why",
                    "//t:buffer|electromigration|y: m2|3|its own",
                ],
                ("electromigration",),
            ),
            {
                "//t:inverter": {
                    "electromigration": {
                        "vdd: m1": Entry("why, with | in it", 1.5),
                        "vss: via1": Entry("why", 2),
                    }
                },
                "//t:buffer": {"electromigration": {"y: m2": Entry("its own", 3)}},
            },
        )


class UncheckedTest(unittest.TestCase):
    def test_reads_reasons_by_check(self) -> None:
        self.assertEqual(
            unchecked(
                ["electromigration|no spec yet | none"], ("electromigration", "drops")
            ),
            {"electromigration": "no spec yet | none"},
        )
        self.assertEqual(unchecked([], ("electromigration",)), {})

    def test_refuses_what_no_rule_writes(self) -> None:
        checks = ("electromigration",)
        with self.assertRaisesRegex(ValueError, "isn.t <check>"):
            unchecked(["no spec yet"], checks)
        with self.assertRaisesRegex(ValueError, "names 'drops'"):
            unchecked(["drops|clocked"], checks)
        with self.assertRaisesRegex(ValueError, "names electromigration twice"):
            unchecked(["electromigration|a", "electromigration|b"], checks)


class EstimatesTest(unittest.TestCase):
    def test_reads_reasons_by_estimate(self) -> None:
        """A decline's reason, the same on every PDK, and an override's, by
        PDK; a reason keeps every `|`."""
        self.assertEqual(
            declined(["estimated_resistor_mismatch|why, with | in it"]),
            {"estimated_resistor_mismatch": "why, with | in it"},
        )
        self.assertEqual(
            overridden(
                [
                    "gf180mcuD|estimated_resistor_mismatch|why | this",
                    "sky130A|estimated_well_bias|another",
                ]
            ),
            {
                "gf180mcuD": {"estimated_resistor_mismatch": "why | this"},
                "sky130A": {"estimated_well_bias": "another"},
            },
        )
        self.assertEqual((declined([]), overridden([])), ({}, {}))

    def test_refuses_what_no_rule_writes(self) -> None:
        with self.assertRaisesRegex(ValueError, "isn't <estimate>"):
            declined(["estimated_resistor_mismatch"])
        with self.assertRaisesRegex(ValueError, "names estimated_x twice"):
            declined(["estimated_x|a", "estimated_x|b"])
        with self.assertRaisesRegex(ValueError, "isn't <pdk>"):
            overridden(["estimated_resistor_mismatch|why"])
        with self.assertRaisesRegex(ValueError, "names estimated_x on gf180mcuD twice"):
            overridden(["gf180mcuD|estimated_x|a", "gf180mcuD|estimated_x|b"])


class TransientFiguresTest(unittest.TestCase):
    def test_reads_figures_by_pdk_and_class(self) -> None:
        self.assertEqual(
            transient_figures(
                [
                    "gf180mcuD|core|1.05|0.05|why, with | in it",
                    "sky130A|core|1.1|0.05|another",
                    "sky130A|thick_oxide|1.2|0.1|a third",
                ]
            ),
            {
                "gf180mcuD": {"core": TransientFigure(1.05, 0.05, "why, with | in it")},
                "sky130A": {
                    "core": TransientFigure(1.1, 0.05, "another"),
                    "thick_oxide": TransientFigure(1.2, 0.1, "a third"),
                },
            },
        )
        self.assertEqual(transient_figures([]), {})

    def test_refuses_what_no_rule_writes(self) -> None:
        for argument in (
            "sky130A|core|1.1|0.05",
            "|core|1.1|0.05|why",
            "sky130A||1.1|0.05|why",
        ):
            with self.subTest(argument=argument):
                with self.assertRaisesRegex(ValueError, r"isn't <pdk>\|<class>"):
                    transient_figures([argument])
        with self.assertRaisesRegex(ValueError, "names core on sky130A twice"):
            transient_figures(["sky130A|core|1.1|0.05|a", "sky130A|core|1.2|0.1|b"])
        with self.assertRaises(ValueError):
            transient_figures(["sky130A|core|high|0.05|why"])


if __name__ == "__main__":
    unittest.main()
