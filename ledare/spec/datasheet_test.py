# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests for rendering spec reports as datasheets."""

from __future__ import annotations

import contextlib
import io
import os
import re
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from google.protobuf import text_format

from ledare.quantity.quantity import Quantity
from ledare.spec import datasheet, measurement_pb2, reading, spec_report_pb2
from ledare.sweep import sweep_pb2

_REPORT = """
block: "//blocks/inverter:inverter"
pdk: "sky130A"
expectations {
  test: "test_delay"
  label: "delay"
  passed: true
  evaluations: 5
  worst { value: 4.4e-11 unit: "s" limit { at_most: 1e-10 } quantity: true }
}
expectations {
  test: "test_static_levels"
  label: "switching_threshold"
  passed: false
  evaluations: 20
  failures: 1
  worst { value: 1.1 unit: "V" limit { between { low: 0.567 high: 1.053 } } quantity: true }
}
"""

# What a report's Monte Carlo tests rest on of Ledare's choosing: its
# estimate of a resistor's mismatch, and its reading of a capacitor's.
_CHOSEN = """
chosen {
  estimate: "estimated_resistor_mismatch"
  phrase: "resistor mismatch"
  firmness: "Ledare's estimate"
  estimated: "Ledare's estimated"
  basis: "another PDK's figure"
  source: "SKY130's res_high_po and res_xhigh_po"
  missing: "GF publishes none"
  device_class: "poly_high"
  cell: "ppolyf_u_1k"
  coefficient_percent_um: 3.47
  tests: "test_delay"
}
chosen {
  device_class: "mim"
  cell: "cap_mim_2f0fF"
  coefficient_percent_um: 5.27
  tests: ["test_delay", "test_static_levels"]
}
"""


