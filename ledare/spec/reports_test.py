# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests of the spec test, which reads a check's shards' reports together
and fails, naming each failure (reading.main), on reports written as the
runner writes them (ledare/spec/runner, `spec_runner report`): each
shard's measurements and errors, summarized.
"""

from __future__ import annotations

import contextlib
import io
import os
import tempfile
import unittest
from pathlib import Path

from google.protobuf import text_format

from ledare import exceptions_pb2
from ledare.pdk import testing as pdk_testing
from ledare.spec import measurement_pb2, reading, reports, spec_report_pb2
from ledare.spec.conditions import SUPPLY_CLASS, supply_cap


def _condition(corner: str = "tt", vdd: float = 1.8) -> measurement_pb2.Condition:
    """A condition on sky130A at 27 degC."""
    condition = measurement_pb2.Condition(corner=corner)
    condition.temperature.value = 27
    condition.temperature.unit = "degC"
    condition.vdd.value = vdd
    condition.vdd.unit = "V"
    return condition


def _threshold(report: spec_report_pb2.SpecReport, corner: str, value: float) -> None:
    """`test_threshold`'s measurement at `corner`, `value` V, at most 0.6."""
    margin = 0.6 - value
    report.measurements.add(
        test="test_threshold",
        label="threshold",
        condition=_condition(corner),
        value=value,
        unit="V",
        limit=measurement_pb2.Limit(at_most=0.6),
        passed=margin >= 0,
        margin=margin,
        relative_margin=margin / 0.6,
        quantity=True,
    )


def _report(
    module: str = "resistor_1f2e3d4c5b6a",
) -> spec_report_pb2.SpecReport:
    """An empty report of a check of the resistor on sky130A, with the cap
    on the supplies that every shard records."""
    report = spec_report_pb2.SpecReport(
        block="//test:resistor", pdk="sky130A", module=module
    )
    cap = supply_cap(pdk_testing.load("sky130A"), SUPPLY_CLASS)
    assert cap is not None
    report.supply_cap.device_class = cap.supply_class
    report.supply_cap.nominal = cap.nominal
    report.supply_cap.highest = cap.highest
    report.supply_cap.scale = cap.scale
    report.supply_cap.kind = cap.kind
    report.supply_cap.source = cap.source
    return report


def _failing() -> list[spec_report_pb2.SpecReport]:
    """The two shards' reports of a spec with an expectation that fails at
    one of its three corners, `test_threshold`; a test that raises at
    the supply that it states above the cap, 1.1 of nominal, simulated at
    the cap, `test_raises`; and one that makes no expectation,
    `test_nothing`: its cases dealt round-robin."""
    shards = [_report(), _report()]
    for report in shards:
        report.supply_cap.capped.add(test="test_raises", stated=[1.1])
    _threshold(shards[0], "ss", 0.4)
    _threshold(shards[1], "tt", 0.5)
    _threshold(shards[0], "ff", 0.7)
    shards[1].measurements.add(
        test="test_raises",
        label="ok",
        condition=_condition(vdd=1.62),
        value=1.0,
        unit="1",
        limit=measurement_pb2.Limit(at_least=0),
        passed=True,
        margin=1.0,
        relative_margin=1.0,
        quantity=True,
    )
    shards[0].errors.add(
        test="test_raises",
        condition=_condition(vdd=1.95),
        message=(
            "Traceback (most recent call last):\n"
            '  File "_main/test/spec.py", line 3, in test_raises\n'
            "RuntimeError: the measurement failed\n"
        ),
    )
    shards[1].errors.add(
        test="test_nothing", condition=_condition(), message="made no expectations"
    )
    for report in shards:
        reports.summarize(report)
    return shards


def _passing() -> spec_report_pb2.SpecReport:
    """The report of a spec whose one expectation every corner meets."""
    report = _report()
    _threshold(report, "ss", 0.5)
    _threshold(report, "tt", 0.5)
    reports.summarize(report)
    return report


