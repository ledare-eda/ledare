# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests of the binary that renders a block's qualification table."""

from __future__ import annotations

import contextlib
import io
import os
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from google.protobuf import text_format

from ledare.spec import measurement_pb2, qualification, spec_report_pb2

_TARGET = "//blocks/inverter:inverter_qualification_table"


def _report(pdk: str, value: float) -> spec_report_pb2.SpecReport:
    return spec_report_pb2.SpecReport(
        block="//blocks/inverter:inverter",
        pdk=pdk,
        module="inverter_0123",
        netlist=spec_report_pb2.SpecReport.SCHEMATIC,
        expectations=[
            spec_report_pb2.ExpectationSummary(
                test="test_delay",
                label="delay",
                passed=True,
                evaluations=5,
                worst=measurement_pb2.Measurement(
                    value=value,
                    unit="s",
                    limit=measurement_pb2.Limit(at_most=1e-10),
                    relative_margin=0.5,
                    quantity=True,
                ),
            )
        ],
    )


class QualificationTest(unittest.TestCase):
    def setUp(self) -> None:
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.reports = []
        for pdk, value in (("sky130A", 4.4e-11), ("gf180mcuD", 6.1e-11)):
            path = self.root / f"{pdk}.txtpb"
            path.write_text(text_format.MessageToString(_report(pdk, value)))
            self.reports.append(str(path))
        self.table = self.root / "tables/blocks/inverter/inverter_qualification.md"

    def _main(self, *output: str) -> tuple[int, str]:
        """The exit code and what it prints, as the binary runs from `bazel
        run` in the test's directory, with `output` (`--output=<path>`)."""
        printed = io.StringIO()
        with (
            mock.patch.dict(os.environ, {"BUILD_WORKING_DIRECTORY": str(self.root)}),
            contextlib.redirect_stdout(printed),
            contextlib.redirect_stderr(printed),
        ):
            code = qualification.main([f"--target={_TARGET}", *output, *self.reports])
        return code, printed.getvalue()

    def test_it_prints_the_reports_table(self) -> None:
        code, text = self._main()
        self.assertEqual(code, 0)
        self.assertTrue(
            text.startswith(
                f"<!-- Rendered by `bazel run {_TARGET}`. -->\n\n"
                "# //blocks/inverter:inverter\n"
            )
        )
        self.assertIn("| Test | Expectation | gf180mcuD | sky130A |", text)
        self.assertIn(
            "| delay | delay | 61 ps (≤ 100 ps; pass, 5 conditions) | 44 ps ", text
        )

    def test_it_writes_the_table_where_output_says(self) -> None:
        """A path from where `bazel run` started, its directories made; the
        file is what it prints."""
        _, printed = self._main()
        self.assertEqual(
            self._main("--output=tables/blocks/inverter/inverter_qualification.md"),
            (0, ""),
        )
        self.assertEqual(self.table.read_text(), printed)

    def test_it_says_what_the_spec_checks_leave_out(self) -> None:
        """The table says why, from `--unsimulated`, which the reports don't
        carry."""
        self.reports.insert(0, "--unsimulated=monte_carlo|kept")
        code, text = self._main()
        self.assertEqual(code, 0)
        self.assertIn(
            "Its tests of Monte Carlo samples aren't simulated, as its "
            "BUILD.bazel lists: kept.",
            text,
        )

    def test_a_missing_report_fails(self) -> None:
        self.reports.append(str(self.root / "missing.txtpb"))
        code, printed = self._main()
        self.assertEqual(code, 1)
        self.assertIn("missing.txtpb", printed)


if __name__ == "__main__":
    unittest.main()
