# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests the sign-off test's verdict (the answers program's
`signoff`, its judge `falls_short`) on the speed-critical fanout's findings,
a block's decline of them and of Ledare's estimate among them: the reports
that the sign-off program wrote of the circuit alone of a block whose
stated net drives 11 devices, on gf180mcuD, held to its figure, 10, and on
sky130A, to Ledare's estimate (speed_critical_fanout_fixtures.py,
`gates_11`), each the check's part of it; and on gf180mcuD of one that
drives 10, at the figure, and of 4 devices of 3 fingers or of a multiplier
of 3. The check's own tests are Rust's, on the fixtures
(speed_critical_fanout_fixtures_test.rs), and the program's reports of them
are the golden test's."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare import exceptions_pb2
from ledare.pdk import signoff as signoff_lib
from ledare.pdk import testing as pdk_testing
from ledare.runfiles import own_path
from ledare.signoff import report_pb2
from ledare.signoff.reading_tests import processes, shortfalls_pb2

HAZARD = "speed_critical_fanout"


def _report(fixture: str) -> report_pb2.SignoffReport:
    """The check's part of the report of the circuit of `fixture`,
    "<case>_<pdk>": the hazards unchecked, and its own findings, errors, run
    and estimates."""
    rlocation = own_path(
        f"ledare/toolbox/signoff/speed_critical_fanout/fixtures/{fixture}.circuit_report.binpb"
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


def _signoff(fixture: str, directory: Path, *arguments: str) -> tuple[int, str]:
    """The sign-off test's exit code and words on the check's part of the
    report of `fixture`, written in `directory`, with `arguments`."""
    report = _report(fixture)
    path = directory / f"{fixture}_signoff_report.binpb"
    path.write_bytes(report.SerializeToString())
    outputs = directory / "outputs"
    outputs.mkdir(exist_ok=True)
    code, printed = processes.run(
        processes.ANSWERS,
        [
            "signoff",
            f"--report={path}",
            f"--config={signoff_lib.tool_config_path(pdk_testing.load(report.pdk))}",
            *arguments,
        ],
        outputs,
    )
    return code, " ".join(printed.split())


class JudgeTest(unittest.TestCase):
    """The judge of a finding against gf180mcuD's figure, at most 10
    devices: a net that drives 10 meets it, and passes the sign-off test
    unlisted; one that drives 11 falls short; 4 devices of 3 fingers, or of
    a multiplier of 3, meet it, though their fingers are 12."""

    def test_the_figure_is_met_and_one_more_falls_short(self) -> None:
        for fixture, devices, short in (
            ("gates_10", 10, False),
            ("gates_11", 11, True),
            ("fingers3_gates_4", 4, False),
            ("copies3_gates_4", 4, False),
        ):
            with self.subTest(fixture):
                (finding,) = _report(f"{fixture}_gf180mcuD").findings
                self.assertEqual((finding.value, finding.limit), (devices, 10))
                self.assertEqual(
                    _shortfalls(_report(f"{fixture}_gf180mcuD")),
                    [f"{HAZARD}: {finding.item}"] if short else [],
                )

    def test_a_net_at_the_figure_passes_the_sign_off_test(self) -> None:
        directory = Path(self.enterContext(tempfile.TemporaryDirectory()))
        code, printed = _signoff("gates_10_gf180mcuD", directory)
        self.assertEqual(code, 0, printed)


class SignoffTestTest(unittest.TestCase):
    """The sign-off test of a report whose stated net drives 11 devices: it
    fails, but where the target declines the finding (`guideline_declines`,
    which reaches the test as `--known` beside `known_violations`), within
    its pinned ratio, or, on sky130A, declines Ledare's estimate, which
    leaves the hazard unjudged."""

    def setUp(self) -> None:
        self.directory = Path(self.enterContext(tempfile.TemporaryDirectory()))

    def _test(self, pdk: str, *arguments: str) -> tuple[int, str]:
        return _signoff(f"gates_11_{pdk}", self.directory, *arguments)

    def test_an_undeclined_shortfall_fails(self) -> None:
        code, printed = self._test("gf180mcuD")
        self.assertEqual(code, 1, printed)
        self.assertIn("speed_critical_fanout: clk: 11.000 devices, 1.10 of 10", printed)

    def test_a_decline_is_honoured_within_its_ratio(self) -> None:
        accept = self.directory / "accept.binpb"
        accept.write_bytes(
            exceptions_pb2.CheckExceptions(
                check=HAZARD,
                items=[
                    exceptions_pb2.ExtractedItem(
                        name="clk", at_most=1.1, why="a test's decline"
                    )
                ],
            ).SerializeToString()
        )
        code, printed = self._test("gf180mcuD", f"--listed={HAZARD}|{accept}")
        self.assertEqual(code, 0, printed)
        self.assertIn("known, at most 1.1: a test's decline", printed)
        tight = self.directory / "tight.binpb"
        tight.write_bytes(
            exceptions_pb2.CheckExceptions(
                check=HAZARD,
                items=[
                    exceptions_pb2.ExtractedItem(
                        name="clk", at_most=1.05, why="a test's decline"
                    )
                ],
            ).SerializeToString()
        )
        code, printed = self._test("gf180mcuD", f"--listed={HAZARD}|{tight}")
        self.assertEqual(code, 1, printed)
        self.assertIn("beyond the 1.05", printed)

    def test_a_declined_estimate_leaves_it_unjudged(self) -> None:
        reasons = self.directory / "estimates_signoff.binpb"
        reasons.write_bytes(
            exceptions_pb2.EstimateReasons(
                declined=[
                    exceptions_pb2.ExtractedEstimateDecline(
                        estimate="estimated_speed_critical_fanout",
                        why="a test's decline",
                    )
                ]
            ).SerializeToString()
        )
        code, printed = self._test("sky130A", f"--estimates=sky130A|{reasons}")
        self.assertEqual(code, 0, printed)
        self.assertIn("speed_critical_fanout: declined", printed)


if __name__ == "__main__":
    unittest.main()