def _written(*written: spec_report_pb2.SpecReport) -> list[str]:
    """The paths of `written`, each in a file of its own, as the spec test
    reads them."""
    directory = Path(tempfile.mkdtemp())
    paths = []
    for index, report in enumerate(written):
        path = directory / f"report_{index}.txtpb"
        path.write_text(text_format.MessageToString(report))
        paths.append(str(path))
    return paths


def _test(*args: str) -> tuple[int, str]:
    """The spec test's exit code and what it prints, reading `args`."""
    printed = io.StringIO()
    with contextlib.redirect_stdout(printed), contextlib.redirect_stderr(printed):
        code = reading.main(list(args))
    return code, printed.getvalue()


class SpecTestTest(unittest.TestCase):
    """The spec test, which judges a check by its shards' reports."""

    def test_an_invalid_item_before_a_later_kind_s_refusal(self) -> None:
        """An item of the listing that isn't a test and an expectation is
        refused before a malformed decline, as the test read the listing,
        then the declines."""
        directory = Path(os.environ.get("TEST_TMPDIR", tempfile.gettempdir()))
        listing = directory / "invalid_item.binpb"
        listing.write_bytes(
            exceptions_pb2.CheckExceptions(
                check="postlayout",
                items=[exceptions_pb2.ExtractedItem(name="invalid", why="w")],
            ).SerializeToString()
        )
        with self.assertRaisesRegex(
            ValueError, "postlayout item 'invalid' isn't a test and an expectation"
        ):
            reading.what_is_listed([f"postlayout|{listing}"], ["bad"])
        # Of a valid listing, the estimates' refusal.
        with self.assertRaisesRegex(ValueError, "--estimates=bad"):
            reading.what_is_listed([], ["bad"])

    def test_it_names_each_failure_and_fails(self) -> None:
        code, printed = _test(*_written(*_failing()))
        self.assertEqual(code, 1)
        self.assertIn("Spec report for //test:resistor on sky130A (resistor_", printed)
        self.assertIn("FAIL test_threshold/threshold: worst 0.7 V", printed)
        self.assertIn("over 3 conditions", printed)
        self.assertIn("3 failure(s):", printed)
        self.assertIn(
            "test_threshold [ff, 27 °C, vdd 1.8 V] threshold = 0.7 V, limit <= 0.6",
            printed,
        )
        # The 1.1 of nominal that test_raises states is capped at 1.95 V,
        # which the summary says.
        self.assertIn("test_raises [tt, 27 °C, vdd 1.95 V]: Traceback", printed)
        self.assertIn(
            "  On sky130A, a supply above 1.95 V, 1.083 of the core devices' "
            "nominal 1.8 V, is capped there",
            printed,
        )
        self.assertIn("RuntimeError: the measurement failed", printed)
        self.assertIn(
            "test_nothing [tt, 27 °C, vdd 1.8 V]: made no expectations", printed
        )

    def test_it_passes_on_reports_without_failures(self) -> None:
        code, printed = _test(*_written(_passing()))
        self.assertEqual(code, 0, printed)
        self.assertIn("PASS test_threshold/threshold", printed)

    def test_it_judges_the_methods_selected(self) -> None:
        paths = _written(*_failing())
        code, printed = _test(*paths, "--test=test_raises")
        self.assertEqual(code, 1)
        self.assertIn("1 failure(s):", printed)
        self.assertNotIn("test_threshold", printed)
        code, printed = _test(*paths, "--test=test_missing")
        self.assertEqual(code, 1)
        self.assertIn("the reports have no test test_missing", printed)

    def test_it_prints_only_the_selected_tests_that_need_the_layout(self) -> None:
        """A test that the check before layout leaves out, as it needs the
        drawn layout, is printed Unchecked only where `--test` selects it,
        or selects none."""
        report = _passing()
        report.left_to_layout.add(
            test="test_area",
            labels=["area"],
            why="it reads the drawn cell's size, layout().area or layout().width",
        )
        paths = _written(report)
        code, printed = _test(*paths)
        self.assertEqual(code, 0, printed)
        self.assertIn("UNCHECKED test_area needs the drawn layout", printed)
        code, printed = _test(*paths, "--test=test_threshold")
        self.assertEqual(code, 0, printed)
        self.assertIn("PASS test_threshold/threshold", printed)
        self.assertNotIn("test_area", printed)
        code, printed = _test(*paths, "--test=test_area")
        self.assertEqual(code, 0, printed)
        self.assertIn("UNCHECKED test_area needs the drawn layout", printed)
        self.assertNotIn("test_threshold", printed)
        selected = reading.select(report, ["test_threshold"])
        self.assertEqual(list(selected.left_to_layout), [])

    def test_a_check_that_run_only_narrows_fails_after_its_verdict(self) -> None:
        """A check that the spec's `run_only` marks narrow fails whatever its
        marked tests found, saying so first and last, so that a reading is
        never taken for the whole spec's verdict."""
        report = _passing()
        report.run_only.kept.append("test_threshold")
        report.run_only.left_out.append("test_area")
        code, printed = _test(*_written(report))
        self.assertEqual(code, 1, printed)
        lines = printed.splitlines()
        self.assertEqual(
            lines[1],
            "  run_only narrows the check to test_threshold, 1 of its 2 tests; "
            "test_area isn't run",
        )
        self.assertIn("PASS test_threshold/threshold", printed)
        self.assertNotIn("failure(s)", printed)
        self.assertEqual(
            lines[-1],
            "Narrowed by run_only: 1 of the check's 2 tests ran, and it passes; the "
            "check fails while the spec marks run_only: remove it to check the "
            "whole spec",
        )
        # A test that the marks leave out, which `--test` names, isn't run.
        (path,) = _written(report)
        code, printed = _test(path, "--test=test_area")
        self.assertEqual(code, 1, printed)
        self.assertIn(
            "the reports have no test test_area, as the spec marks other tests "
            "run_only: mark it too, or remove run_only",
            printed,
        )
        code, printed = _test(path, "--test=test_threshold")
        self.assertEqual(code, 1, printed)
        self.assertTrue(
            printed.splitlines()[-1].startswith(
                "Narrowed by run_only: 1 of the check's 2 tests ran, and it passes;"
            ),
            printed,
        )
        # Of marked tests that fail, their failures, then the same last line.
        failing = _failing()
        for shard in failing:
            shard.run_only.kept.append("test_threshold")
        code, printed = _test(*_written(*failing))
        self.assertEqual(code, 1, printed)
        self.assertIn("3 failure(s):", printed)
        self.assertTrue(
            printed.splitlines()[-1].startswith(
                "Narrowed by run_only: the check's one test ran, and it fails, as "
                "above;"
            ),
            printed,
        )

    def test_reports_of_two_checks_are_refused(self) -> None:
        other = _passing()
        other.pdk = "gf180mcuD"
        code, printed = _test(*_written(_passing(), other))
        self.assertEqual(code, 1)
        self.assertIn("the reports are of more than one check", printed)

    def test_the_checks_own_errors_are_judged_whichever_methods_it_selects(
        self,
    ) -> None:
        """`--test` judges the selected methods and the check's own errors,
        which are of no method: transistors that match no drawn finger, in
        a report made here, as no check records that error now."""
        report = _passing()
        report.errors.add(
            test="places",
            message=(
                "can't match the extracted transistors to the drawn fingers of "
                "resistor: "
                "X1 (a resistor) at (1, 1) um is in no channel"
            ),
        )
        (path,) = _written(report)
        code, printed = _test(path, "--test=test_threshold")
        self.assertEqual(code, 1)
        self.assertIn("PASS test_threshold/threshold", printed)
        self.assertIn("1 failure(s):", printed)
        self.assertIn("places: can't match the extracted transistors to", printed)
        # It is no method of the spec's to select.
        code, printed = _test(path, "--test=places")
        self.assertEqual(code, 1)
        self.assertIn("the reports have no test places", printed)


if __name__ == "__main__":
    unittest.main()
