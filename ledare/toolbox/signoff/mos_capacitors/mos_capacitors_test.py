# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests the MOS capacitors' figure in each PDK's answer filled from Ledare's
estimates (`measuring.checked_answers`), and the sign-off test's judge of
the check's findings (`falls_short`, as the answers program's `counts` mode
gives it) in the sign-off program's reports of capacitors under, at and over
a figure of the tests' own, 100 um^2 (mos_capacitors_fixtures.py). The
sign-off judge's verdict on the report of two capacitors a tenth over the
estimate's figure is mos_capacitors_verdicts_test.rs's. The check's own
tests are Rust's, on the fixtures (mos_capacitors_fixtures_test.rs), and the
program's reports of them are the golden test's."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.pdk import testing as pdk_testing
from ledare.quantity.quantity import value_in
from ledare.runfiles import own_path
from ledare.signoff import report_pb2
from ledare.signoff.reading_tests import processes, shortfalls_pb2
from ledare.toolbox.signoff.program import measuring

HAZARD = "mos_capacitor_area"


def _report(case: str) -> report_pb2.SignoffReport:
    """The check's part of the report of the circuit of `case` on
    gf180mcuD: the hazards unchecked, and its own findings, errors, run and
    estimates."""
    rlocation = own_path(
        f"ledare/toolbox/signoff/mos_capacitors/fixtures/{case}_gf180mcuD.circuit_report.binpb"
    )
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    whole = report_pb2.SignoffReport.FromString(Path(located).read_bytes())
    return report_pb2.SignoffReport(
        cell=whole.cell,
        pdk=whole.pdk,
        unchecked=whole.unchecked,
        findings=[f for f in whole.findings if f.hazard == HAZARD],
        errors=[e for e in whole.errors if e.hazard == HAZARD],
        checked=[h for h in whole.checked if h == HAZARD],
        estimated=[e for e in whole.estimated if e.hazard == HAZARD],
    )


def _shortfalls(report: report_pb2.SignoffReport) -> list[str]:
    """The findings of `report` that fall short, each "<hazard>: <item>",
    as the answers program's `counts` mode writes them (answers_tests/
    counts.rs), whose judge is the sign-off test's."""
    with tempfile.TemporaryDirectory() as directory:
        path = Path(directory) / "signoff_report.binpb"
        path.write_bytes(report.SerializeToString())
        out = Path(directory) / "shortfalls.binpb"
        code, _ = processes.run(
            processes.ANSWERS,
            ["counts", "--check=signoff", f"--report={path}", f"--out={out}"],
            directory,
        )
        assert code == 0, code
        return list(shortfalls_pb2.Shortfalls.FromString(out.read_bytes()).keys)


class EstimateTest(unittest.TestCase):
    """The check on each PDK, against Ledare's estimate of its figure, as
    neither PDK gives one."""

    def test_each_pdk_s_filled_answer_has_a_figure(self) -> None:
        """The answer that the check reads, the PDK's with Ledare's estimates
        filled in, has a figure above 0, by which the check divides, and its
        source, on each PDK."""
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=name):
                pdk = pdk_testing.load(name)
                answer = measuring.checked_answers(pdk).answers.mos_capacitor_area
                self.assertEqual(answer.WhichOneof("answer"), "limits")
                self.assertGreater(value_in(answer.limits.at_most, "um^2"), 0)
                self.assertTrue(answer.source)
                self.assertTrue(answer.guideline)


class JudgeTest(unittest.TestCase):
    """The judge of the check's finding against the tests' own figure, at
    most 100 um^2: a capacitor over it falls short, one under it and one at
    it don't, and 36 um^2 three times over, as fingers, a multiplier or
    devices side by side, falls short together."""

    def test_over_the_figure_falls_short_and_at_it_doesn_t(self) -> None:
        for case, area, short in (
            ("cap_81", 81, False),
            ("cap_100", 100, False),
            ("cap_121", 121, True),
            ("fingers", 108, True),
            ("copies", 108, True),
            ("devices3", 108, True),
        ):
            with self.subTest(case):
                (finding,) = _report(case).findings
                self.assertEqual((finding.limit, finding.source), (100, "a test's"))
                self.assertAlmostEqual(finding.value, area, places=6)
                self.assertEqual(
                    _shortfalls(_report(case)),
                    [f"{HAZARD}: {finding.item}"] if short else [],
                )
        (at,) = _report("cap_100").findings
        self.assertEqual((at.value, at.ratio), (100, 1))


if __name__ == "__main__":
    unittest.main()