class DatasheetTest(unittest.TestCase):
    def test_combines_condition_shards_and_keeps_the_worst(self) -> None:
        first = text_format.Parse(_REPORT, spec_report_pb2.SpecReport())
        second = spec_report_pb2.SpecReport()
        second.CopyFrom(first)
        first.expectations[0].worst.relative_margin = 0.5
        second.expectations[0].worst.relative_margin = -0.2
        second.expectations[0].worst.value = 1.2e-10
        second.expectations[0].passed = False
        second.expectations[0].failures = 2
        text = datasheet.render([first, second])
        self.assertIn("| Test | Expectation | sky130A |", text)
        self.assertNotIn("sky130A | sky130A", text)
        self.assertIn("120 ps (≤ 100 ps; **FAIL**, 10 conditions)", text)
        combined = reading.merge([second, first])[0]
        self.assertEqual(combined.expectations[0].failures, 2)
        self.assertEqual(combined.expectations[0].worst.value, 1.2e-10)
        self.assertEqual(first.expectations[0].evaluations, 5)

    def test_a_nan_margin_remains_the_worst_across_shards(self) -> None:
        first = text_format.Parse(_REPORT, spec_report_pb2.SpecReport())
        second = spec_report_pb2.SpecReport()
        second.CopyFrom(first)
        second.expectations[0].worst.relative_margin = float("nan")
        second.expectations[0].worst.value = float("nan")
        for shards in ([first, second], [second, first]):
            self.assertIn("nan", datasheet.render(shards))

    def test_render(self) -> None:
        report = text_format.Parse(_REPORT, spec_report_pb2.SpecReport())
        text = datasheet.render([report])
        self.assertIn("| Test | Expectation | sky130A |", text)
        self.assertIn("| delay | delay | 44 ps (≤ 100 ps; pass, 5 conditions) |", text)
        self.assertIn("1.1 V (567 mV to 1.053 V; **FAIL**, 20 conditions)", text)

    def test_it_says_which_tests_the_spec_checks_leave_out(self) -> None:
        report = text_format.Parse(_REPORT, spec_report_pb2.SpecReport())
        self.assertNotIn("Unchecked", datasheet.render([report]))
        text = datasheet.render(
            [report], reading.unsimulated(["monte_carlo|kept", "gradients|kept"])
        )
        self.assertIn(
            "Unchecked: the block's spec checks leave out some of its tests, "
            "which have no rows. Its tests of Monte Carlo samples and under the "
            "gradients across the die aren't simulated, as its BUILD.bazel "
            "lists: kept.",
            text,
        )
        for line in ("statistics|kept", "monte_carlo", "monte_carlo| "):
            with self.subTest(line=line):
                with self.assertRaisesRegex(ValueError, "isn't <kind>|<why>"):
                    reading.unsimulated([line])

    def test_a_statistic_of_samples_shows_its_estimate_and_bound(self) -> None:
        report = text_format.Parse(_REPORT, spec_report_pb2.SpecReport())
        worst = report.expectations[0].worst
        worst.value = 1.3e-10
        worst.sampled.estimate = 1.08e-10
        worst.sampled.samples = 50
        worst.sampled.confidence = 0.95
        text = datasheet.render([report])
        self.assertIn(
            "| delay | delay | 108 ps, 95% bound 130 ps of 50 samples (≤ 100 ps; ",
            text,
        )

    def test_several_values_show_which_one_is_the_worst(self) -> None:
        report = text_format.Parse(_REPORT, spec_report_pb2.SpecReport())
        worst = report.expectations[0].worst
        worst.every.key = "3"
        worst.every.count = 8
        text = datasheet.render([report])
        self.assertIn(
            "| delay | delay | 44 ps, the worst of 8, at [3] (≤ 100 ps; ", text
        )
        # Of statistics, after the estimate and its bound.
        worst.value = 1.3e-10
        worst.sampled.estimate = 1.08e-10
        worst.sampled.samples = 50
        worst.sampled.confidence = 0.95
        self.assertIn(
            "| delay | delay | 108 ps, 95% bound 130 ps of 50 samples, the worst of "
            "8, at [3] (≤ 100 ps; ",
            datasheet.render([report]),
        )
        # Populated every.members does not alter the datasheet rendering.
        before = datasheet.render([report])
        worst.every.members.add(key="0", value=0.0, estimate=0.0)
        worst.every.members.add(key="3", value=1.3e-10, estimate=1.08e-10)
        self.assertEqual(datasheet.render([report]), before)

    def test_collection_reduction_shows_the_member_or_members_that_set_it(
        self,
    ) -> None:
        from ledare.spec import measurement_pb2

        report = text_format.Parse(_REPORT, spec_report_pb2.SpecReport())
        worst = report.expectations[0].worst
        worst.collection_reduction.kind = measurement_pb2.GREATEST
        worst.collection_reduction.count = 8
        worst.collection_reduction.greatest = "3"
        self.assertIn(
            "| delay | delay | 44 ps, the greatest of 8, at [3] (≤ 100 ps; ",
            datasheet.render([report]),
        )
        worst.collection_reduction.Clear()
        worst.collection_reduction.kind = measurement_pb2.PEAK_TO_PEAK
        worst.collection_reduction.count = 4
        worst.collection_reduction.least = "outa"
        worst.collection_reduction.greatest = "outb"
        self.assertIn(
            "| delay | delay | 44 ps, the peak-to-peak of 4, [outa] to [outb] (≤ 100 ps; ",
            datasheet.render([report]),
        )
        worst.collection_reduction.Clear()
        worst.collection_reduction.kind = measurement_pb2.PEAK_TO_PEAK
        worst.collection_reduction.count = 4
        worst.collection_reduction.nan = "outb"
        self.assertIn(
            "| delay | delay | 44 ps, the peak-to-peak of 4, NaN at [outb] (≤ 100 ps; ",
            datasheet.render([report]),
        )
        worst.collection_reduction.Clear()
        worst.collection_reduction.kind = measurement_pb2.GREATEST_TO_LEAST_RATIO
        worst.collection_reduction.count = 4
        worst.collection_reduction.least = "outa"
        worst.collection_reduction.greatest = "outc"
        self.assertIn(
            "| delay | delay | 44 ps, the greatest-to-least ratio of 4, [outa] to [outc] (≤ 100 ps; ",
            datasheet.render([report]),
        )

    def test_a_reduction_over_conditions_counts_its_groups(self) -> None:
        # Of an expectation held at groups of its test's conditions, its
        # evaluations are groups, which the legend says; an error at a
        # group's condition says the axes that it lacks.
        report = text_format.Parse(_REPORT, spec_report_pb2.SpecReport())
        plain = datasheet.render([report])
        self.assertNotIn("groups", plain)
        worst = report.expectations[0].worst
        worst.condition.corner = "ss"
        worst.group.kept.append("corner")
        text = datasheet.render([report])
        self.assertIn("| delay | delay | 44 ps (≤ 100 ps; pass, 5 groups) |", text)
        self.assertIn(
            "Of an expectation that reduces over its test's conditions, the worst "
            "of its groups: each of the conditions alike in the axes that it keeps.",
            text,
        )
        error = report.errors.add(test="test_delay", message="why")
        error.condition.corner = "ss"
        self.assertIn(
            "- sky130A, test_delay [ss, over temperature and supply]: why",
            datasheet.render([report]),
        )

    def test_post_layout_column(self) -> None:
        schematic = text_format.Parse(_REPORT, spec_report_pb2.SpecReport())
        extracted = spec_report_pb2.SpecReport()
        extracted.CopyFrom(schematic)
        extracted.netlist = spec_report_pb2.SpecReport.EXTRACTED
        extracted.lvs.netlists_match = extracted.lvs.properties_match = True
        extracted.expectations[0].worst.value = 5.8e-11
        text = datasheet.render([schematic, extracted])
        self.assertIn("| Test | Expectation | sky130A | sky130A post-layout |", text)
        self.assertIn(
            "| delay | delay | 44 ps (≤ 100 ps; pass, 5 conditions) | 58 ps", text
        )
        self.assertNotIn("UNVERIFIED", text)
        # One whose simulations had less of the extracted wiring says so.
        pex = extracted.pex
        pex.stated = spec_report_pb2.Pex.REDUCED
        pex.used = spec_report_pb2.Pex.FULL
        full = datasheet.render([schematic, extracted])
        self.assertIn("| sky130A | sky130A post-layout |", full)
        pex.extracted_nodes = 729
        pex.simulated_nodes = 35
        for used, words in (
            (spec_report_pb2.Pex.REDUCED, "reduced"),
            (spec_report_pb2.Pex.AGGRESSIVELY_REDUCED, "aggressively reduced"),
            (spec_report_pb2.Pex.CAPACITANCE_ONLY, "reduced to capacitance alone"),
        ):
            pex.used = used
            self.assertIn(
                f"| sky130A post-layout, **wiring {words} from 729 nodes to 35** |",
                datasheet.render([schematic, extracted]),
            )

    def test_a_schematic_with_extracted_blocks_below_it_says_so(self) -> None:
        report = text_format.Parse(_REPORT, spec_report_pb2.SpecReport())
        forms = spec_report_pb2.ChildForm
        comparator = report.child_forms.add(field="comparator", form=forms.SCHEMATIC)
        preamp = comparator.children.add(
            field="preamp", form=forms.EXTRACTED, target="//b:preamp"
        )
        self.assertIn(
            "| sky130A, extracted wiring of blocks below it |",
            datasheet.render([report]),
        )
        self.assertIn(
            "On sky130A: Simulated with the extracted wiring of "
            "comparator/preamp (//b:preamp) in full, by `pex_overrides`; the "
            "rest is schematic.",
            datasheet.render([report]),
        )
        preamp.pex.used = spec_report_pb2.Pex.REDUCED
        self.assertIn(
            "| sky130A, **wiring of blocks below it reduced** |",
            datasheet.render([report]),
        )
        # Of several, the coarsest.
        dac = report.child_forms.add(field="dac", form=forms.EXTRACTED)
        dac.pex.used = spec_report_pb2.Pex.AGGRESSIVELY_REDUCED
        self.assertIn(
            "| sky130A, **wiring of blocks below it aggressively reduced** |",
            datasheet.render([report]),
        )

    def test_a_test_left_to_the_check_after_layout_is_unchecked_before_it(
        self,
    ) -> None:
        schematic = text_format.Parse(_REPORT, spec_report_pb2.SpecReport())
        schematic.left_to_layout.add(
            test="test_area",
            labels=["area"],
            why="it reads the drawn cell's size, layout().area or layout().width",
        )
        # Without a report after layout, as of a sweep's variant that draws
        # no layout, its row from the labels, which nothing judges: no
        # promise of a check after layout.
        text = datasheet.render([schematic])
        self.assertIn("| area | area | Unchecked: no layout is drawn |", text)
        self.assertIn(
            "Unchecked: the check before layout reads none of the block's "
            "layout, and no layout is drawn, so nothing judges the tests that "
            "need it: on sky130A, test_area needs the drawn layout, which a "
            "check before layout doesn't read: it reads the drawn cell's size, "
            "layout().area or layout().width.",
            text,
        )
        self.assertNotIn("check after layout", text)
        # Beside the figure after layout.
        extracted = spec_report_pb2.SpecReport()
        extracted.CopyFrom(schematic)
        del extracted.left_to_layout[:]
        extracted.netlist = spec_report_pb2.SpecReport.EXTRACTED
        extracted.lvs.netlists_match = extracted.lvs.properties_match = True
        extracted.expectations.add(
            test="test_area",
            label="area",
            passed=True,
            evaluations=1,
            worst=measurement_pb2.Measurement(
                value=4.3e-10,
                unit="m^2",
                limit=measurement_pb2.Limit(at_most=1e-9),
                quantity=True,
            ),
        )
        text = datasheet.render([schematic, extracted])
        self.assertIn(
            "| area | area | Unchecked: left to the check after layout | 430 um^2 ",
            text,
        )
        self.assertIn(
            "Unchecked before layout: the check before layout reads none of the "
            "block's layout, so it leaves the tests that need the drawn layout to "
            "the check after layout, which judges them: on sky130A, test_area "
            "needs the drawn layout, which a check before layout doesn't read: it "
            "reads the drawn cell's size, layout().area or layout().width.",
            text,
        )
        self.assertNotIn("no layout is drawn", text)

    def test_it_states_the_cap_on_the_supplies_once_a_pdk(self) -> None:
        """Where the cap lowers a test's supplies, the table says so after
        its rows, once for a PDK's reports before and after layout; a cap
        that lowers none, as gf180mcuD's 1.1 of nominal, goes unsaid."""
        schematic = text_format.Parse(_REPORT, spec_report_pb2.SpecReport())
        text_format.Parse(
            """
            supply_cap {
              device_class: "core" nominal: 1.8 highest: 1.95
              scale: 1.0833333333333333 kind: MODEL_VALIDITY source: "the models"
              capped { test: "test_delay" stated: 1.1 }
              capped { test: "test_static_levels" stated: 1.1 }
            }
            """,
            schematic,
        )
        extracted = spec_report_pb2.SpecReport()
        extracted.CopyFrom(schematic)
        extracted.netlist = spec_report_pb2.SpecReport.EXTRACTED
        extracted.lvs.netlists_match = extracted.lvs.properties_match = True
        uncapped = spec_report_pb2.SpecReport()
        uncapped.CopyFrom(schematic)
        uncapped.pdk = "gf180mcuD"
        uncapped.ClearField("supply_cap")
        text_format.Merge(
            """
            supply_cap {
              device_class: "core" nominal: 3.3 highest: 3.63 scale: 1.1
              kind: RELIABILITY source: "the manual"
            }
            """,
            uncapped,
        )
        text = datasheet.render([schematic, extracted, uncapped])
        stated = (
            "On sky130A, a supply above 1.95 V, 1.083 of the core devices' "
            "nominal 1.8 V, is capped there, the highest that sky130A's voltage "
            "figures allow them, where its models of them are valid (the "
            "models): delay and static_levels state 1.1 of nominal."
        )
        self.assertEqual(text.count(stated), 1)
        self.assertNotIn("On gf180mcuD", text)
        self.assertIn(stated, datasheet.render([schematic]))
        self.assertNotIn("capped", datasheet.render([uncapped]))
        # A test that the check before layout leaves out, capped only after
        # layout, is said in the PDK's one sentence, with the others.
        text_format.Merge(
            'supply_cap { capped { test: "test_gradient" stated: 1.2 } }', extracted
        )
        text = datasheet.render([schematic, extracted])
        self.assertEqual(text.count("On sky130A, a supply above"), 1, text)
        self.assertIn(
            "delay and static_levels state 1.1 of nominal; gradient states 1.2 "
            "of nominal.",
            text,
        )
        # A capped bench measurement instance (`at = pvt(supply = ...)`) is
        # reported in the same sentence, merged once per PDK across before and
        # after layout.
        text_format.Merge(
            'supply_cap { capped_measurements { instance: "gain_high" tests: "test_delay" stated: 1.2 } }',
            schematic,
        )
        text_format.Merge(
            'supply_cap { capped_measurements { instance: "gain_high" tests: "test_delay" tests: "test_gradient" stated: 1.2 } }',
            extracted,
        )
        text = datasheet.render([schematic, extracted])
        self.assertEqual(text.count("On sky130A, a supply above"), 1, text)
        self.assertIn(
            "measurement gain_high (in delay and gradient) states 1.2 of nominal.",
            text,
        )

    def test_it_marks_the_rows_that_rest_on_a_chosen_mismatch(self) -> None:
        """Each row of a test whose samples rest on a mismatch of Ledare's
        choosing, an estimate or a reading of the PDK's documented
        matching, is marked, each mark's sentence a note after the table,
        once for a PDK's reports before and after layout."""
        schematic = text_format.Parse(_REPORT, spec_report_pb2.SpecReport())
        schematic.pdk = "gf180mcuD"
        text_format.Merge(_CHOSEN, schematic)
        extracted = spec_report_pb2.SpecReport()
        extracted.CopyFrom(schematic)
        extracted.netlist = spec_report_pb2.SpecReport.EXTRACTED
        extracted.lvs.netlists_match = extracted.lvs.properties_match = True
        text = datasheet.render([schematic, extracted])
        self.assertIn("| delay†‡ | delay |", text)
        self.assertIn("| static_levels‡ | switching_threshold |", text)
        estimate, reading_ = reading.describe_chosen(schematic)
        self.assertEqual(text.count(f"\n† {estimate}\n"), 1)
        self.assertEqual(text.count(f"\n‡ {reading_}\n"), 1)
        self.assertTrue(text.endswith(f"‡ {reading_}\n"))
        self.assertEqual(
            estimate,
            "On gf180mcuD, the Monte Carlo tests' samples vary `poly_high` by "
            "the PDK package's estimated resistor mismatch, 3.47 % µm (another PDK's "
            "figure: SKY130's res_high_po and res_xhigh_po), as GF publishes "
            "none: delay.",
        )
        self.assertEqual(
            reading_,
            "On gf180mcuD, the Monte Carlo tests' samples vary `mim` by the "
            "mismatch that Ledare reads from the PDK's documented matching, "
            "5.27 % µm, as the PDK's models draw none: delay and static_levels.",
        )
        self.assertNotIn(
            "†",
            datasheet.render(
                [text_format.Parse(_REPORT, spec_report_pb2.SpecReport())]
            ),
        )

    def test_it_marks_the_rows_that_a_decline_or_an_override_moves(
        self,
    ) -> None:
        """A row whose samples would rest on an estimate but for the block's
        decline, or rest on the block's own figure in its place, is marked
        too, its note saying so, with the block's reason; of a sweep's
        variant, the sweep's file's call, which gives none; and one that
        nothing rests on, which the spec test refuses, marks no row."""
        report = text_format.Parse(_REPORT, spec_report_pb2.SpecReport())
        report.pdk = "gf180mcuD"
        text_format.Merge(_CHOSEN, report)
        del report.chosen[1:]
        report.chosen[0].declined = True
        text = datasheet.render(
            [report], reasons={"gf180mcuD": {"estimated_resistor_mismatch": "why"}}
        )
        self.assertIn("| delay† | delay |", text)
        self.assertIn(
            "\n† On gf180mcuD, the Monte Carlo tests' samples leave `poly_high` at "
            "nominal, declining the PDK package's estimated resistor mismatch, 3.47 % µm "
            "(another PDK's figure: SKY130's res_high_po and res_xhigh_po): delay. "
            "Its exceptions file declines it: why.\n",
            text,
        )
        report.chosen[0].declined = False
        report.chosen[0].own_percent_um = 2.5
        text = datasheet.render(
            [report], swept={"gf180mcuD": ["estimated_resistor_mismatch"]}
        )
        self.assertIn(
            "\n† On gf180mcuD, the Monte Carlo tests' samples vary `poly_high` by "
            "the sweep's own resistor mismatch, 2.5 % µm, in place of the PDK package's "
            "estimate, 3.47 % µm (another PDK's figure: SKY130's res_high_po and "
            "res_xhigh_po): delay. The sweep's file gives that figure.\n",
            text,
        )
        del report.chosen[0].tests[:]
        self.assertNotIn("†", datasheet.render([report]))

    def test_post_layout_without_lvs_is_unverified(self) -> None:
        extracted = text_format.Parse(_REPORT, spec_report_pb2.SpecReport())
        extracted.netlist = spec_report_pb2.SpecReport.EXTRACTED
        for lvs in (None, "netlists_match: false properties_match: true"):
            if lvs is not None:
                text_format.Parse(lvs, extracted.lvs)
            text = datasheet.render([extracted])
            self.assertIn("| sky130A post-layout, **UNVERIFIED** |", text)
            self.assertIn("without a passing LVS report", text)

    def test_refuses_different_blocks_or_variants_in_one_column(self) -> None:
        first = text_format.Parse(_REPORT, spec_report_pb2.SpecReport())
        second = spec_report_pb2.SpecReport()
        second.CopyFrom(first)
        second.block = "//another:block"
        with self.assertRaisesRegex(ValueError, "one block"):
            datasheet.render([first, second])
        second.block = first.block
        second.module = "another_variant"
        with self.assertRaisesRegex(ValueError, "different modules"):
            datasheet.render([first, second])

    def test_input_order_does_not_change_the_document(self) -> None:
        first = text_format.Parse(_REPORT, spec_report_pb2.SpecReport())
        second = spec_report_pb2.SpecReport()
        second.CopyFrom(first)
        second.pdk = "gf180mcuD"
        self.assertEqual(
            datasheet.render([first, second]), datasheet.render([second, first])
        )

    def test_failed_evaluations_remain_visible(self) -> None:
        first = text_format.Parse(_REPORT, spec_report_pb2.SpecReport())
        second = spec_report_pb2.SpecReport(block=first.block, pdk="gf180mcuD")
        second.errors.add(test="test_delay", message="could not measure delay")
        rendered = datasheet.render([first, second])
        self.assertIn("**ERROR**", rendered)
        self.assertIn("The spec's tests and checks record 1 error:", rendered)
        self.assertIn("gf180mcuD, test_delay: could not measure delay", rendered)

    def test_errors_are_listed_as_the_logs_give_them(self) -> None:
        # A test that made no expectation at a condition, and a generator
        # that isn't deterministic, raise nothing; each is listed with its
        # condition, if it has one, as the test's log gives it.
        report = text_format.Parse(_REPORT, spec_report_pb2.SpecReport())
        report.errors.add(
            test="test_delay",
            condition=measurement_pb2.Condition(
                corner="ss",
                temperature=Quantity(value=125, unit="degC"),
                vdd=Quantity(value=1.62, unit="V"),
            ),
            message="made no expectations",
        )
        report.errors.add(test="determinism", message="it is not deterministic")
        rendered = datasheet.render([report])
        self.assertIn("The spec's tests and checks record 2 errors:", rendered)
        self.assertIn(
            "- sky130A, test_delay [ss, 125 °C, vdd 1.62 V]: made no expectations",
            rendered,
        )
        self.assertIn("- sky130A, determinism: it is not deterministic", rendered)
        self.assertNotIn("raised", rendered)
        self.assertNotIn("test logs", rendered)

    def test_expectation_scoped_error_marks_its_row_and_names_its_label(self) -> None:
        schematic = text_format.Parse(_REPORT, spec_report_pb2.SpecReport())
        extracted = spec_report_pb2.SpecReport()
        extracted.CopyFrom(schematic)
        extracted.netlist = spec_report_pb2.SpecReport.EXTRACTED
        extracted.lvs.netlists_match = extracted.lvs.properties_match = True
        # Remove `delay` summary on extracted and record an expectation-scoped
        # error for it, while adding an unrelated row (`other`) that has no
        # extracted summary and no error covering it.
        del extracted.expectations[:]
        other = schematic.expectations.add(
            test="test_delay", label="other", passed=True, evaluations=1
        )
        other.worst.CopyFrom(schematic.expectations[0].worst)
        other.worst.label = "other"
        err = extracted.errors.add(
            test="test_delay",
            label="delay",
            expectation=0,
            message="test.spec:10:5: inl isn't set",
        )
        err.condition.corner = "tt"
        err.condition.temperature.CopyFrom(Quantity(value=27, unit="degC"))
        err.condition.vdd.CopyFrom(Quantity(value=1.8, unit="V"))
        rendered = datasheet.render([schematic, extracted])
        self.assertIn(
            "| delay | delay | 44 ps (≤ 100 ps; pass, 5 conditions) | **ERROR** |",
            rendered,
        )
        self.assertIn(
            "| delay | other | 44 ps (≤ 100 ps; pass, 1 condition) |  |",
            rendered,
        )
        self.assertIn(
            "- sky130A post-layout, test_delay/delay [tt, 27 °C, vdd 1.8 V]: "
            "test.spec:10:5: inl isn't set",
            rendered,
        )

    def _sweep(self, root: Path, value: str = "4.4e-11") -> Path:
        """A sweep's report of one variant, `base`, in `root`."""
        sweep = sweep_pb2.SweepReport(block="//blocks/inverter:inverter", pdk="sky130A")
        variant = sweep.variants.add(name="base", width_um=2, height_um=3)
        variant.schematic.CopyFrom(
            text_format.Parse(
                _REPORT.replace("4.4e-11", value), spec_report_pb2.SpecReport()
            )
        )
        path = root / "report.txtpb"
        path.write_text(text_format.MessageToString(sweep))
        return path

    def test_writes_and_checks_a_sweep_variants_file(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            self._sweep(root)
            output = root / "datasheet.md"
            args = [
                "report.txtpb",
                "--sweep-variant=base",
                "--output",
                "datasheet.md",
            ]
            with mock.patch.dict(os.environ, {"BUILD_WORKING_DIRECTORY": directory}):
                self.assertEqual(datasheet.main(args), 0)
            generated = output.read_text()
            self.assertTrue(
                generated.startswith(
                    "<!-- Generated by //ledare/spec:datasheet; do not edit by "
                    "hand. -->\n\n# base\n"
                )
            )
            self.assertIn("5 conditions", generated)
            with mock.patch.dict(os.environ, {"BUILD_WORKING_DIRECTORY": directory}):
                self.assertEqual(datasheet.main([*args, "--check"]), 0)
                self._sweep(root, "5.5e-11")
                with contextlib.redirect_stderr(io.StringIO()):
                    self.assertEqual(datasheet.main([*args, "--check"]), 1)
            self.assertEqual(output.read_text(), generated)

    def test_writes_no_file_of_spec_reports(self) -> None:
        """A table of spec reports comes from its block's
        `<name>_qualification_table`, which builds them, never from files
        that an earlier build left."""
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "spec_report.txtpb").write_text(_REPORT)
            printed = io.StringIO()
            with (
                mock.patch.dict(os.environ, {"BUILD_WORKING_DIRECTORY": directory}),
                contextlib.redirect_stderr(printed),
                self.assertRaises(SystemExit),
            ):
                datasheet.main(["spec_report.txtpb", "--output", "datasheet.md"])
            self.assertIn("_qualification_table", printed.getvalue())
            self.assertFalse((root / "datasheet.md").exists())

    def test_a_missing_report_does_not_erase_a_file(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            output = root / "datasheet.md"
            output.write_text("Keep this.")
            with contextlib.redirect_stderr(io.StringIO()):
                self.assertEqual(
                    datasheet.main(
                        [
                            str(root / "missing"),
                            "--sweep-variant=base",
                            "--output",
                            str(output),
                        ]
                    ),
                    1,
                )
            self.assertEqual(output.read_text(), "Keep this.")

    def test_sweep_variant_keeps_failures_and_lvs_verification(self) -> None:
        sweep = sweep_pb2.SweepReport(block="//blocks/inverter:inverter", pdk="sky130A")
        variant = sweep.variants.add(name="base", width_um=2, height_um=3)
        variant.drc.violations = 1
        variant.lvs.netlists_match = True  # Properties fail.
        variant.extracted.CopyFrom(
            text_format.Parse(_REPORT, spec_report_pb2.SpecReport())
        )
        variant.extracted.netlist = spec_report_pb2.SpecReport.EXTRACTED
        variant.extracted.lvs.CopyFrom(variant.lvs)
        rendered = datasheet.render_variant([sweep], "base")
        self.assertIn("| sky130A | 2 × 3 | 1 | **FAIL** |", rendered)
        self.assertIn("UNVERIFIED", rendered)
        self.assertIn("**FAIL**, 20 conditions", rendered)
        variant.extracted.lvs.properties_match = True
        with self.assertRaisesRegex(ValueError, "inconsistent LVS"):
            datasheet.render_variant([sweep], "base")
        variant.extracted.lvs.CopyFrom(variant.lvs)
        with self.assertRaisesRegex(ValueError, "one SweepReport per PDK"):
            datasheet.render_variant([sweep, sweep], "base")
        variant.error = "extraction failed"
        with self.assertRaisesRegex(ValueError, "variant has errors"):
            datasheet.render_variant([sweep], "base")
        with self.assertRaisesRegex(ValueError, "expected one variant"):
            datasheet.render_variant([sweep], "missing")

    def _ledare_sweep(self, pdk: str, sweep: str) -> sweep_pb2.SweepReport:
        """A `ledare_sweep`'s record of its variant `wide`, as
        `<sweep>_all.txtpb` holds it, as
        //framework_tests/private/sweeps:widths_all's does: of the block
        that it sweeps, whose variant's spec reports name the variant's own
        target, `<sweep>_wide`, which the record names, and which records no
        parameters."""
        record = sweep_pb2.SweepReport(block="//blocks/inverter:inverter", pdk=pdk)
        variant = record.variants.add(name="wide", width_um=3.51, height_um=8.44)
        variant.schematic.CopyFrom(
            text_format.Parse(
                _REPORT.replace("sky130A", pdk), spec_report_pb2.SpecReport()
            )
        )
        variant.target = f"//framework_tests/private/sweeps:{sweep}_wide"
        variant.schematic.block = variant.target
        variant.drc.SetInParent()
        variant.lvs.netlists_match = True
        variant.lvs.properties_match = True
        variant.extracted.CopyFrom(variant.schematic)
        variant.extracted.netlist = spec_report_pb2.SpecReport.EXTRACTED
        variant.extracted.lvs.CopyFrom(variant.lvs)
        return record

    def test_a_ledare_sweeps_variant_is_named_by_its_own_target(self) -> None:
        """A `ledare_sweep`'s record names the swept block, and its
        variant's spec reports the variant's own target, which the datasheet
        holds them to, and renders under the swept block."""
        widths = self._ledare_sweep("gf180mcuD", "widths")
        rendered = datasheet.render_variant([widths], "wide")
        self.assertTrue(rendered.startswith("# wide\n"), rendered)
        self.assertIn("| gf180mcuD | 3.51 × 8.44 | 0 | pass |", rendered)
        self.assertIn("# //blocks/inverter:inverter\n", rendered)
        self.assertIn("| gf180mcuD post-layout |", rendered)
        self.assertNotIn("UNVERIFIED", rendered)

        # Each PDK's record, of a sweep of its own, in one datasheet.
        both = datasheet.render_variant(
            [widths, self._ledare_sweep("sky130A", "widths_sky130A")], "wide"
        )
        self.assertIn("| gf180mcuD post-layout | sky130A |", both)

        # The documented command, on the record's file.
        with tempfile.TemporaryDirectory() as directory:
            Path(directory, "widths_all.txtpb").write_text(
                text_format.MessageToString(widths)
            )
            printed = io.StringIO()
            with (
                mock.patch.dict(os.environ, {"BUILD_WORKING_DIRECTORY": directory}),
                contextlib.redirect_stdout(printed),
            ):
                self.assertEqual(
                    datasheet.main(["--sweep-variant=wide", "widths_all.txtpb"]), 0
                )
            self.assertEqual(printed.getvalue(), rendered)

    def test_a_ledare_sweeps_variant_of_another_target_is_refused(self) -> None:
        """Each spec report must name the variant's own target, as its
        record names it, exactly: an unrelated target of the variant's name
        is refused, as is the record of a `ledare_sweep` built before it
        named its variants' targets."""
        for target, pdk, words in (
            (
                "//unrelated:unrelated_wide",
                "gf180mcuD",
                "gf180mcuD/wide: spec identity differs from sweep: its schematic "
                "report is of //unrelated:unrelated_wide on gf180mcuD, not "
                "//framework_tests/private/sweeps:widths_wide on gf180mcuD",
            ),
            (
                "//framework_tests/private/sweeps:widths_narrow",
                "gf180mcuD",
                "widths_narrow on gf180mcuD",
            ),
            ("//framework_tests/private/sweeps:widths_wide", "sky130A", "on sky130A"),
            ("widths_wide", "gf180mcuD", "spec identity differs"),
            ("//blocks/inverter:inverter", "gf180mcuD", "spec identity differs"),
        ):
            record = self._ledare_sweep("gf180mcuD", "widths")
            variant = record.variants[0]
            for report in (variant.schematic, variant.extracted):
                report.block = target
                report.pdk = pdk
            with self.assertRaisesRegex(ValueError, re.escape(words)):
                datasheet.render_variant([record], "wide")

        # One report of another target.
        record = self._ledare_sweep("gf180mcuD", "widths")
        record.variants[0].extracted.block = "//unrelated:unrelated_wide"
        with self.assertRaisesRegex(
            ValueError, "its extracted report is of //unrelated"
        ):
            datasheet.render_variant([record], "wide")

        # A record that names no variant's target holds its reports to the
        # sweep's block, as an in-process sweep's.
        record = self._ledare_sweep("gf180mcuD", "widths")
        record.variants[0].target = ""
        with self.assertRaisesRegex(ValueError, "build again one that names none"):
            datasheet.render_variant([record], "wide")

    def test_a_label_in_two_units_shows_its_error_not_a_pass(self) -> None:
        """An offset recorded in mV at one corner and in V at another, in a
        sweep's report, whose summary its run dropped, or in two shards,
        each with its summary, shows its error, once, and no pass."""
        problem = (
            "test_offset/offset is recorded in V and in mV: a label's "
            "measurements are in one unit at every condition, its limit's"
        )

        def measured(
            corner: str, unit: str, value: float
        ) -> measurement_pb2.Measurement:
            measurement = measurement_pb2.Measurement(
                test="test_offset",
                label="offset",
                value=value,
                unit=unit,
                passed=True,
                margin=1.0,
                relative_margin=0.5,
                quantity=True,
            )
            measurement.condition.corner = corner
            measurement.limit.at_most = 2 * value
            return measurement

        shards = []
        for corner, unit, value in (("ss", "mV", 1.0), ("ff", "V", 0.001)):
            shard = spec_report_pb2.SpecReport(block="//blocks/ota:ota", pdk="sky130A")
            shard.measurements.append(measured(corner, unit, value))
            reading.reports_lib.summarize(shard)
            shards.append(shard)
        swept = spec_report_pb2.SpecReport(block="//blocks/ota:ota", pdk="sky130A")
        for shard in shards:
            swept.measurements.extend(shard.measurements)
        reading.reports_lib.summarize(swept)
        for name, reports in (("shards", shards), ("a sweep's report", [swept])):
            with self.subTest(name):
                text = datasheet.render(reports)
                self.assertNotIn("pass", text)
                self.assertIn(f"test_offset: {problem}", text)
                self.assertEqual(text.count(problem), 1)

    def test_quantities(self) -> None:
        # A functional check's number, of no unit, as recorded.
        self.assertEqual(datasheet._quantity(1.0, ""), "1")
        self.assertEqual(datasheet._quantity(0.0, ""), "0")
        # A quantity's figure takes the library's prefix, or none: 0.5 dBm
        # isn't 500 mdBm, nor 0.002 m^(1/2) 2 mm^(1/2).
        for value, unit, text in (
            (0.5, "mV", "500 uV"),
            (430.2, "um^2", "430.2 um^2"),
            (1.2345e-8, "m^2", "12345 um^2"),
            (2.76e-5, "V/(%/mm)", "27.6 uV/(%/mm)"),
            (0.5, "dBm", "0.5 dBm"),
            (0.5, "V/V", "0.5 V/V"),
            (40.0, "dB", "40 dB"),
            (0.3, "LSB", "0.3 LSB"),
            (0.002, "m^(1/2)", "0.002 m^(1/2)"),
            (1e-15, "V*qm^13", "1e-15 V*qm^13"),
            (1e-310, "m^34", "1e-310 m^34"),
            (1e308, "km", "1e+308 km"),
            # A number's unit, 1, is left out, and one that starts with a
            # digit is set apart.
            (0.025, "1", "0.025"),
            (0.5, "1/K", "0.5 1/K"),
        ):
            with self.subTest(unit=unit):
                self.assertEqual(datasheet._quantity(value, unit, quantity=True), text)
        self.assertEqual(datasheet._quantity(0.025, "1"), "0.025")

    def test_postlayout_subsets_are_shown_and_footnoted(
        self,
    ) -> None:
        schematic = text_format.Parse(_REPORT, spec_report_pb2.SpecReport())
        schematic.expectations[0].evaluations = 225
        extracted = spec_report_pb2.SpecReport()
        extracted.CopyFrom(schematic)
        extracted.netlist = spec_report_pb2.SpecReport.EXTRACTED
        extracted.lvs.netlists_match = extracted.lvs.properties_match = True
        extracted.expectations[0].evaluations = 25
        extracted.expectations[0].worst.value = 5.8e-11
        extracted.postlayout_subsets.add(
            test="test_delay",
            full_conditions=225,
            subset_conditions=25,
            why="225 extracted corners exceed the budget",
        )
        # Also verify reduced Monte Carlo sample count rendering.
        mc = extracted.expectations[1]
        mc.evaluations = 1
        mc.passed = True
        mc.failures = 0
        mc.worst.value = 0.9
        mc.worst.sampled.estimate = 0.8
        mc.worst.sampled.samples = 20
        mc.worst.sampled.confidence = 0.95
        mc_sub = extracted.postlayout_subsets.add(
            test="test_static_levels",
            full_conditions=1,
            subset_conditions=1,
            why="50 extracted MC samples exceed the budget",
        )
        mc_sub.samples.add(measure="levels", full_samples=50, subset_samples=20)

        text = datasheet.render([schematic, extracted])
        # Pre-layout column stays untouched and unmarked; post-layout column shows
        # 25/225 conditions and 20/50 samples with per-cell footnote marks.
        self.assertIn(
            "| delay | delay | 44 ps (≤ 100 ps; pass, 225 conditions) "
            "| 58 ps (≤ 100 ps; pass, 25/225 conditions)† |",
            text,
        )
        self.assertIn("of 20/50 samples (567 mV to 1.053 V; pass, 1 condition)‡", text)
        self.assertIn(
            "† On sky130A post-layout, test_delay ran a post-layout subset of 25 of "
            "225 conditions, leaving 200 unchecked after layout: 225 extracted "
            "corners exceed the budget.",
            text,
        )
        self.assertIn(
            "‡ On sky130A post-layout, test_static_levels ran a post-layout subset "
            "of 20 of 50 Monte Carlo samples for levels: 50 extracted MC samples "
            "exceed the budget.",
            text,
        )


if __name__ == "__main__":
    unittest.main()
