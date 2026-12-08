# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests the sign-off test's judge of the speed-critical fanout's findings
(`falls_short`, as the answers program's `counts` mode gives it) against
gf180mcuD's figure, at most 10 devices: the reports that the sign-off program
wrote of the circuit alone of a block whose stated net drives 10 devices, at
the figure, and 11, and of 4 devices of 3 fingers or of a multiplier of 3
(speed_critical_fanout_fixtures.py), each the check's part of it. The
sign-off judge's verdicts on the reports of 10 and 11 devices, and of 11 on
sky130A, with a block's decline of a finding and of Ledare's estimate, are
speed_critical_fanout_verdicts_test.rs's. The check's own tests are Rust's,
on the fixtures
(speed_critical_fanout_fixtures_test.rs), and the program's reports of them
are the golden test's."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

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


class JudgeTest(unittest.TestCase):
    """The judge of a finding against gf180mcuD's figure, at most 10
    devices: a net that drives 10 meets it; one that drives 11 falls short;
    4 devices of 3 fingers, or of a multiplier of 3, meet it, though their
    fingers are 12."""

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


if __name__ == "__main__":
    unittest.main()
