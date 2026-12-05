# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests the sign-off test's verdict (the answers program's `signoff`
mode, whose problems are the crate's `signoff_problems`) on the matched
cuts' statements: the reports that the
sign-off program wrote of a matched pair whose least enclosures the block
states, named or as every matched device, on sky130A, and of two matched
groups declined in two statements, whose shared via1 counts for both, on
gf180mcuD (matched_cuts_fixtures.py, `declined_named`, `declined_all` and
`quad_both`), which pass; and statements that waive nothing, which fail. The
check's own tests are Rust's, on the fixtures (matched_cuts_fixtures_test.rs),
and the program's reports of them are the golden test's."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.pdk import signoff as signoff_lib
from ledare.pdk import testing as pdk_testing
from ledare.runfiles import own_path
from ledare.signoff import report_pb2
from ledare.signoff.reading_tests import processes


def _report(fixture: str) -> report_pb2.SignoffReport:
    """The report that the program wrote of `fixture`, "<case>_<pdk>"."""
    rlocation = own_path(f"ledare/signoff/matched_cuts/fixtures/{fixture}.report.binpb")
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return report_pb2.SignoffReport.FromString(Path(located).read_bytes())


def _signoff(report: report_pb2.SignoffReport) -> tuple[int, list[str]]:
    """The sign-off test's exit status and the problems that it printed,
    in their order (`_problems`), of `report`, nothing listed, as the
    answers program gives them."""
    with tempfile.TemporaryDirectory() as directory:
        path = Path(directory) / "signoff_report.binpb"
        path.write_bytes(report.SerializeToString())
        code, printed = processes.run(
            processes.ANSWERS,
            [
                "signoff",
                f"--report={path}",
                f"--config={signoff_lib.tool_config_path(pdk_testing.load(report.pdk))}",
            ],
            directory,
        )
    return code, _problems(printed)


def _matched_problems(report: report_pb2.SignoffReport) -> list[str]:
    """The sign-off test's problems of `report` that are the matched cuts',
    in their order."""
    return [p for p in _signoff(report)[1] if "matched_cuts" in p]


def _problems(printed: str) -> list[str]:
    """The problems that the sign-off test printed, in their order: each
    line, its indent taken off, under its heading, "The sign-off check
    fails:" (reading_tests/files.rs's `print_problems`); none where it
    printed none."""
    lines = printed.splitlines()
    if "The sign-off check fails:" not in lines:
        return []
    at = lines.index("The sign-off check fails:") + 1
    found: list[str] = []
    while at < len(lines) and lines[at].startswith("  "):
        found.append(lines[at][2:])
        at += 1
    return found


class DeclinedTest(unittest.TestCase):
    """A block that states its matched devices' least enclosures
    (`no_matched_enclosures`) declines the matched cuts' guideline there."""

    def test_a_declined_pair_is_the_block_s_answer(self) -> None:
        """The pair that the block states keeps its least enclosures, named
        or as every matched device: the report states its cuts, which the
        sign-off test takes as the block's answer."""
        for fixture in ("declined_named_sky130A", "declined_all_sky130A"):
            with self.subTest(fixture):
                report = _report(fixture)
                (record,) = report.stated_matched_cuts
                self.assertGreater(record.cuts, 0)
                self.assertEqual(_matched_problems(report), [])

    def test_a_statement_that_declines_nothing_fails(self) -> None:
        """The sign-off test refuses each statement on its own that waives
        no cut, as a listing that names nothing that falls short: of two
        with the same reason, in two placed blocks, the one that waives none
        though the other waives three; and one that names no device."""
        report = report_pb2.SignoffReport(cell="toy", pdk="sky130A")
        for path, cuts in (("X1", 0), ("X2", 3)):
            report.stated_matched_cuts.add(
                path=path,
                devices=[f"{path}:M1", f"{path}:M2"],
                cuts=cuts,
                why="a test's",
            )
        report.stated_matched_cuts.add(why="nothing named")
        code, problems = _signoff(report)
        self.assertEqual(code, 1, problems)
        stale, empty = problems
        self.assertIn("no_matched_enclosures of X1 (X1:M1, X1:M2) waives no", stale)
        self.assertIn("(no matched device) waives no cut", empty)

    def test_a_cut_that_two_statements_waive_counts_for_both(self) -> None:
        """Two groups whose sources a rail joins, declined in two
        statements: the via1 on the rail, waived only as both stand, counts
        for each, one cut each where it is the only cut that falls short,
        which the check's tests hold of the program's statements
        (matched_cuts_fixtures_test.rs): the sign-off test refuses neither;
        nor the program's statements of the groups, each its own cuts and
        the via."""
        alone = report_pb2.SignoffReport(cell="quad", pdk="gf180mcuD")
        for devices in (["M1", "M2"], ["M3", "M4"]):
            alone.stated_matched_cuts.add(devices=devices, cuts=1, why="a test's")
        self.assertEqual(_matched_problems(alone), [])
        report = _report("quad_both_gf180mcuD")
        self.assertEqual(
            [list(s.devices) for s in report.stated_matched_cuts],
            [["M1", "M2"], ["M3", "M4"]],
        )
        self.assertEqual(_matched_problems(report), [])


if __name__ == "__main__":
    unittest.main()
